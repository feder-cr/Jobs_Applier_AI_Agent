//! The PDF that goes with applications, uploaded or built here, and the versions of it for single jobs.
#![expect(unused_variables, reason = "what is `todo!()` is still to be written")]

use contract::{
    File, ListingId, ResumeDocument, ResumeDraft, ResumeDraftInput, ResumeUploaded, TailoredResume, TailoredState,
};
use store::{PersonId, Tx};
use uuid::Uuid;

use crate::people::Person;
use crate::service::Candidate;
use crate::{Result, Server};

pub async fn put_resume(server: &Server, person: &Person, file: File) -> Result<ResumeUploaded> {
    todo!()
}

/// Refuses with 404 `no_resume` when there is none.
pub async fn get_resume(server: &Server, person: &Person) -> Result<File> {
    todo!()
}

/// Erases the resume and everything made from it. An application on its way keeps its copy until it is sent.
pub async fn delete_resume(server: &Server, person: &Person) -> Result<()> {
    todo!()
}

/// Keeps a file for an application and returns its version. The same bytes stay the same version.
pub async fn keep_resume(server: &Server, tx: &mut Tx, person: PersonId, file: &File) -> Result<Uuid> {
    todo!()
}

/// The bytes of one version, for an application that is waiting to be sent with it.
pub async fn resume_version(server: &Server, person: PersonId, version: Uuid) -> Result<Option<Vec<u8>>> {
    todo!()
}

/// Versions that no profile and no application needs any more.
pub async fn drop_unused(tx: &mut Tx, person: PersonId) -> Result<(), sqlx::Error> {
    todo!()
}

/// The resume the person approved for this job, to send instead of their usual one.
pub async fn approved_resume_for(server: &Server, person: &Person, listing: &ListingId) -> Result<Option<File>> {
    todo!()
}

/// Whether there is a resume made for this job, and whether the person approved it.
pub async fn tailored_state_for(
    server: &Server,
    person: &Person,
    listing: &ListingId,
) -> Result<Option<TailoredState>> {
    todo!()
}

/// Writes into the application what the resume in use says in fields: work, education, skills and links. Only for one
/// built here, because the person has checked those.
pub async fn structured_for(server: &Server, person: &Person, candidate: &mut Candidate) -> Result<()> {
    todo!()
}

/// Deletes the draft and every tailored version, in the transaction that deletes the resume or all of the data.
pub async fn erase_resumes(tx: &mut Tx, person: PersonId) -> Result<(), sqlx::Error> {
    for erase in [
        "DELETE FROM resume_drafts WHERE person_id = $1",
        "DELETE FROM built_resumes WHERE person_id = $1",
        "DELETE FROM tailored_resumes WHERE person_id = $1",
    ] {
        sqlx::query(erase).bind(person).execute(&mut *tx).await?;
    }
    Ok(())
}

/// What a PDF says, line by line, and the addresses behind its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfText {
    pub text: String,
    pub links: Vec<String>,
}

/// None when the file is damaged, locked with a password, made to be slow, or no PDF at all.
pub async fn read_pdf(bytes: Vec<u8>) -> Option<PdfText> {
    todo!()
}

pub(crate) async fn read_draft(server: &Server, person: &Person) -> Result<ResumeDraft> {
    todo!()
}

pub(crate) async fn read_upload(server: &Server, person: &Person) -> Result<ResumeDraft> {
    todo!()
}

pub(crate) async fn save_draft(server: &Server, person: &Person, input: ResumeDraftInput) -> Result<ResumeDraft> {
    todo!()
}

pub(crate) async fn render(server: &Server, person: &Person, input: ResumeDraftInput) -> Result<Vec<u8>> {
    todo!()
}

pub(crate) async fn use_draft(server: &Server, person: &Person) -> Result<ResumeUploaded> {
    todo!()
}

pub(crate) async fn list_tailored(server: &Server, person: &Person) -> Result<Vec<TailoredResume>> {
    todo!()
}

pub(crate) async fn propose(
    server: &Server,
    person: &Person,
    listing: &ListingId,
    document: ResumeDocument,
) -> Result<TailoredResume> {
    todo!()
}

pub(crate) async fn approve_tailored(
    server: &Server,
    person: &Person,
    listing: &ListingId,
    document: ResumeDocument,
) -> Result<TailoredResume> {
    todo!()
}

pub(crate) async fn delete_tailored(server: &Server, person: &Person, listing: &ListingId) -> Result<()> {
    todo!()
}

pub(crate) async fn render_tailored(server: &Server, person: &Person, listing: &ListingId) -> Result<Vec<u8>> {
    todo!()
}
