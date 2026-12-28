//! One person's search on this computer: the API with their key, and what is kept here beside it.

use crate::ending::End;
use crate::home::{Home, is_a_trial};
use crate::store::{Request, Store, Wanted, write_applied};
use client::calls::{self, Call};
use client::{Answer, Door, Refusal, outside};
use contract::{
    AnswersInput, ApiKey, Application, ApplicationId, ApplicationStatus, ApplyInput, KeyId, MAX_JOBS_PER_APPLY,
    ReviewDraftInput, ReviewId, SignInId,
};
use rules::links::SITE_URL;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::env;
use std::time::Duration;
use tokio::time::sleep;

/// How long to wait before each look at an application whose approval was not answered.
const LOOKS: [Duration; 3] = [Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(10)];
const UNKNOWN: &str = "AIHawk got no answer, so it is not known yet whether this one went. It is not sent again by itself: \
     look at it again in a minute.";

/// The API at the address of the environment, or the site's own.
pub fn door(key: Option<ApiKey>) -> Result<Door, End> {
    let given = env::var("AIHAWK_API").unwrap_or_default();
    let base = match given.trim() {
        "" => format!("{SITE_URL}/api/v1"),
        given => given.into(),
    };
    let http = outside()?.user_agent("AIHawk terminal").build();
    let http = http.map_err(|error| End::NotStarted(error.to_string()))?;
    let door = Door::new(http, &base)?;
    let door = if is_a_trial() { door.as_a_trial() } else { door };
    Ok(match key {
        Some(key) => door.with_key(key),
        None => door,
    })
}

/// How this computer is named in the list of what is signed in to the account.
fn device() -> String {
    let name = computer_name();
    if name.is_empty() {
        return "AIHawk terminal".into();
    }
    format!("AIHawk terminal on {name}").chars().take(60).collect()
}

pub fn computer_name() -> String {
    gethostname::gethostname().to_string_lossy().into_owned()
}

pub struct Session {
    pub home: Home,
    pub store: Store,
    door: Door,
    /// What was left after the last applications of this run were started, or null.
    pub left: Value,
}

impl Session {
    pub fn open(home: Home) -> Result<Self, End> {
        Ok(Self {
            store: Store::open(&home.store_file())?,
            door: door(home.account_key())?,
            home,
            left: Value::Null,
        })
    }

    /// The answer as it came, for a program, and to be read for the person.
    pub async fn ask<T>(&self, call: &Call<T>) -> Result<Answer<T>, Refusal> {
        self.door.ask(call).await
    }

    pub async fn read<T: DeserializeOwned>(&self, call: &Call<T>) -> Result<T, Refusal> {
        self.door.read(call).await
    }

    pub async fn sign_in(&mut self, id: &SignInId, code: &str) -> Result<(), End> {
        let signed_in = self.read(&calls::verify_sign_in(id, code, &device())).await?;
        self.home.save_account(&signed_in.api_key)?;
        self.door = door(Some(signed_in.api_key))?;
        Ok(())
    }

    /// Forgets the key of this computer, and tells the API to; whether the API heard.
    pub async fn sign_out(&self) -> Result<bool, End> {
        let told = self.ask(&calls::revoke_key(&KeyId::CURRENT.into())).await;
        self.home.forget_account()?;
        // A key that is no longer good is one the API has forgotten already.
        Ok(told.map_or_else(|refusal| refusal.status == 401, |_| true))
    }

    /// The person's yes to these jobs, kept before the API is told of it: were AIHawk to close in the middle, the same
    /// request is asked again and no job gets two applications. The same yes, when an earlier one was never answered, is
    /// that request.
    pub fn say_yes(&self, jobs: &[Wanted], review: bool) -> Result<Vec<Request>, End> {
        let mut kept = self.store.requests()?;
        let mut requests = Vec::new();
        for part in jobs.chunks(MAX_JOBS_PER_APPLY) {
            requests.push(match kept.iter().rposition(|request| request.is_for(part, review)) {
                Some(at) => kept.remove(at),
                None => self.store.add_request(part, review)?,
            });
        }
        Ok(requests)
    }

    /// Asks the API for the applications of a request, and says what came of each job. A request is over once it was
    /// answered, whatever the answer; one that was not stays, to be asked again.
    pub async fn finish(&mut self, request: &Request) -> Result<Vec<Value>, End> {
        let input = ApplyInput {
            request_id: request.id.clone(),
            review: Some(request.review),
            jobs: request.jobs.iter().map(|job| job.which.clone()).collect(),
        };
        let answer = self.ask(&calls::apply(&input)).await;
        if !answer.as_ref().is_err_and(Refusal::is_unanswered) {
            self.store.end_request(request)?;
        }
        // Read piece by piece: what was started is said also when a newer site says something new of it.
        let mut said = answer?.json;
        self.left = said["applicationsLeft"].take();
        let results = match said["results"].take() {
            Value::Array(results) => results,
            _ => Vec::new(),
        };
        let started = results.iter().filter(|result| result["ok"] == true);
        let started = started.filter_map(|result| read_application(&result["application"]));
        self.keep(&started.collect::<Vec<_>>());
        Ok(results)
    }

    /// The applications as the API tells them, kept here and in the file for the person. A copy: what cannot be written
    /// stops nothing that was done at the API.
    fn keep(&mut self, applications: &[Application]) {
        let _ = self.store.keep(applications);
        if let Ok(tried) = self.store.tried() {
            let _ = write_applied(&self.home.applied_file(), &tried);
        }
    }

    /// Sends the application whose form the person read.
    pub async fn approve(&mut self, id: &ApplicationId, form: &ReviewDraftInput) -> Result<Value, End> {
        self.decide(id, &calls::approve(id, form)).await
    }

    /// The person's answers to the questions of a form that is not reviewed.
    pub async fn answer(&mut self, id: &ApplicationId, answers: &AnswersInput) -> Result<Value, End> {
        self.decide(id, &calls::answer(id, answers)).await
    }

    pub async fn reject(&mut self, id: &ApplicationId, review: &ReviewId) -> Result<Value, End> {
        self.decide(id, &calls::reject(id, review)).await
    }

    /// A decision, made once. When no answer came it may have been made: the application is looked at, and never decided on
    /// again by itself.
    async fn decide(&mut self, id: &ApplicationId, call: &Call<Application>) -> Result<Value, End> {
        let item = match self.ask(call).await {
            Ok(answer) => answer.json,
            Err(refusal) if refusal.is_unanswered() || refusal.code == "unknown_outcome" => {
                self.look_at(id, refusal.status).await?
            }
            Err(refusal) => return Err(refusal.into()),
        };
        self.keep(read_application(&item).as_slice());
        Ok(item)
    }

    /// How the application stands once it does not wait for the person any more.
    async fn look_at(&self, id: &ApplicationId, status: u16) -> Result<Value, Refusal> {
        let waiting = [ApplicationStatus::NeedsReview, ApplicationStatus::NeedsAnswers].map(|status| json!(status));
        for pause in LOOKS {
            sleep(pause).await;
            if let Ok(answer) = self.ask(&calls::application(id)).await
                && !waiting.contains(&answer.json["status"])
            {
                return Ok(answer.json);
            }
        }
        Err(Refusal::new(status, "unknown_outcome", UNKNOWN))
    }
}

fn read_application(json: &Value) -> Option<Application> {
    contract::read(json.clone()).ok()
}
