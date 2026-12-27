//! What the person's own AI worked out, the tasks it has, and the computers it runs on.
#![expect(unused_variables, reason = "what is `todo!()` is still to be written")]

mod link;

use std::collections::HashMap;

use contract::{
    AiStatus, AiTask, AiTaskInput, AnswerDraft, ApplicationId, ComputerId, FieldId, JobScore, ListingId,
    ProposedAnswer, Saved, Score, TaskId,
};
use store::{PersonId, Tx};

use crate::people::Person;
use crate::{Result, Server};

pub use link::{
    AskedToLink, HandedOut, LinkStarted, Linked, TaskResult, approve_link, find_link, greet, next_task, offered_plans,
    poll_link, start_link, sweep_links, take_result,
};

pub(crate) async fn status(server: &Server, person: &Person) -> Result<AiStatus> {
    todo!()
}

pub(crate) async fn forget_computer(server: &Server, person: &Person, computer: &ComputerId) -> Result<AiStatus> {
    todo!()
}

pub(crate) async fn start(server: &Server, person: &Person, input: AiTaskInput) -> Result<AiTask> {
    todo!()
}

pub(crate) async fn task(server: &Server, person: &Person, task: &TaskId) -> Result<AiTask> {
    todo!()
}

pub(crate) async fn save_scores(server: &Server, person: &Person, scores: Vec<JobScore>) -> Result<Saved> {
    todo!()
}

pub(crate) async fn save_answer_drafts(
    server: &Server,
    person: &Person,
    application: &ApplicationId,
    drafts: Vec<ProposedAnswer>,
) -> Result<Saved> {
    todo!()
}

/// The saved scores of these jobs.
pub async fn scores_for(server: &Server, person: &Person, listings: &[ListingId]) -> Result<HashMap<ListingId, Score>> {
    todo!()
}

/// The answers proposed for the form of this application.
pub async fn answer_drafts_for(
    server: &Server,
    person: &Person,
    application: &ApplicationId,
) -> Result<HashMap<FieldId, AnswerDraft>> {
    todo!()
}

/// The words of the resume that goes with applications, with the name of its file. Empty when it is a picture of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeText {
    pub file_name: String,
    pub text: String,
}

pub async fn resume_text(server: &Server, person: &Person) -> Result<ResumeText> {
    todo!()
}

/// Deletes scores, drafts, tasks and any AI key left from before, in the transaction that deletes all of the person's
/// data. The drafts go with their applications.
pub async fn erase_ai(tx: &mut Tx, person: PersonId) -> Result<(), sqlx::Error> {
    for erase in [
        "DELETE FROM job_scores WHERE person_id = $1",
        "DELETE FROM ai_keys WHERE person_id = $1",
        "DELETE FROM ai_tasks WHERE person_id = $1",
        "DELETE FROM link_codes WHERE person_id = $1",
    ] {
        sqlx::query(erase).bind(person).execute(&mut *tx).await?;
    }
    Ok(())
}

/// For the schedule: tasks nobody works on any more.
pub async fn sweep_tasks(server: &Server) -> Result<()> {
    todo!()
}
