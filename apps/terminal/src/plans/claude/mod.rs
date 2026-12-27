//! The person's own Claude plan at work: the Claude Code they installed and signed in to themselves, run as it is, on this
//! computer. AIHawk starts the program and reads its answer, and nothing else: it never reads, copies or sends Claude's
//! sign-in or any file of Claude's, and the sign-in is done in Claude's own way (`claude auth login`).
//! https://code.claude.com/docs/en/legal-and-compliance
//!
//! Claude Code is run for one of the three fixed tasks at a time, with no tools, no settings, no plugins, no MCP servers and
//! no instructions of the person's folders, in an empty folder of its own, and held to the shape of the answer. What
//! strangers wrote, the jobs and the forms, goes in as the message on its input, never as instructions. A job's text can
//! still steer the answer. Claude Code tells the model the email address of its Claude account and the folder it runs in, so
//! those are taken out of each answer.

mod hidden;
mod program;
mod running;
mod said;

use super::tasks::{answered, data_of};
use super::{Output, PlanError, Trouble};
use chrono::Utc;
use contract::TaskData;
pub use program::{State, sign_in, why_missing};
use program::{find, for_a_task, is_too_old, status};
use running::Running;
use said::Said;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::time::timeout;

/// Where the person sees what their plan used.
pub const USAGE_URL: &str = "https://claude.ai/settings/usage";
/// How long one task may take. The website gives a task to someone else after 240 seconds.
const PATIENCE: Duration = Duration::from_secs(200);
/// After a limit nothing is asked for this long, in seconds. After paid extra usage, until the plan can be used again, up to
/// a week.
const REST: i64 = 900;
const LONGEST_REST: i64 = 7 * 24 * 3600;

pub const SIGNED_OUT: &str = "Claude Code on this computer is not signed in with a Claude plan. Run claude auth login, sign in \
     with your Claude account, then try again.";
pub const TOO_OLD: &str = "Claude Code on this computer may be too old for this. Run claude update, then try again.";
const LIMIT: &str = "Your Claude plan is at its limit for now. Claude shows when it can be used again, at \
     https://claude.ai/settings/usage.";
const NO_ANSWER: &str = "Claude gave no answer that can be used. Try again.";
const TOO_SLOW: &str = "Claude took too long. Try again in a few minutes.";

const fn failed() -> PlanError {
    PlanError {
        trouble: Trouble::Failed,
        words: std::borrow::Cow::Borrowed(NO_ANSWER),
    }
}

/// The Claude plan of the person who signed in to Claude Code on this computer.
pub struct Claude {
    /// How it was when it was last looked at. Looking takes a second, so it is done only in `check`.
    state: Option<State>,
    /// In seconds since 1970.
    rests_until: i64,
    /// Where it is kept until when nothing is asked after paid extra usage, so that a new start asks nothing either.
    rest: PathBuf,
}

impl Claude {
    pub fn new(rest: PathBuf) -> Self {
        Self {
            state: None,
            rests_until: kept_rest(&rest),
            rest,
        }
    }

    pub fn is_ready(&self) -> bool {
        find().is_some() && self.state != Some(State::SignedOut)
    }

    /// Whether the plan was at its limit a short time ago.
    pub fn is_resting(&self) -> bool {
        now() < self.rests_until
    }

    /// Looks again whether Claude Code is here, new enough and signed in.
    pub async fn check(&mut self) -> State {
        let state = if is_too_old().await { State::Old } else { status().await };
        self.state = Some(state);
        state
    }

    pub async fn ask(&mut self, task: &TaskData) -> Result<Output, PlanError> {
        if self.is_resting() {
            return Err(PlanError::new(Trouble::Limit, LIMIT));
        }
        let missing = || PlanError::new(Trouble::NotAllowed, why_missing());
        let program = find().ok_or_else(missing)?;
        if self.state != Some(State::Ready) {
            // The person may have signed in to Claude Code with something else since they chose it here.
            match self.check().await {
                State::Ready => {}
                State::SignedOut => return Err(PlanError::new(Trouble::SignedOut, SIGNED_OUT)),
                State::Old => return Err(PlanError::new(Trouble::NotAllowed, TOO_OLD)),
                State::Missing => return Err(missing()),
            }
        }
        let answer = self.in_time(&program, task).await;
        match &answer {
            Err(error) if error.trouble == Trouble::Limit => self.rests_until = now() + REST,
            Err(error) if error.trouble == Trouble::SignedOut => self.state = Some(State::SignedOut),
            _ => {}
        }
        answer
    }

    /// One that takes too long is stopped.
    async fn in_time(&mut self, program: &Path, task: &TaskData) -> Result<Output, PlanError> {
        let answer = timeout(PATIENCE, self.run(program, task)).await;
        answer.unwrap_or(Err(PlanError::new(Trouble::Busy, TOO_SLOW)))
    }

    async fn run(&mut self, program: &Path, task: &TaskData) -> Result<Output, PlanError> {
        let missing = |_| PlanError::new(Trouble::NotAllowed, why_missing());
        let empty = tempfile::Builder::new()
            .prefix("aihawk-claude-")
            .tempdir()
            .map_err(missing)?;
        let mut command = for_a_task(program, task.kind());
        command.current_dir(empty.path());
        let mut running = Running::start(command).map_err(missing)?;
        let (mut input, output) = running.pipes().ok_or_else(failed)?;
        // Every @ is written \u0040, the same in JSON, so that no file is named to Claude Code with @.
        let given = data_of(task).replace('@', "\\u0040");
        // Written and read at once: one that answers before it read everything must not leave both waiting for each other.
        let write = async move {
            // One that went away before it read all of it says why in what it wrote.
            let _ = input.write_all(given.as_bytes()).await;
        };
        let read = said::read(output);
        tokio::pin!(read);
        let said = tokio::select! {
            biased;
            said = &mut read => said,
            () = write => read.await,
        }?;
        let was_killed = running.ended().await;
        drop(running);
        let Some(result) = &said.result else {
            return Err(self.without_a_word(&said, was_killed).await);
        };
        if said.is_overage {
            self.rest_after_extra_usage(said.resets_at);
        }
        let output = answered(task, said.answer(result)?).ok_or_else(failed)?;
        Ok(hidden::without_this_computer(output, task, empty.path()))
    }

    /// It ended and gave no answer.
    async fn without_a_word(&self, said: &Said, was_killed: bool) -> PlanError {
        if said.is_limit {
            PlanError::new(Trouble::Limit, LIMIT)
        } else if was_killed {
            // Something on this computer ended it, which says nothing of the plan.
            failed()
        } else if status().await == State::SignedOut {
            // Often nobody is signed in, or it is too old for one of its options.
            PlanError::new(Trouble::SignedOut, SIGNED_OUT)
        } else {
            PlanError::new(Trouble::NotAllowed, TOO_OLD)
        }
    }

    /// Past the plan's limit Claude Code goes on with paid extra usage. Only the plan is used: the answer that came is kept,
    /// and nothing more is asked until the plan can be used again.
    fn rest_after_extra_usage(&mut self, resets_at: Option<i64>) {
        let wait = resets_at.map_or(REST, |at| at - now());
        self.rests_until = now() + wait.clamp(REST, LONGEST_REST);
        if let Some(folder) = self.rest.parent() {
            let _ = fs::create_dir_all(folder);
        }
        // One that cannot be written still holds for this run.
        let _ = fs::write(&self.rest, self.rests_until.to_string());
    }
}

fn now() -> i64 {
    Utc::now().timestamp()
}

fn kept_rest(path: &Path) -> i64 {
    let until = fs::read_to_string(path).ok();
    let until = until
        .and_then(|until| until.trim().parse::<f64>().ok())
        .map_or(0, |until| until as i64);
    // A clock that was wrong when it was written does not hold the plan back longer than a rest can be.
    if until - now() <= LONGEST_REST { until } else { 0 }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn one_that_takes_too_long_is_stopped_whole() {
        let folder = tempfile::tempdir().unwrap();
        let (program, ids) = (folder.path().join("claude"), folder.path().join("ids"));
        let script = format!("#!/bin/sh\nsleep 60 & echo $$ $! > '{}'\nsleep 60\n", ids.display());
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let job = json!({
            "listingId": "lst_1", "title": "Engineer", "company": "Northwind Robotics", "locations": [], "workplace": null, "employment": null,
            "salary": null, "description": "Python",
        });
        let input = json!({ "resume": "I know Python.", "jobs": [job] });
        let task = json!({ "taskId": "t1", "kind": "score_jobs", "input": input, "answerWithinSeconds": 240 });
        let task = super::super::read(task).unwrap().data;
        let mut claude = Claude::new(folder.path().join("rest"));
        let asked = claude.in_time(&program, &task);
        tokio::pin!(asked);
        while !ids.exists() {
            assert!(timeout(Duration::from_millis(20), &mut asked).await.is_err());
        }
        // From here the clock runs on whenever everyone waits.
        tokio::time::pause();
        let error = asked.await.unwrap_err();
        assert_eq!(error, PlanError::new(Trouble::Busy, TOO_SLOW));
        let ids = fs::read_to_string(ids).unwrap();
        for id in ids.split_whitespace() {
            let is_there = || {
                let looked = std::process::Command::new("ps")
                    .args(["-o", "stat=", "-p", id])
                    .output()
                    .unwrap();
                String::from_utf8_lossy(&looked.stdout)
                    .trim_start()
                    .starts_with(['S', 'R', 'D'])
            };
            for _ in 0..200 {
                if is_there() {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            assert!(!is_there(), "{id}");
        }
    }
}
