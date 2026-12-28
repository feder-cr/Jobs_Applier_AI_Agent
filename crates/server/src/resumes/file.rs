//! The file itself. Everything that sets it or reads it comes through here.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use contract::{
    ApiError, DetailsPatch, File, MAX_RESUME_BYTES, ProfilePatch, ResumeDocument, ResumeFacts, ResumeFile,
    ResumeUploaded, SearchPatch, Suggestions, Visitor,
};
use resume::read::{PdfText, facts_of};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use store::limits::{Limit, count_against};
use store::log::log_failure;
use store::seal::Purpose;
use store::text::clean_line;
use store::{PersonId, Tx, hold_person};
use tokio::time::timeout;
use uuid::Uuid;

use super::facts::{facts_in, facts_of_parts, fitting, keep_facts};
use super::reading::{Whose, pdf_text};
use super::{aside, erase_resumes};
use crate::counts::{Counted, note};
use crate::people::{Known, Person, fill_in_profile, patched, read_profile};
use crate::{Result, Server};

/// For what jobs are compared with. An installed terminal waits a minute for all of its answer.
const PATIENCE: Duration = Duration::from_secs(10);

pub async fn put_resume(server: &Server, person: &Person, file: File) -> Result<ResumeUploaded> {
    put(server, person, file, None).await
}

/// With what it says, when it was built here.
pub(super) async fn put(
    server: &Server,
    person: &Person,
    file: File,
    built_from: Option<&ResumeDocument>,
) -> Result<ResumeUploaded> {
    refuse_too_large(&file)?;
    count_against(&server.db, Limit::Upload, person.id).await?;
    let pdf = Arc::new(file.bytes);
    let read = readable(person.id, pdf.clone()).await?;
    // A text made for it keeps this busy for a while.
    let (suggestions, read) = aside(move || (facts_of(&read), read)).await;
    let country = read_profile(server, person).await?.details.country;
    let facts = match built_from {
        Some(document) => Some(facts_of_parts(document, Some(&country))),
        None => made_in_time(person, pdf.clone(), &read, &suggestions, &country).await,
    };

    // All in one, so that a deletion in the middle leaves nothing of it.
    let mut tx = server.db.begin().await?;
    hold_person(&mut tx, person.id).await?;
    let kept = keep(server, &mut tx, person.id, &file.file_name, &pdf).await?;
    sqlx::query(
        "INSERT INTO profiles (person_id, resume_version_id) VALUES ($1, $2)
         ON CONFLICT (person_id) DO UPDATE SET resume_version_id = excluded.resume_version_id, updated_at = now()",
    )
    .bind(person.id)
    .bind(kept.id)
    .execute(&mut tx)
    .await?;
    drop_unused(&mut tx, person.id).await?;
    if let Some(facts) = &facts {
        keep_facts(server, &mut tx, person.id, kept.id, facts).await?;
    }
    if let Some(document) = built_from {
        let secret = &server.settings.secret;
        sqlx::query(
            "INSERT INTO built_resumes (person_id, sha256, document) VALUES ($1, $2, $3)
             ON CONFLICT (person_id) DO UPDATE
             SET sha256 = excluded.sha256, document = excluded.document, uploaded = false",
        )
        .bind(person.id)
        .bind(&Sha256::digest(&*pdf)[..])
        .bind(secret.seal_json(Purpose::BuiltResume, person.id, document))
        .execute(&mut tx)
        .await?;
    }
    let country = facts.and_then(|facts| facts.country);
    fill_in_profile(server, &mut tx, person, |now| missing_of(now, &suggestions, country)).await?;
    tx.commit().await?;
    Ok(ResumeUploaded {
        resume: ResumeFile {
            file_name: kept.file_name,
            bytes: kept.bytes.into(),
            uploaded_at: kept.created_at.into(),
        },
        suggestions,
    })
}

/// The resume goes in without them as well, and then the first search reads it again.
async fn made_in_time(
    person: &Person,
    pdf: Arc<Vec<u8>>,
    read: &PdfText,
    said: &Suggestions,
    country: &str,
) -> Option<ResumeFacts> {
    let facts = facts_in(person.id, pdf, read, said, Some(country));
    match timeout(PATIENCE, facts).await.ok()? {
        Ok(facts) => Some(facts),
        Err(error) => {
            log_failure("facts_not_made", &error, json!({ "person": person.id }));
            None
        }
    }
}

/// What the resume of someone without an account says that jobs can be compared with. The file is gone with the answer:
/// nothing of it goes to the database or the log.
pub(crate) async fn read_visitors_resume(server: &Server, file: File, visitor: &Visitor) -> Result<ResumeFacts> {
    refuse_too_large(&file)?;
    for limit in [Limit::VisitorResume, Limit::VisitorResumeToday] {
        count_against(&server.db, limit, &visitor.ip).await?;
    }
    let pdf = Arc::new(file.bytes);
    let read = readable(visitor, pdf.clone()).await?;
    let (said, read) = aside(move || (facts_of(&read), read)).await;
    let facts = facts_in(visitor, pdf, &read, &said, visitor.country.as_deref()).await?;
    note(server, Counted::ResumeRead);
    Ok(fitting(facts).unwrap_or_default())
}

fn refuse_too_large(file: &File) -> Result<(), ApiError> {
    if file.bytes.len() > MAX_RESUME_BYTES {
        return Err(too_large());
    }
    Ok(())
}

/// What a file says that is good enough to send to a company, or in words why it is not.
async fn readable(whose: impl Into<Whose>, pdf: Arc<Vec<u8>>) -> Result<PdfText> {
    let read = if starts_as_pdf(&pdf) {
        pdf_text(whose, pdf).await?
    } else {
        None
    };
    let read = read.ok_or_else(|| {
        let words = "This is not a PDF that can be opened. Save your resume as a PDF without a password and try again.";
        ApiError::new(422, "resume_not_pdf", words)
    })?;
    if read.text.chars().filter(|one| !one.is_whitespace()).count() < 100 {
        let words = "This PDF is a picture, with no text a company can read. Save your resume from the program it was \
                     written in.";
        return Err(ApiError::new(422, "resume_no_text", words).into());
    }
    Ok(read)
}

pub fn too_large() -> ApiError {
    let words = "Your resume is over 4 MB. Save a smaller copy and try again.";
    ApiError::new(413, "resume_too_large", words)
}

/// A PDF may have a few bytes in front of its first line.
fn starts_as_pdf(bytes: &[u8]) -> bool {
    let start = &bytes[..bytes.len().min(1024)];
    start.windows(5).any(|part| part == b"%PDF-")
}

/// Keeps a file for an application and returns its version. The same bytes stay the same version.
pub async fn keep_resume(server: &Server, tx: &mut Tx, person: PersonId, file: &File) -> Result<Uuid> {
    Ok(keep(server, tx, person, &file.file_name, &file.bytes).await?.id)
}

#[derive(sqlx::FromRow)]
struct Kept {
    id: Uuid,
    file_name: String,
    bytes: i32,
    created_at: DateTime<Utc>,
}

async fn keep(server: &Server, tx: &mut Tx, person: PersonId, file_name: &str, pdf: &[u8]) -> Result<Kept> {
    let kept = sqlx::query_as(
        "INSERT INTO resume_versions (person_id, file_name, bytes, sha256, pdf) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (person_id, sha256) DO UPDATE SET file_name = excluded.file_name, created_at = now()
         RETURNING id, file_name, bytes, created_at",
    )
    .bind(person)
    .bind(pdf_name(file_name))
    .bind(i32::try_from(pdf.len()).expect("a resume has 4 MB at most"))
    .bind(&Sha256::digest(pdf)[..])
    .bind(server.settings.secret.seal(Purpose::Resume, person, pdf))
    .fetch_one(tx)
    .await?;
    Ok(kept)
}

/// The last part of a path, without the signs that some systems refuse in a name.
fn pdf_name(file_name: &str) -> String {
    let name = clean_line(file_name.rsplit(['/', '\\']).next().unwrap_or_default());
    let end = name.len().saturating_sub(4);
    let name = match name.get(end..) {
        Some(ending) if ending.eq_ignore_ascii_case(".pdf") => &name[..end],
        _ => &name,
    };
    let name: String = name
        .chars()
        .filter(|one| !r#""<>:|?*"#.contains(*one))
        .take(100)
        .collect();
    match name.trim() {
        "" => "resume.pdf".into(),
        name => format!("{name}.pdf"),
    }
}

/// Only what is still empty, and the country while it is a guess: what the person typed themselves is never replaced.
fn missing_of(now: &Known, suggestions: &Suggestions, country: Option<String>) -> ProfilePatch {
    let fields = |of: Value| {
        if let Value::Object(fields) = of {
            fields
        } else {
            Map::new()
        }
    };
    let known = fields(json!(now.details));
    // A first name of one person and a last name of another would be worse than none.
    let named = !(now.details.first_name.is_empty() && now.details.last_name.is_empty());
    let patch = |facts: Map<String, Value>| ProfilePatch {
        details: serde_json::from_value::<DetailsPatch>(facts.into()).ok(),
        search: None,
    };
    let mut facts = fields(json!(Suggestions {
        titles: None,
        ..suggestions.clone()
    }));
    let country = country.filter(|_| now.country_is_a_guess);
    facts.extend(country.map(|country| ("country".into(), country.into())));
    facts.retain(|field, fact| {
        let known = field != "country" && known[field].as_str().is_some_and(|known| !known.is_empty());
        let alone = Map::from_iter([(field.clone(), fact.clone())]);
        !known && !(named && field.ends_with("Name")) && patched(now.clone(), patch(alone)).is_ok()
    });
    let titles = suggestions.titles.clone().filter(|_| now.search.titles.is_empty());
    ProfilePatch {
        search: titles.map(|titles| SearchPatch {
            titles: Some(titles),
            ..SearchPatch::default()
        }),
        ..patch(facts)
    }
}

/// Refuses with 404 `no_resume` when there is none.
pub async fn get_resume(server: &Server, person: &Person) -> Result<File> {
    let row: Option<(Vec<u8>, String)> = sqlx::query_as(
        "SELECT pdf, file_name FROM resume_versions
         WHERE id = (SELECT resume_version_id FROM profiles WHERE person_id = $1) AND person_id = $1",
    )
    .bind(person.id)
    .fetch_optional(&server.db)
    .await?;
    let (pdf, file_name) =
        row.ok_or_else(|| ApiError::new(404, "no_resume", "There is no resume yet. Add yours as a PDF."))?;
    Ok(File {
        bytes: server.settings.secret.open(Purpose::Resume, person.id, &pdf)?,
        file_name,
    })
}

/// The bytes of one version, for an application that is waiting to be sent with it.
pub async fn resume_version(server: &Server, person: PersonId, version: Uuid) -> Result<Option<Vec<u8>>> {
    let pdf: Option<Vec<u8>> = sqlx::query_scalar("SELECT pdf FROM resume_versions WHERE id = $1 AND person_id = $2")
        .bind(version)
        .bind(person)
        .fetch_optional(&server.db)
        .await?;
    let open = |pdf: Vec<u8>| server.settings.secret.open(Purpose::Resume, person, &pdf);
    Ok(pdf.map(open).transpose()?)
}

/// Erases the resume and everything made from it. An application on its way keeps its copy until it is sent.
pub async fn delete_resume(server: &Server, person: &Person) -> Result<()> {
    let mut tx = server.db.begin().await?;
    hold_person(&mut tx, person.id).await?;
    sqlx::query("UPDATE profiles SET resume_version_id = NULL, updated_at = now() WHERE person_id = $1")
        .bind(person.id)
        .execute(&mut tx)
        .await?;
    erase_resumes(&mut tx, person.id).await?;
    drop_unused(&mut tx, person.id).await?;
    Ok(tx.commit().await?)
}

/// Versions that no profile and no application needs any more.
pub async fn drop_unused(tx: &mut Tx, person: PersonId) -> Result<(), sqlx::Error> {
    let unused = sqlx::query(
        "DELETE FROM resume_versions WHERE person_id = $1
           AND NOT EXISTS (SELECT 1 FROM profiles WHERE profiles.resume_version_id = resume_versions.id)
           AND NOT EXISTS (SELECT 1 FROM applications WHERE applications.resume_version_id = resume_versions.id)",
    );
    unused.bind(person).execute(tx).await.map(drop)
}
