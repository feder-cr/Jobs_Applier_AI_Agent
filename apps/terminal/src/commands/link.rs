//! `aihawk link`: the website's AI work, done on this computer with the person's own ChatGPT plan or Claude plan. This
//! computer asks for the work and sends back answers. Nothing connects to it, and the website never gets the sign-in to
//! ChatGPT or to Claude. What goes back and forth is in docs/link-protocol.md.

use super::{show_link, until_ctrl_c};
use crate::ending::{End, Exit, Failure};
use crate::home::Home;
use crate::locks::{NotLocked, lock};
use crate::plans::chatgpt::plan::Plan;
use crate::plans::chatgpt::{self, ChatGpt, OpenAi, ssh_words};
use crate::plans::claude::{self, Claude, State};
use crate::plans::{Output, PlanError, Trouble, Worker, read};
use crate::screen::{confirm, is_attended, note};
use crate::session::{computer_name, door};
use chrono::Local;
use client::calls::{self, Call};
use client::{Answer, Door, Refusal};
use contract::{AiPlan, LinkHello, LinkPolled, LinkTask, PlanState, TaskData, TaskId, TaskProblem, TaskResult};
use rules::ai_tasks::tasks_version;
use rules::words::plural;
use serde_json::Value;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;
use tokio::signal::ctrl_c;
use tokio::time::{Instant, sleep, timeout};

/// The first and the longest wait between two tries when the website cannot be reached.
const PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
/// How long giving back the task in hand may hold up the end.
const GOODBYE: Duration = Duration::from_secs(3);

const RUNS_ALREADY: &str = "The link already runs on this computer. Stop that one first.";
const UNLINKED: &str = "This computer is not linked to the website any more. To link it again, run: aihawk link";
const SIGN_IN: &str = "Sign in to ChatGPT in your browser, and allow AIHawk to use your plan:";
const CLAUDE_SIGN_IN: &str = "Claude Code on this computer is not signed in with a Claude plan. Sign in now, in Claude's \
     own way, with your Claude account?";
const CLAUDE_ASKS: &str = "Claude Code asks for your Claude account now. AIHawk sees none of it.";
const CLAUDE_STAYS: &str = "AIHawk no longer uses Claude here. Claude Code stays signed in on this computer. To sign it \
     out: claude auth logout";

impl From<PlanError> for End {
    fn from(error: PlanError) -> Self {
        stopped(error.words)
    }
}

/// The link is over, for a reason to tell the person.
fn stopped(words: impl Into<String>) -> End {
    Failure::new(words).into()
}

fn signed_out(words: impl Into<String>) -> End {
    Failure::new(words).with_exit(Exit::SignedOut).into()
}

/// Links this computer if it is not linked, then works until the person stops it, with the plan named, or else the one used
/// here before, or else ChatGPT.
pub async fn run(home: &Home, plan: Option<AiPlan>) -> Result<(), End> {
    let _alone = lock(&home.data("link.lock"), Duration::ZERO).map_err(|error| match error {
        NotLocked::Busy => stopped(RUNS_ALREADY),
        NotLocked::Io(error) => error.into(),
    })?;
    let account = ChatGpt::new(home, Arc::new(OpenAi::new()?));
    let link = Link {
        worker: match plan.or_else(|| home.plan()).unwrap_or(AiPlan::Chatgpt) {
            AiPlan::Chatgpt => Worker::ChatGpt(Plan::new(account.clone())),
            AiPlan::Claude => Worker::Claude(Claude::new(home.claude_rest())),
        },
        door: door(home.link_key())?,
        home,
        told: None,
        in_hand: None,
    };
    works_until(told_to_end(), link, &account).await
}

async fn works_until(told: impl Future<Output = ()>, mut link: Link<'_>, account: &ChatGpt) -> Result<(), End> {
    let ended = tokio::select! {
        // A question on the screen hears Ctrl+C first.
        biased;
        ended = link.run() => ended,
        () = told => {
            link.give_back().await;
            note("Stopped. This computer takes no more work.");
            Ok(())
        }
    };
    // OpenAI takes a token for a new one only once: a new one that is on its way is still kept.
    account.is_settled().await;
    ended
}

/// Signs out of ChatGPT, stops using Claude, and forgets the link. Claude Code's sign-in is the person's own, and stays.
pub async fn forget(home: &Home) -> Result<(), End> {
    let was_linked = home.link_key().is_some();
    home.forget_link()?;
    let is_claude = home.plan() == Some(AiPlan::Claude);
    let account = ChatGpt::new(home, Arc::new(OpenAi::new()?));
    if account.is_signed_in() || !is_claude {
        let heard = until_ctrl_c(async { Ok(account.sign_out().await?) }).await;
        account.is_settled().await;
        note(&if heard? {
            "Signed out of ChatGPT on this computer.".into()
        } else {
            let usage = chatgpt::USAGE_URL;
            format!("Signed out of ChatGPT here, but ChatGPT did not hear of it. Remove AIHawk there too: {usage}")
        });
    }
    if is_claude {
        note(CLAUDE_STAYS);
    }
    home.forget_plan()?;
    if was_linked {
        let site = door(None)?;
        note(&format!(
            "This computer forgot its link to the website. Unlink it there too: {}",
            site.site()
        ));
    }
    Ok(())
}

/// Ctrl+C. Elsewhere than on Windows also when the system tells it to end, or its window is closed.
async fn told_to_end() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let told = [SignalKind::terminate(), SignalKind::hangup()].map(signal);
        if let [Ok(mut terminate), Ok(mut hangup)] = told {
            tokio::select! {
                _ = terminate.recv() => return,
                _ = hangup.recv() => return,
                _ = ctrl_c() => return,
            }
        }
    }
    // An error says that it cannot be heard here, and then there is no reason to end.
    if ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

struct Link<'a> {
    home: &'a Home,
    worker: Worker,
    door: Door,
    /// What the website was last told of the plan.
    told: Option<PlanState>,
    /// The task that is being done, and what to say of it when this ends now.
    in_hand: Option<(TaskId, TaskResult)>,
}

impl Link<'_> {
    async fn run(&mut self) -> Result<(), End> {
        let Err(end) = self.work().await;
        let End::Refused(refusal) = end else {
            return Err(end);
        };
        Err(match refusal.code.as_str() {
            "signed_out" => {
                self.home.forget_link()?;
                signed_out(UNLINKED)
            }
            "not_found" => {
                let name = self.worker.name();
                stopped(format!(
                    "The website does not offer this yet. The app can score jobs with your {name} plan already: open \
                     AIHawk, then Settings, Scores."
                ))
            }
            "plan_not_offered" => stopped(refusal.message),
            _ => refusal.into(),
        })
    }

    async fn work(&mut self) -> Result<Infallible, End> {
        if let Worker::Claude(claude) = &mut self.worker {
            // Said before the website is asked for anything.
            match claude.check().await {
                State::Missing => return Err(stopped(claude::why_missing())),
                State::Old => return Err(stopped(claude::TOO_OLD)),
                State::Ready | State::SignedOut => {}
            }
        }
        if self.home.link_key().is_none() {
            self.pair().await?;
        }
        self.tell(self.worker.state()).await?;
        // The website takes work from this plan: it is the one this computer uses from now on.
        self.home.choose_plan(self.worker.plan())?;
        let has_to_sign_in = self.worker.state() == PlanState::SignedOut;
        match &mut self.worker {
            Worker::ChatGpt(plan) if has_to_sign_in => sign_in(&plan.account).await?,
            Worker::Claude(claude) if has_to_sign_in => sign_in_to_claude(claude).await?,
            Worker::ChatGpt(plan) => note(&format!(
                "Using ChatGPT plan ({}). Manage usage: {}",
                plan.account.email().unwrap_or_default(),
                chatgpt::USAGE_URL
            )),
            Worker::Claude(_) => note(&format!(
                "Using Claude plan, through Claude Code on this computer. Manage usage: {}",
                claude::USAGE_URL
            )),
        }
        note("Ready. Leave this window open. Ctrl+C stops it.");
        loop {
            self.tell(self.worker.state()).await?;
            if let Some(task) = self.next().await? {
                self.act(task).await?;
            }
        }
    }

    /// The person types a code on the website, which shows that they sit at this computer. The key that comes back opens the
    /// work and nothing else.
    async fn pair(&mut self) -> Result<(), End> {
        let stays_here = match self.worker {
            Worker::ChatGpt(_) => "Your ChatGPT sign-in stays on this computer. The website never gets it.",
            Worker::Claude(_) => {
                "Claude Code does the work here, signed in as you. AIHawk never reads or gets its sign-in."
            }
        };
        note(&format!(
            "This is new. While this runs, your account on AIHawk's website uses your {} plan to score jobs, to fit your \
             resume to one, and to suggest answers. {stays_here}\n",
            self.worker.name()
        ));
        let device: String = computer_name().chars().take(60).collect();
        let device = if device.is_empty() { "A computer" } else { &device };
        let started = self.door.read(&calls::start_link(device)).await?;
        let (head, tail) = started.code.split_at_checked(3).unwrap_or((&started.code, ""));
        note(&format!("Type this code on AIHawk's website: {head}-{tail}"));
        show_link(&format!("{}/link", self.door.site()))?;
        let every = Duration::from_secs(started.ask_again_after_seconds.into());
        let (api_key, email) = loop {
            sleep(every).await;
            if let LinkPolled::Linked { api_key, email } =
                self.steady(&calls::poll_link(&started.secret)).await?.read()?
            {
                break (api_key, email);
            }
        };
        self.home.save_link_key(&api_key)?;
        self.door = door(Some(api_key))?;
        let whose = if email.is_empty() { "your account" } else { &email };
        note(&format!("Linked to {whose}.\n"));
        Ok(())
    }

    /// Tells the website whether this computer can work, when that is something else than it was.
    async fn tell(&mut self, state: PlanState) -> Result<(), End> {
        if self.told != Some(state) {
            let hello = LinkHello {
                tasks_version: tasks_version().into(),
                plan: self.worker.plan(),
                state,
            };
            self.steady(&calls::greet_link(&hello)).await?;
            self.told = Some(state);
        }
        Ok(())
    }

    /// Work, as it came: it may be of a kind that this program does not know.
    async fn next(&mut self) -> Result<Option<Value>, End> {
        let asked = Instant::now();
        match self.steady(&calls::next_task()).await {
            Ok(task) if task.json["taskId"].is_string() => return Ok(Some(task.json)),
            Ok(_) => {}
            Err(refusal) if refusal.code == "say_hello" => self.told = None,
            Err(refusal) => return Err(refusal.into()),
        }
        if asked.elapsed() < PAUSE {
            // The website holds the call while there is no work. One that does not is still not asked without end.
            sleep(PAUSE).await;
        }
        Ok(None)
    }

    async fn act(&mut self, task: Value) -> Result<(), End> {
        let id = TaskId::new(task["taskId"].as_str().unwrap_or_default());
        self.in_hand = Some((id.clone(), undone(TaskProblem::Failed)));
        let (result, words, trouble) = match read(task) {
            Some(task) => self.done(&task).await,
            None => {
                let words = "The website asked for something this version of AIHawk does not do. Nothing was done.";
                (undone(TaskProblem::Failed), words.into(), None)
            }
        };
        self.in_hand = Some((id.clone(), result.clone()));
        let told = self.steady(&calls::finish_task(&id, &result)).await;
        self.in_hand = None;
        let is_done = matches!(result, TaskResult::Done { .. });
        let words = match told {
            Ok(told) if is_done && told.json["state"] != "done" => {
                let why = told.json["message"].as_str().filter(|why| !why.is_empty());
                format!(
                    "The website could not use the answer. {}",
                    why.unwrap_or("It will ask again.")
                )
            }
            Ok(_) => words,
            Err(refusal) if refusal.code == "task_not_found" => {
                "This took too long, so the website gave it to someone else.".into()
            }
            Err(refusal) => return Err(refusal.into()),
        };
        note(&format!("{} {words}", clock()));
        match trouble {
            Some(error) if matches!(error.trouble, Trouble::SignedOut | Trouble::NotAllowed) => {
                self.tell(PlanState::SignedOut).await?;
                Err(signed_out(self.worker.way_on(error)))
            }
            _ => Ok(()),
        }
    }

    /// The task, done with the person's plan: what the website is told, what the person is told, and what went wrong.
    async fn done(&mut self, task: &LinkTask) -> (TaskResult, String, Option<PlanError>) {
        match self.worker.ask(&task.data).await {
            Ok(output) => {
                let words = what_was_done(&task.data, &output);
                (TaskResult::Done { output }, words, None)
            }
            Err(error) => {
                let problem = match error.trouble {
                    Trouble::SignedOut => TaskProblem::SignedOut,
                    Trouble::Limit => TaskProblem::Limit,
                    Trouble::NotAllowed | Trouble::Busy | Trouble::Failed => TaskProblem::Failed,
                };
                (undone(problem), error.words.to_string(), Some(error))
            }
        }
    }

    /// Said now, the website does not wait minutes for an answer that will not come.
    async fn give_back(&mut self) {
        if let Some((id, result)) = self.in_hand.take() {
            let _ = timeout(GOODBYE, self.door.ask(&calls::finish_task(&id, &result))).await;
        }
    }

    /// A call to the website, made again for as long as it does not answer or asks to wait. In between it is left alone: a
    /// second, then two, up to a minute, and never as long as another computer waits.
    async fn steady<T>(&self, call: &Call<T>) -> Result<Answer<T>, Refusal> {
        let (mut pause, mut is_lost) = (PAUSE, false);
        loop {
            let refusal = match self.door.ask(call).await {
                Err(refusal) if refusal.is_unanswered() || refusal.status == 429 => refusal,
                answer => {
                    if is_lost && answer.is_ok() {
                        note(&format!("{} The website answers again.", clock()));
                    }
                    return answer;
                }
            };
            if !is_lost {
                let words = match refusal.status {
                    429 => &refusal.message,
                    _ => "The website does not answer. Trying again until it does.",
                };
                note(&format!("{} {words}", clock()));
            }
            is_lost = true;
            sleep(
                refusal
                    .wait
                    .unwrap_or_else(|| pause.mul_f64(rand::random_range(0.5..1.0))),
            )
            .await;
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
    }
}

const fn undone(problem: TaskProblem) -> TaskResult {
    TaskResult::Undone { problem }
}

/// Yes, when nobody is there to be asked.
async fn is_sure(question: &str) -> Result<bool, End> {
    if is_attended() {
        confirm(question, true).await
    } else {
        Ok(true)
    }
}

async fn sign_in(account: &ChatGpt) -> Result<(), End> {
    let is_another = match account.email() {
        Some(before) => !is_sure(&format!("Use the ChatGPT account of {before} again?")).await?,
        None => false,
    };
    let show = |address: &str| {
        let lines = [Some(SIGN_IN.to_owned()), ssh_words(address)];
        note(&lines.into_iter().flatten().collect::<Vec<_>>().join("\n"));
        show_link(address)
    };
    account.sign_in(show, is_another).await?;
    let email = account.email().unwrap_or_default();
    note(&format!(
        "You're using your ChatGPT plan ({email}). Manage usage: {}\n",
        chatgpt::USAGE_URL
    ));
    Ok(())
}

/// Claude's own sign-in, in this window, when the person says yes. AIHawk reads nothing of it.
async fn sign_in_to_claude(claude: &mut Claude) -> Result<(), End> {
    if is_sure(CLAUDE_SIGN_IN).await? {
        note(CLAUDE_ASKS);
        claude::sign_in().await;
    }
    if claude.check().await != State::Ready {
        return Err(signed_out(claude::SIGNED_OUT));
    }
    note(&format!(
        "You're using your Claude plan. Manage usage: {}\n",
        claude::USAGE_URL
    ));
    Ok(())
}

fn clock() -> impl std::fmt::Display {
    Local::now().format("%H:%M")
}

fn what_was_done(task: &TaskData, output: &Output) -> String {
    let count = |name| {
        output
            .get(name)
            .and_then(Value::as_array)
            .map_or(0, |list| list.len() as i64)
    };
    match task {
        TaskData::ScoreJobs(_) => format!("Scored {}.", plural(count("scores"), "job")),
        TaskData::TailorResume(_) => "Fitted your resume to a job.".into(),
        TaskData::DraftAnswers(_) => format!("Suggested {}.", plural(count("answers"), "answer")),
    }
}

#[cfg(test)]
mod tests;
