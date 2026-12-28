//! The PDF that goes with applications, uploaded or built here, and the versions of it for single jobs.

mod background;
mod draft;
mod drawing;
mod facts;
mod fields;
mod file;
mod reading;
mod tailored;
#[cfg(test)]
mod tests;

use store::{PersonId, Tx};

pub(crate) use background::{check_background, read_background};
pub use draft::draft_pictures;
pub(crate) use draft::{read_draft, read_upload, render, save_draft, use_draft};
pub(crate) use facts::{facts_for, fitting};
pub use fields::structured_for;
pub(crate) use file::read_visitors_resume;
pub use file::{delete_resume, drop_unused, get_resume, keep_resume, put_resume, resume_version, too_large};
pub use reading::{child, pdf_text, read_pdf};
pub use resume::read::PdfText;
pub(crate) use tailored::{approve_tailored, delete_tailored, list_tailored, propose, render_tailored};
pub use tailored::{approved_resume_for, not_there, tailored_pictures, tailored_state_for};

/// Deletes the draft, every tailored version and what jobs are compared with, in the transaction that deletes the resume or all of the data.
pub async fn erase_resumes(tx: &mut Tx, person: PersonId) -> Result<(), sqlx::Error> {
    for erase in [
        "DELETE FROM resume_drafts WHERE person_id = $1",
        "DELETE FROM built_resumes WHERE person_id = $1",
        "DELETE FROM resume_facts WHERE person_id = $1",
        "DELETE FROM tailored_resumes WHERE person_id = $1",
    ] {
        sqlx::query(erase).bind(person).execute(&mut *tx).await?;
    }
    Ok(())
}

/// Work that keeps a processor busy, on a thread where it holds up nobody else.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    match tokio::task::spawn_blocking(work).await {
        Ok(done) => done,
        // It panicked, and that is this request's own, as if there were no other thread.
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    }
}
