//! What the person's own AI worked out, the tasks it has, and the computers it runs on. Only the plans people pay for
//! themselves do the thinking, on their computers: there is no key to an AI here, and no sign-in to one.

mod answer;
mod computers;
mod drafts;
mod link;
mod score;
mod tailor;
mod tasks;
#[cfg(test)]
mod tests;

use contract::{ApiError, File};
use store::limits::{Limit, count_against};
use store::text::clean;
use store::{PersonId, Tx};

use crate::people::Person;
use crate::{Error, Result, Server, resumes};

pub(crate) use computers::{forget_computer, status};
pub(crate) use drafts::save_answer_drafts;
pub(crate) use score::save_scores;
pub(crate) use tasks::{start, task};

pub use computers::offered_plans;
pub use drafts::answer_drafts_for;
pub use link::{
    AskedToLink, approve_link, computer_with, find_link, greet, next_task, place_of, poll_link, require_offered,
    start_link, sweep_links, take_result,
};
pub use score::scores_for;
pub use tasks::sweep_tasks;

/// The words of the resume that goes with applications, with the name of its file. Empty when it is a picture of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeText {
    pub file_name: String,
    pub text: String,
}

pub async fn resume_text(server: &Server, person: &Person) -> Result<ResumeText> {
    /// More than a resume of ten pages has.
    const LONGEST: usize = 60_000;
    let File { bytes, file_name } = resumes::get_resume(server, person).await?;
    count_against(&server.db, Limit::Resume, person.id).await?;
    let read = resumes::read_pdf(bytes).await;
    let text = read.map(|read| clean(&read.text)).unwrap_or_default();
    Ok(ResumeText {
        file_name,
        text: first(&text, LONGEST).to_owned(),
    })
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

fn no_answer() -> Error {
    ApiError::new(422, "no_answer", "Your AI gave no usable answer. Try again.").into()
}

/// As JavaScript counts it, which is how the site has always held these limits.
fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The beginning of a text, `most` long as JavaScript counts it, and never half a letter.
fn first(text: &str, most: usize) -> &str {
    let mut left = most;
    let end = text.char_indices().find(|(_, one)| {
        let fits = one.len_utf16() <= left;
        left = left.saturating_sub(one.len_utf16());
        !fits
    });
    end.map_or(text, |(at, _)| &text[..at])
}
