//! Versions of a resume for one job. An AI proposes one, the person reads what is different and approves it, and from
//! then on it goes with their application to that job instead of their usual resume.

use chrono::{DateTime, Utc};
use contract::{
    ApiError, Extra, File, ListingId, ResumeChange, ResumeDocument, ResumeLook, TailoredResume, TailoredState,
};
use resume::{changes_between, check_tailored, clean_document, file_name_for, refuse_too_long};
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use store::db::Named;
use store::hold_person;
use store::seal::Purpose;
use store::text::clean_line;

use super::draft::read_draft;
use super::drawing::{draw, pdf, pdf_to_send, pictures};
use crate::jobs::job_now;
use crate::people::Person;
use crate::{Error, Result, Server};

const MOST: i64 = 200;

/// What is sealed of a version.
#[derive(Serialize, Deserialize)]
struct Content {
    document: ResumeDocument,
    /// The resume it was made from, as it was then.
    base: ResumeDocument,
    changes: Vec<ResumeChange>,
}

impl Content {
    fn new(base: ResumeDocument, document: ResumeDocument) -> Self {
        Self {
            changes: changes_between(&base, &document),
            document,
            base,
        }
    }

    fn open(server: &Server, person: &Person, sealed: &[u8]) -> Result<Self> {
        let secret = &server.settings.secret;
        Ok(secret.open_json(Purpose::TailoredResume, person.id, sealed)?)
    }

    fn seal(&self, server: &Server, person: &Person) -> Vec<u8> {
        let secret = &server.settings.secret;
        secret.seal_json(Purpose::TailoredResume, person.id, self)
    }
}

/// What everyone but the sending needs of a version.
macro_rules! columns {
    () => {
        "listing_id, job_title, company, state, content, look, created_at"
    };
}

#[derive(sqlx::FromRow)]
struct Row {
    listing_id: String,
    job_title: Option<String>,
    company: Option<String>,
    state: Named<TailoredState>,
    content: Vec<u8>,
    look: Json<ResumeLook>,
    created_at: DateTime<Utc>,
}

impl Row {
    fn with(self, content: Content) -> TailoredResume {
        TailoredResume {
            listing_id: self.listing_id.into(),
            job_title: self.job_title,
            company: self.company,
            state: self.state.0,
            document: content.document,
            look: self.look.0,
            changes: content.changes,
            created_at: self.created_at.into(),
        }
    }
}

pub(crate) async fn list_tailored(server: &Server, person: &Person) -> Result<Vec<TailoredResume>> {
    let rows: Vec<Row> = sqlx::query_as(concat!(
        "SELECT ",
        columns!(),
        " FROM tailored_resumes WHERE person_id = $1 ORDER BY created_at DESC, listing_id"
    ))
    .bind(person.id)
    .fetch_all(&server.db)
    .await?;
    rows.into_iter()
        .map(|row| {
            let content = Content::open(server, person, &row.content)?;
            Ok(row.with(content))
        })
        .collect()
}

/// Checked against the resume, because an AI wrote it: it may choose the words and the order, and add nothing.
pub(crate) async fn propose(
    server: &Server,
    person: &Person,
    listing: &ListingId,
    document: ResumeDocument,
) -> Result<TailoredResume> {
    let own = read_draft(server, person).await?;
    if own.document.work.is_empty() && own.document.education.is_empty() {
        return Err(no_resume().into());
    }
    let document = clean_document(&document);
    refuse_too_long(&document)?;
    let problems = check_tailored(&own.document, &document);
    if !problems.is_empty() {
        let words = "This version says things that your resume does not.";
        let extra = Extra {
            problems,
            ..Extra::default()
        };
        return Err(ApiError::new(422, "not_in_resume", words).with(extra).into());
    }
    // Drawn now, so that a character no template can print is refused while its author can still change it.
    draw(server, person, document.clone(), own.look).await?;
    let (title, company) = job_of(server, person, listing).await?.unzip();
    let content = Content::new(own.document, document);
    // Their whole resume is in it. Should they have deleted that by now, it does not come back with this.
    let mut tx = server.db.begin().await?;
    hold_person(&mut tx, person.id).await?;
    let still_there: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM resume_drafts WHERE person_id = $1)
           OR EXISTS (SELECT 1 FROM profiles WHERE person_id = $1 AND resume_version_id IS NOT NULL)",
    )
    .bind(person.id)
    .fetch_one(&mut tx)
    .await?;
    if !still_there {
        return Err(no_resume().into());
    }
    let row: Option<Row> = sqlx::query_as(concat!(
        "INSERT INTO tailored_resumes AS kept (person_id, listing_id, job_title, company, state, content, look)
         SELECT $1, $2, $3, $4, 'proposed', $5, $6
         WHERE (SELECT count(*) FROM tailored_resumes WHERE person_id = $1 AND listing_id <> $2) < $7
         ON CONFLICT (person_id, listing_id) DO UPDATE SET
           job_title = excluded.job_title, company = excluded.company, content = excluded.content, look = excluded.look,
           created_at = now()
         WHERE kept.state = 'proposed'
         RETURNING ",
        columns!()
    ))
    .bind(person.id)
    .bind(listing.as_str())
    .bind(title)
    .bind(company)
    .bind(content.seal(server, person))
    .bind(Json(own.look))
    .bind(MOST)
    .fetch_optional(&mut tx)
    .await?;
    tx.commit().await?;
    if let Some(row) = row {
        return Ok(row.with(content));
    }
    let approved = tailored_state_for(server, person, listing).await? == Some(TailoredState::Approved);
    Err(if approved {
        let words = "You approved a resume for this job already. Delete that one first to make another.";
        ApiError::new(409, "already_approved", words)
    } else {
        let words = format!("You have {MOST} resumes for single jobs. Delete some that you no longer need.");
        ApiError::new(409, "too_many_resumes", words)
    }
    .into())
}

fn no_resume() -> ApiError {
    let words = "There is no resume to start from yet. Add yours first.";
    ApiError::new(409, "no_resume", words)
}

/// The person's own word: they may change anything, and what they approve is kept as the file that will be sent.
pub(crate) async fn approve_tailored(
    server: &Server,
    person: &Person,
    listing: &ListingId,
    document: ResumeDocument,
) -> Result<TailoredResume> {
    let row = find(server, person, listing).await?;
    let document = clean_document(&document);
    let pdf = pdf_to_send(server, person, &document, row.look.0).await?;
    let content = Content::new(Content::open(server, person, &row.content)?.base, document);
    let row: Option<Row> = sqlx::query_as(concat!(
        "UPDATE tailored_resumes SET state = 'approved', content = $3, pdf = $4
         WHERE person_id = $1 AND listing_id = $2 RETURNING ",
        columns!()
    ))
    .bind(person.id)
    .bind(listing.as_str())
    .bind(content.seal(server, person))
    .bind(server.settings.secret.seal(Purpose::TailoredPdf, person.id, pdf))
    .fetch_optional(&server.db)
    .await?;
    Ok(row.ok_or_else(not_there)?.with(content))
}

pub(crate) async fn delete_tailored(server: &Server, person: &Person, listing: &ListingId) -> Result<()> {
    sqlx::query("DELETE FROM tailored_resumes WHERE person_id = $1 AND listing_id = $2")
        .bind(person.id)
        .bind(listing.as_str())
        .execute(&server.db)
        .await?;
    Ok(())
}

/// Once approved, the very file that will be sent.
pub(crate) async fn render_tailored(server: &Server, person: &Person, listing: &ListingId) -> Result<Vec<u8>> {
    if let Some(approved) = approved_resume_for(server, person, listing).await? {
        return Ok(approved.bytes);
    }
    let row = find(server, person, listing).await?;
    let document = Content::open(server, person, &row.content)?.document;
    Ok(pdf(draw(server, person, document, row.look.0).await?).await)
}

/// The version as an SVG for each page, for a preview that needs no reader of PDFs in the browser.
pub async fn tailored_pictures(server: &Server, person: &Person, listing: &ListingId) -> Result<Vec<String>> {
    let row = find(server, person, listing).await?;
    let document = Content::open(server, person, &row.content)?.document;
    Ok(pictures(draw(server, person, document, row.look.0).await?).await)
}

/// The resume the person approved for this job, to send instead of their usual one.
pub async fn approved_resume_for(server: &Server, person: &Person, listing: &ListingId) -> Result<Option<File>> {
    let row: Option<(Vec<u8>, Vec<u8>)> = sqlx::query_as(
        "SELECT content, pdf FROM tailored_resumes WHERE person_id = $1 AND listing_id = $2 AND state = 'approved'",
    )
    .bind(person.id)
    .bind(listing.as_str())
    .fetch_optional(&server.db)
    .await?;
    let Some((content, pdf)) = row else { return Ok(None) };
    let document = Content::open(server, person, &content)?.document;
    Ok(Some(File {
        bytes: server.settings.secret.open(Purpose::TailoredPdf, person.id, &pdf)?,
        file_name: file_name_for(&document),
    }))
}

/// Whether there is a resume made for this job, and whether the person approved it.
pub async fn tailored_state_for(
    server: &Server,
    person: &Person,
    listing: &ListingId,
) -> Result<Option<TailoredState>> {
    let state: Option<Named<TailoredState>> =
        sqlx::query_scalar("SELECT state FROM tailored_resumes WHERE person_id = $1 AND listing_id = $2")
            .bind(person.id)
            .bind(listing.as_str())
            .fetch_optional(&server.db)
            .await?;
    Ok(state.map(|state| state.0))
}

async fn find(server: &Server, person: &Person, listing: &ListingId) -> Result<Row> {
    let row: Option<Row> = sqlx::query_as(concat!(
        "SELECT ",
        columns!(),
        " FROM tailored_resumes WHERE person_id = $1 AND listing_id = $2"
    ))
    .bind(person.id)
    .bind(listing.as_str())
    .fetch_optional(&server.db)
    .await?;
    Ok(row.ok_or_else(not_there)?)
}

pub fn not_there() -> ApiError {
    ApiError::new(
        404,
        "tailored_resume_not_found",
        "There is no resume made for this job.",
    )
}

/// Its title and company, only for the list the person sees: a version is kept without them when the service does not
/// say.
async fn job_of(server: &Server, person: &Person, listing: &ListingId) -> Result<Option<(String, String)>> {
    match job_now(server, person.id, listing).await {
        Ok(job) => Ok(Some((clean_line(&job.title), clean_line(&job.company_name)))),
        Err(Error::Service(error)) if matches!(error.status(), Some(404 | 410)) => {
            Err(ApiError::new(404, "job_not_found", "This job is not open any more.").into())
        }
        Err(Error::Service(_) | Error::Refused(_)) => Ok(None),
        Err(error) => Err(error),
    }
}
