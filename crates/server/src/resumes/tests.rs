mod background;
mod draft;
mod facts;
mod file;
mod tailored;

use contract::{ApiError, Language, Paper, PersonApi, ResumeDocument, ResumeDraftInput, ResumeLook, Template};
use resume::samples::nurse;
use serde_json::Value;

use crate::testing::{SignedIn, TestServer};

const LOOK: ResumeLook = ResumeLook {
    template: Template::Modern,
    paper: Paper::Letter,
    language: Language::En,
};

const TRIAGE: &str = "Triage of up to 40 patients per shift in an emergency department of 32 beds.";

fn reworded(mut document: ResumeDocument, highlight: &str) -> ResumeDocument {
    document.work[0].highlights[0] = highlight.into();
    document
}

/// The nurse's resume in better words, and with nothing new.
fn better() -> ResumeDocument {
    reworded(nurse(), TRIAGE)
}

fn input(document: ResumeDocument) -> ResumeDraftInput {
    ResumeDraftInput {
        document,
        look: LOOK,
        unsure: None,
        replaces: None,
    }
}

fn drawn(document: &ResumeDocument) -> Vec<u8> {
    let day = "2026-09-14".parse().unwrap();
    paper::Drawing::new(document, &LOOK).unwrap().pdf(day)
}

async fn with_upload(test: &TestServer, document: &ResumeDocument) -> SignedIn {
    let someone = test.signed_in("dana@example.com").await;
    let file = contract::File {
        bytes: drawn(document),
        file_name: "mine.pdf".into(),
    };
    someone.api.put_resume(file).await.unwrap();
    someone
}

async fn with_draft(test: &TestServer, document: ResumeDocument) -> SignedIn {
    let someone = test.signed_in("dana@example.com").await;
    someone.api.resumes().save_draft(input(document)).await.unwrap();
    someone
}

fn refused<T: std::fmt::Debug>(answer: Result<T, ApiError>) -> (u16, String) {
    let ApiError { status, code, .. } = answer.unwrap_err();
    (status, code)
}

/// What a refusal is compared with.
fn as_told(status: u16, code: &str) -> (u16, String) {
    (status, code.into())
}

fn json(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

/// How much was counted against a limit of this person.
async fn counted(test: &TestServer, limit: &str, someone: &SignedIn) -> Option<i32> {
    let count = sqlx::query_scalar("SELECT count FROM rate_limits WHERE key = $1");
    let count = count.bind(format!("{limit}:{}", someone.person.id));
    count.fetch_optional(&test.server.db).await.unwrap()
}
