//! What a person's computer and the site say to each other while its plan does the thinking: `docs/link-protocol.md`.
//! Everything goes out from the computer. It gets a kind of task with its data, and never an instruction.
//!
//! A refusal is an [`ApiError`](crate::ApiError) here as everywhere. How a task ended is told as an
//! [`AiTask`](crate::AiTask).

use crate::ai::{AiPlan, AiTaskKind, PlanState};
use crate::applications::Choice;
use crate::ids::{ApiKey, FieldId, ListingId, TaskId};
use crate::jobs::Workplace;
use crate::resume::Spoken;
use crate::shape::{names, shape};
use crate::text::Typed;
use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::fmt;

/// What the computer that began a link asks with. Whoever has it gets the key, so it does not show itself in a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Validate, JsonSchema)]
#[serde(transparent)]
#[garde(transparent)]
#[schemars(inline, description = "")]
pub struct LinkSecret(#[garde(length(chars, min = 1, max = 100))] String);

impl LinkSecret {
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for LinkSecret {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str("LinkSecret(…)")
    }
}

shape! {
    /// `POST /link/start`: the name the person knows this computer by.
    LinkStart {
        #[garde(dive)]
        device: Typed<1, 60>,
    }

    /// The person types `code` at `url`. That is what shows that they sit at this computer, so the code never goes into
    /// the address.
    LinkStarted {
        secret: LinkSecret,
        code: String,
        url: String,
        expires_in_seconds: u32,
        ask_again_after_seconds: u32,
    }

    /// `POST /link/poll`
    LinkPoll {
        #[garde(dive)]
        secret: LinkSecret,
    }
}

/// The key is handed out once, with the address of the account the computer now works for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum LinkPolled {
    /// The person has not said yes so far.
    Waiting,
    Linked {
        api_key: ApiKey,
        email: String,
    },
}

/// `POST /link/hello`: the plan this computer works with, and how it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Validate)]
#[serde(rename_all = "camelCase")]
#[garde(allow_unvalidated)]
pub struct LinkHello {
    pub tasks_version: i64,
    pub plan: AiPlan,
    pub state: PlanState,
}

impl<'de> Deserialize<'de> for LinkHello {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged, rename_all_fields = "camelCase")]
        enum Said {
            Now {
                tasks_version: i64,
                plan: AiPlan,
                state: PlanState,
            },
            /// How a program spoke before there were two plans. Some are still installed.
            Before { tasks_version: i64, chatgpt: PlanState },
        }
        Ok(match Said::deserialize(from)? {
            Said::Now {
                tasks_version,
                plan,
                state,
            } => Self {
                tasks_version,
                plan,
                state,
            },
            Said::Before { tasks_version, chatgpt } => Self {
                tasks_version,
                plan: AiPlan::Chatgpt,
                state: chatgpt,
            },
        })
    }
}

/// `GET /link/next`: one task, for this computer alone and for so long.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct LinkTask {
    #[garde(skip)]
    pub task_id: TaskId,
    #[serde(flatten)]
    #[garde(dive)]
    pub data: TaskData,
    #[garde(skip)]
    pub answer_within_seconds: u32,
}

/// All that a computer takes. Strangers wrote parts of it: it is data for a model, apart from what the model is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Validate)]
#[serde(tag = "kind", content = "input", rename_all = "snake_case")]
pub enum TaskData {
    ScoreJobs(#[garde(dive)] JobsToScore),
    TailorResume(#[garde(dive)] Box<ResumeToFit>),
    DraftAnswers(#[garde(dive)] QuestionsToAnswer),
}

impl TaskData {
    pub const fn kind(&self) -> AiTaskKind {
        match self {
            Self::ScoreJobs(_) => AiTaskKind::ScoreJobs,
            Self::TailorResume(_) => AiTaskKind::TailorResume,
            Self::DraftAnswers(_) => AiTaskKind::DraftAnswers,
        }
    }
}

shape! {
    JobsToScore {
        #[garde(length(chars, max = 60_000))]
        resume: String,
        #[garde(length(min = 1, max = 10), dive)]
        jobs: Vec<JobToScore>,
    }

    JobToScore {
        listing_id: ListingId,
        #[serde(flatten)]
        #[garde(dive)]
        about: JobAsData,
    }

    /// What a job says about itself.
    JobAsData {
        title: String,
        company: String,
        locations: Vec<String>,
        workplace: Workplace | null,
        employment: String | null,
        salary: String | null,
        #[garde(length(chars, max = 6000))]
        description: String,
    }

    ResumeToFit {
        resume: NumberedResume,
        #[garde(dive)]
        job: JobAsData,
    }

    /// The person's resume, without their name and the ways to reach them. The answer names its parts by these numbers.
    NumberedResume {
        headline: String | null,
        summary: String | null,
        work: Vec<NumberedJob>,
        skills: Vec<NumberedSkills>,
        projects: Vec<NumberedProject>,
        education: Vec<NamedSchool>,
        certificates: Vec<String>,
        languages: Vec<Spoken>,
    }

    NumberedJob {
        job: usize,
        title: String,
        employer: String,
        from: String | null,
        to: String | null,
        lines: Vec<NumberedLine>,
    }

    NumberedLine { line: usize, text: String }

    NumberedSkills { group: usize, name: String, keywords: Vec<String> }

    NumberedProject { project: usize, name: String, description: String | null }

    NamedSchool { study_type: String | null, area: String | null, institution: String }

    QuestionsToAnswer {
        #[garde(length(chars, max = 60_000))]
        resume: String,
        /// What else the person told, line by line.
        details: Vec<String>,
        job: NamedJob,
        questions: Vec<AskedQuestion>,
    }

    NamedJob { title: String | null, company: String | null }

    AskedQuestion {
        field_id: FieldId,
        section: String | null,
        question: String,
        kind: String,
        options: Vec<Choice> | null,
    }
}

names! {
    TaskProblem { SignedOut = "signed_out", Limit = "limit", Failed = "failed" }
}

/// `POST /link/tasks/{taskId}/result`: how a task ended on the computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Validate)]
#[serde(untagged)]
#[garde(allow_unvalidated)]
pub enum TaskResult {
    /// What the model answered. The site holds it against the task's schema, and against what the person said.
    Done {
        output: Map<String, Value>,
    },
    Undone {
        problem: TaskProblem,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Misfit, read};
    use serde_json::json;

    const READY: LinkHello = LinkHello {
        tasks_version: 1,
        plan: AiPlan::Claude,
        state: PlanState::Ready,
    };

    #[test]
    fn a_computer_is_named_as_the_person_knows_it() {
        let device = |name: &str| read::<LinkStart>(json!({ "device": name })).map(|start| start.device.into_string());
        assert_eq!(device("  Jane's laptop\n").as_deref(), Ok("Jane's laptop"));
        assert_eq!(device(&"🦅".repeat(60)), Ok("🦅".repeat(60)));
        for wrong in ["", "  ", &"x".repeat(61)] {
            let Misfit { fields } = device(wrong).unwrap_err();
            assert_eq!(fields.keys().collect::<Vec<_>>(), ["device"], "{wrong}");
        }
    }

    #[test]
    fn a_secret_has_a_length_and_does_not_show_itself() {
        let secret = |secret: &str| read::<LinkPoll>(json!({ "secret": secret }));
        let good = secret("abc").unwrap();
        assert_eq!(good.secret.reveal(), "abc");
        assert_eq!(format!("{good:?}"), "LinkPoll { secret: LinkSecret(…) }");
        assert!(secret(&"x".repeat(100)).is_ok());
        assert!(secret("").is_err() && secret(&"x".repeat(101)).is_err());
    }

    #[test]
    fn the_key_comes_with_the_yes() {
        assert_eq!(json!(LinkPolled::Waiting), json!({ "state": "waiting" }));
        let linked = LinkPolled::Linked {
            api_key: ApiKey::new("ahk_secret"),
            email: "jane@example.com".into(),
        };
        let wire = json!({ "state": "linked", "apiKey": "ahk_secret", "email": "jane@example.com" });
        assert_eq!(json!(linked), wire);
        assert_eq!(serde_json::from_value::<LinkPolled>(wire).unwrap(), linked);
    }

    #[test]
    fn hello_is_heard_as_it_is_said_now_and_as_it_was_before_there_were_two_plans() {
        let now = json!({ "tasksVersion": 1, "plan": "claude", "state": "ready" });
        assert_eq!(json!(READY), now);
        assert_eq!(read(now.clone()), Ok(READY));
        let before = LinkHello {
            plan: AiPlan::Chatgpt,
            state: PlanState::Limit,
            ..READY
        };
        assert_eq!(read(json!({ "tasksVersion": 1.0, "chatgpt": "limit" })), Ok(before));
        // Whoever says both is a program of today.
        let mut both = now.clone();
        both["chatgpt"] = json!("limit");
        assert_eq!(read(both), Ok(READY));
        for (name, wrong) in [
            ("tasksVersion", json!("1")),
            ("tasksVersion", json!(1.5)),
            ("plan", json!("gemini")),
            ("state", json!("asleep")),
            ("state", Value::Null),
        ] {
            let mut hello = now.clone();
            hello[name] = wrong;
            assert!(read::<LinkHello>(hello.clone()).is_err(), "{hello}");
        }
    }

    /// As the site has always sent it.
    fn task(kind: &str, input: &Value) -> Value {
        json!({ "taskId": "task_1", "kind": kind, "input": input, "answerWithinSeconds": 240 })
    }

    fn job(description: &str) -> Value {
        json!({ "title": "Nurse", "company": "Harborlight", "locations": ["Austin"], "workplace": "onsite",
            "employment": null, "salary": "$40 an hour", "description": description })
    }

    fn scored(description: &str) -> Value {
        let mut job = job(description);
        job["listingId"] = json!("job_1");
        job
    }

    #[test]
    fn a_task_of_each_kind_is_read_and_written_as_it_was() {
        let resume = json!({
            "headline": null,
            "summary": "Ten years.",
            "work": [{ "job": 1, "title": "Nurse", "employer": "St. Mary", "from": "2016-03", "to": null,
                "lines": [{ "line": 1, "text": "Triage." }] }],
            "skills": [{ "group": 1, "name": "Clinical", "keywords": ["Triage"] }],
            "projects": [{ "project": 1, "name": "Rota", "description": null }],
            "education": [{ "studyType": "BSN", "area": null, "institution": "UT Austin" }],
            "certificates": ["CCRN"],
            "languages": [{ "language": "English", "fluency": null }],
        });
        let questions = json!([{ "fieldId": "q_1", "section": null, "question": "Shift?", "kind": "radio",
            "options": [{ "label": "Days", "value": "1" }] }]);
        for (kind, input) in [
            ("score_jobs", json!({ "resume": "Jane", "jobs": [scored("Care.")] })),
            ("tailor_resume", json!({ "resume": resume, "job": job("") })),
            (
                "draft_answers",
                json!({ "resume": "Jane", "details": ["Name: Jane"], "job": { "title": "Nurse", "company": null },
                    "questions": questions }),
            ),
        ] {
            let wire = task(kind, &input);
            let read: LinkTask = read(wire.clone()).unwrap();
            assert_eq!(read.data.kind().as_str(), kind);
            assert_eq!(json!(read), wire);
        }
    }

    #[test]
    fn a_task_that_no_site_of_ours_would_send_is_not_taken() {
        let good = |jobs: Vec<Value>| json!({ "resume": "Jane", "jobs": jobs });
        let takes = |kind: &str, input: Value| read::<LinkTask>(task(kind, &input)).is_ok();
        assert!(takes("score_jobs", good(vec![scored(&"x".repeat(6000)); 10])));
        // What is new to this program is passed over.
        let mut newer = good(vec![scored("")]);
        newer["command"] = json!("ls");
        let taken: LinkTask = read(task("score_jobs", &newer)).unwrap();
        assert!(!json!(taken).to_string().contains("ls"));

        assert!(!takes("run_command", newer));
        assert!(!takes("score_jobs", good(vec![])));
        assert!(!takes("score_jobs", good(vec![scored(""); 11])));
        assert!(!takes("score_jobs", good(vec![scored(&"x".repeat(6001))])));
        assert!(!takes("score_jobs", good(vec![job("")])), "without its id");
        let long = json!({ "resume": "x".repeat(60_001), "jobs": [scored("")] });
        assert!(!takes("score_jobs", long));
    }

    #[test]
    fn a_result_is_an_answer_or_what_went_wrong() {
        let done: TaskResult = read(json!({ "output": { "scores": [] } })).unwrap();
        assert!(matches!(&done, TaskResult::Done { output } if output.contains_key("scores")));
        assert_eq!(json!(done), json!({ "output": { "scores": [] } }));
        for problem in TaskProblem::ALL {
            let undone = TaskResult::Undone { problem: *problem };
            assert_eq!(json!(undone), json!({ "problem": problem }));
            assert_eq!(read(json!(undone)), Ok(undone));
        }
        for wrong in [
            json!({}),
            json!({ "output": "4" }),
            json!({ "output": [] }),
            json!({ "output": null }),
            json!({ "problem": "bored" }),
        ] {
            assert!(read::<TaskResult>(wrong.clone()).is_err(), "{wrong}");
        }
    }
}
