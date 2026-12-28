//! The person's own ChatGPT plan at work: it does one of the three fixed tasks and nothing else. The model has no tools, is
//! held to the shape of the answer, and is given what strangers wrote as data.
//! https://developers.openai.com/siwc/token-sharing-open-source

use super::openai::{code_in, unreachable};
use super::{ChatGpt, PlanError, SIGNED_OUT, TROUBLE, Trouble, failed};
use crate::json::one_line;
use crate::plans::Output;
use crate::plans::tasks::{answered, data_of};
use contract::TaskData;
use reqwest::Response;
use rules::ai_tasks::{instructions_for, schema_for};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::{Instant, sleep, timeout};

/// How long one task may take. The website gives a task to someone else after 240 seconds.
const PATIENCE: Duration = Duration::from_secs(200);
/// Between two tries when ChatGPT has a problem on its side.
const PAUSES: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(4)];
/// After a limit nothing is asked for this long: OpenAI does not say when the plan can be used again.
const REST: Duration = Duration::from_secs(900);
/// The website takes 256 KB.
const LONGEST_ANSWER: usize = 64 * 1024;

const LIMIT_CODE: &str = "subscription_sharing_usage_limit_exceeded";
/// What an answer that has begun can end with, and that another try may not.
const MAY_PASS: [&str; 5] = [
    "server_error",
    "server_is_overloaded",
    "rate_limit_exceeded",
    "subscription_sharing_usage_unavailable",
    "subscription_sharing_user_unavailable",
];
const LIMIT: &str = "Your ChatGPT plan is at its limit for now. ChatGPT shows when it can be used again, at \
     chatgpt.com/settings/usage.";
const NOT_ELIGIBLE: &str = "This ChatGPT account cannot use its plan in AIHawk.";
const NO_ANSWER: &str = "ChatGPT gave no answer that can be used. Try again.";
const TOO_SLOW: &str = "ChatGPT took too long. Try again in a few minutes.";

/// Why nothing was written.
#[derive(Debug, PartialEq)]
enum Not {
    /// The service does not take the shape of the answer as a setting.
    Shaped,
    Done(PlanError),
}

impl From<PlanError> for Not {
    fn from(error: PlanError) -> Self {
        Self::Done(error)
    }
}

pub struct Plan {
    pub account: ChatGpt,
    /// The model to ask, once it is known.
    model: Option<String>,
    takes_shape: bool,
    rests_until: Option<Instant>,
}

impl Plan {
    pub fn new(account: ChatGpt) -> Self {
        Self {
            account,
            model: None,
            takes_shape: true,
            rests_until: None,
        }
    }

    /// Whether the plan was at its limit a short time ago.
    pub fn is_resting(&self) -> bool {
        self.rests_until.is_some_and(|until| Instant::now() < until)
    }

    pub async fn ask(&mut self, task: &TaskData) -> Result<Output, PlanError> {
        if self.is_resting() {
            return Err(PlanError::new(Trouble::Limit, LIMIT));
        }
        let written = timeout(PATIENCE, self.written(task)).await;
        let written = written.unwrap_or(Err(PlanError::new(Trouble::Busy, TOO_SLOW)));
        if written.as_ref().is_err_and(|error| error.trouble == Trouble::Limit) {
            self.rests_until = Some(Instant::now() + REST);
        }
        let output = serde_json::from_str(&written?).ok();
        output
            .and_then(|output| answered(task, output))
            .ok_or(failed(NO_ANSWER))
    }

    /// What the model writes. Asked again after a problem on ChatGPT's side, which may be over a moment later.
    async fn written(&mut self, task: &TaskData) -> Result<String, PlanError> {
        let mut pauses = PAUSES.iter();
        loop {
            match self.write(task).await {
                Ok(text) => return Ok(text),
                Err(Not::Shaped) if self.takes_shape => self.takes_shape = false,
                Err(Not::Shaped) => return Err(failed(NO_ANSWER)),
                Err(Not::Done(error)) => match pauses.next().filter(|_| error.trouble == Trouble::Busy) {
                    Some(pause) => sleep(*pause).await,
                    None => return Err(error),
                },
            }
        }
    }

    async fn write(&mut self, task: &TaskData) -> Result<String, Not> {
        let (words, shape) = (instructions_for(task.kind()), schema_for(task.kind()));
        let mut request = json!({
            "model": self.model().await?,
            "store": false,
            "stream": true,
            "input": [{ "role": "user", "content": data_of(task) }],
        });
        if self.takes_shape {
            request["instructions"] = words.into();
            let name = task.kind().as_str();
            request["text"] =
                json!({ "format": { "type": "json_schema", "name": name, "strict": true, "schema": shape } });
        } else {
            let shape = one_line(shape);
            let words =
                format!("{words}\n\nAnswer with one JSON object of this schema and nothing around it:\n{shape}");
            request["instructions"] = words.into();
        }
        read(self.answered("/responses", Some(&request)).await?).await
    }

    /// The model the person chose, while the plan still has it, or the first one it offers.
    async fn model(&mut self) -> Result<String, Not> {
        if let Some(model) = &self.model {
            return Ok(model.clone());
        }
        let offered = self.answered("/models", None).await?.json().await;
        let Models { models } = offered.map_err(|_| failed(TROUBLE))?;
        let mut listed = models.into_iter().filter(|model| model.visibility == "list").peekable();
        let first = listed.peek().map(|model| model.slug.clone());
        let chosen = self.account.model();
        let theirs = listed
            .map(|model| model.slug)
            .find(|slug| Some(slug) == chosen.as_ref());
        let model = theirs
            .or(first)
            .ok_or(PlanError::new(Trouble::NotAllowed, NOT_ELIGIBLE))?;
        self.model = Some(model.clone());
        Ok(model)
    }

    /// A call with the person's token that was not refused. A token can end before its time: a new one is tried once.
    async fn answered(&self, path: &str, body: Option<&Value>) -> Result<Response, Not> {
        let mut refused = None;
        loop {
            let token = self.account.access_token(refused.as_deref()).await?;
            let answer = self.account.openai.ask(path, &token, body).await?;
            let status = answer.status().as_u16();
            if answer.status().is_success() {
                return Ok(answer);
            }
            if status == 401 && refused.is_none() {
                refused = Some(token);
                continue;
            }
            if status == 401 {
                // A new one is refused too, so this sign-in is over.
                self.account.sign_out().await?;
            }
            return Err(refusal(status, &answer.json().await.unwrap_or_default()));
        }
    }
}

#[derive(Deserialize)]
struct Models {
    models: Vec<Model>,
}

#[derive(Deserialize)]
struct Model {
    slug: String,
    visibility: String,
}

/// The text that the events of an answer make up.
async fn read(mut answer: Response) -> Result<String, Not> {
    let (mut kept, mut text) = (Vec::new(), String::new());
    while let Some(piece) = answer.chunk().await.map_err(|_| unreachable())? {
        kept.extend_from_slice(&piece);
        while let Some(end) = kept.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = kept.drain(..=end).collect();
            let Some(event) = line.strip_prefix(b"data:") else {
                continue;
            };
            let event: Value = serde_json::from_slice(event).map_err(|_| failed(NO_ANSWER))?;
            match event["type"].as_str() {
                Some("response.output_text.delta") => {
                    text += event["delta"].as_str().unwrap_or_default();
                    if text.len() > LONGEST_ANSWER {
                        return Err(failed(NO_ANSWER).into());
                    }
                }
                Some("response.completed") => return Ok(without_a_frame(&text).into()),
                // A limit can also come here, in the middle of an answer.
                Some("response.failed" | "response.incomplete" | "error") => {
                    let response = &event["response"];
                    return Err(refusal(200, if response.is_object() { response } else { &event }));
                }
                _ => {}
            }
        }
    }
    // It ended, and nobody said that it was whole.
    Err(PlanError::new(Trouble::Busy, TROUBLE).into())
}

/// Without the setting, a model may put a frame around its answer.
fn without_a_frame(text: &str) -> &str {
    let ends = text.find('{').zip(text.rfind('}'));
    ends.and_then(|(from, to)| text.get(from..=to)).unwrap_or_default()
}

/// What a refusal means for the person. OpenAI's own words stay out: they are written for programmers.
fn refusal(status: u16, body: &Value) -> Not {
    let code = code_in(body);
    let is_about_the_shape = || {
        body["error"]["param"]
            .as_str()
            .is_some_and(|param| param.starts_with("text"))
    };
    let (trouble, words) = match status {
        _ if code == LIMIT_CODE => (Trouble::Limit, LIMIT),
        401 => (Trouble::SignedOut, SIGNED_OUT),
        403 => (Trouble::NotAllowed, NOT_ELIGIBLE),
        _ if status == 429 || status >= 500 || MAY_PASS.contains(&code) => (Trouble::Busy, TROUBLE),
        400 if is_about_the_shape() => return Not::Shaped,
        _ => (Trouble::Failed, NO_ANSWER),
    };
    PlanError::new(trouble, words).into()
}

#[cfg(test)]
mod tests;
