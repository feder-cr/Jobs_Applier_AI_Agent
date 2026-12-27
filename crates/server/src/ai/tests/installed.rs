//! The terminal that people have installed today, in Python, links to this server and works for it. This needs a Python
//! that has it and what its tests need, and the folder of those tests:
//!
//! ```sh
//! uv venv /tmp/terminal && uv pip install --python /tmp/terminal ".[dev]"
//! PYTHON=/tmp/terminal/bin/python cargo test -p server installed -- --ignored
//! ```

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use contract::{
    AiApi, AiPlan, AiProviderId, AiTask, AiTaskInput, AiTaskState, FieldValue, ResumeApi, ResumeDraftInput,
};
use resume::samples::nurse;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::process::{Child, ChildStdout, Command};
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use super::answers::form;
use super::{BUILT, has_failed, score_jobs, site};
use crate::ai::approve_link;
use crate::testing::{SignedIn, TestServer};

/// A person's computer, with the terminal running on it.
struct Installed {
    plan: AiPlan,
    folder: PathBuf,
    program: Child,
    said: Lines<BufReader<ChildStdout>>,
}

impl Installed {
    fn starts(plan: AiPlan, site: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("aihawk-{}", Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let here = concat!(env!("CARGO_MANIFEST_DIR"), "/src/ai/tests/installed.py");
        let tests = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests");
        let python = std::env::var("PYTHON").expect("PYTHON says where the terminal is installed");
        // What it says and what goes wrong come out together.
        let mut program = Command::new("sh")
            .args(["-c", r#"exec "$0" "$@" 2>&1"#, &python, here, tests, plan.as_str()])
            .arg(&folder)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &folder)
            .env("AIHAWK_API", site)
            .env("PYTHONUNBUFFERED", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let said = BufReader::new(program.stdout.take().unwrap()).lines();
        Self {
            plan,
            folder,
            program,
            said,
        }
    }

    /// The rest of the next line that begins with this.
    async fn says(&mut self, words: &str) -> String {
        let mut before = Vec::new();
        let found = async {
            while let Some(line) = self.said.next_line().await.unwrap() {
                if let Some(at) = line.find(words) {
                    return Some(line[at + words.len()..].trim().to_owned());
                }
                before.push(line);
            }
            None
        };
        let found = timeout(Duration::from_secs(60), found).await.ok().flatten();
        found.unwrap_or_else(|| panic!("it never said {words:?}, but {before:#?}"))
    }

    /// What its plan answers from now on, and how long it takes over that.
    fn will_answer(&self, answer: Value, sleeps: u32) {
        let write = |file: &str, content: &Value| std::fs::write(self.folder.join(file), content.to_string()).unwrap();
        if self.plan == AiPlan::Chatgpt {
            return write("answer.json", &answer);
        }
        let plan = std::fs::read(self.folder.join("plan.json")).unwrap();
        let mut plan: Value = serde_json::from_slice(&plan).unwrap();
        (plan["answer"], plan["sleep"]) = (answer, sleeps.into());
        write("plan.json", &plan);
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder).unwrap();
    }
}

impl TestServer {
    async fn ends_up(&self, jane: &SignedIn, input: AiTaskInput) -> AiTask {
        let started = jane.api.start(input).await.unwrap();
        let ends = async {
            loop {
                let task = jane.api.task(&started.task_id).await.unwrap();
                if !matches!(task.state, AiTaskState::Waiting | AiTaskState::Working) {
                    return task;
                }
                sleep(Duration::from_millis(50)).await;
            }
        };
        timeout(Duration::from_secs(60), ends).await.expect("it ends")
    }
}

async fn does_all_three_things(plan: AiPlan, provider: AiProviderId) {
    let test = TestServer::new().await;
    let jane = test.with_a_resume("jane.installed@example.com").await;
    let draft = json!({ "document": nurse(), "look": { "template": "classic", "paper": "letter", "language": "en" } });
    let draft: ResumeDraftInput = contract::read(draft).unwrap();
    jane.api.save_draft(draft).await.unwrap();
    let application_id = test.waits_for(&jane, form()).await;
    let site = site::open(&test.server).await;

    let mut computer = Installed::starts(plan, &site);
    let code = computer.says("Type this code on AIHawk's website: ").await;
    assert!(approve_link(&test.server, &jane.person, &code).await.unwrap());
    assert_eq!(computer.says("Linked to ").await, "jane.installed@example.com.");
    computer.says("Ready.").await;
    let mut status = jane.api.status().await.unwrap();
    while status.active.is_none() {
        // It says hello once more after the person signed in to ChatGPT.
        sleep(Duration::from_millis(50)).await;
        status = jane.api.status().await.unwrap();
    }
    assert_eq!((status.active, status.computers.len()), (Some(provider), 1));

    let scored = test.ends_up(&jane, score_jobs(&["job_austin", "job_berlin"])).await;
    assert_eq!((scored.state, scored.message), (AiTaskState::Done, None));
    let austin = (5, "You know what Harborlight asks for.".into());
    assert_eq!(test.score_of(&jane, "job_austin").await, Some(austin));
    computer.says("Scored 2 jobs.").await;

    let shorter = "Triage up to 40 patients a shift in an emergency department.";
    let work = json!([{ "job": 1, "lines": [{ "line": 1, "text": shorter }] }]);
    let fits = json!({ "headline": "", "summary": "", "work": work, "skills": [], "projects": [] });
    computer.will_answer(fits, 0);
    let listing_id = "job_austin".into();
    let fitted = test.ends_up(&jane, AiTaskInput::TailorResume { listing_id }).await;
    assert_eq!((fitted.state, fitted.message), (AiTaskState::Done, None));
    let proposed = jane.api.tailored().await.unwrap().remove(0);
    assert_eq!(proposed.document.work[0].highlights, [shorter]);
    computer.says("Fitted your resume to a job.").await;

    let tool = json!({ "fieldId": "tool", "from": "resume", "quote": BUILT, "value": ["A booking service."] });
    computer.will_answer(json!({ "answers": [tool] }), 0);
    let input = AiTaskInput::DraftAnswers {
        application_id: application_id.clone(),
    };
    let drafted = test.ends_up(&jane, input.clone()).await;
    assert_eq!((drafted.state, drafted.message), (AiTaskState::Done, None));
    let drafts = test.drafts(&jane, &application_id).await;
    assert_eq!(drafts["tool"].value, FieldValue::Text("A booking service.".into()));
    computer.says("Suggested 1 answer.").await;

    if plan == AiPlan::Claude {
        // Stopped by the person in the middle of a task, it gives the task back at once.
        computer.will_answer(json!({ "answers": [] }), 60);
        let started = jane.api.start(input).await.unwrap();
        while !computer.folder.join("runs.jsonl").exists() || runs(&computer.folder) < 4 {
            sleep(Duration::from_millis(50)).await;
        }
        let id = computer.program.id().unwrap().to_string();
        assert!(
            Command::new("kill")
                .args(["-INT", &id])
                .status()
                .await
                .unwrap()
                .success()
        );
        computer.says("Stopped. This computer takes no more work.").await;
        test.later.idle().await;
        let stopped = jane.api.task(&started.task_id).await.unwrap();
        assert!(
            has_failed(&stopped, "Your computer could not finish this."),
            "{stopped:?}"
        );
    } else {
        // The person no longer wants it, and it hears so on its next call.
        jane.api
            .forget_computer(&status.computers[0].computer_id)
            .await
            .unwrap();
        computer
            .says("This computer is not linked to the website any more.")
            .await;
    }
    timeout(Duration::from_secs(10), computer.program.wait())
        .await
        .expect("it ends by itself")
        .unwrap();
}

/// How often its Claude Code was asked to do a task.
fn runs(folder: &std::path::Path) -> usize {
    let runs = std::fs::read_to_string(folder.join("runs.jsonl")).unwrap();
    runs.lines().filter(|run| run.contains(r#""args": ["-p""#)).count()
}

#[tokio::test]
#[ignore = "needs Python with the terminal"]
async fn an_installed_terminal_does_all_three_things_with_a_claude_plan() {
    does_all_three_things(AiPlan::Claude, AiProviderId::ClaudePlan).await;
}

#[tokio::test]
#[ignore = "needs Python with the terminal"]
async fn an_installed_terminal_does_all_three_things_with_a_chatgpt_plan() {
    does_all_three_things(AiPlan::Chatgpt, AiProviderId::ChatgptPlan).await;
}
