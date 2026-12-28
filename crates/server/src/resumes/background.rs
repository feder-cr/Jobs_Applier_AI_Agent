//! The work and education in an uploaded PDF. Many companies' forms have fields of their own for them, and read nothing
//! out of the file. What our reader makes of it is a guess, so it goes out only once its owner has looked at it.

use contract::{ApiError, Profile, ResumeDocument, Time};
use resume::{background_of, clean_document};
use store::hold_person;
use store::seal::Purpose;

use super::draft::{InUse, document_in_use, read_from, upload_of};
use crate::people::{Person, read_profile};
use crate::{Result, Server};

/// As they left them, or else as the PDF says. With nothing in it when it cannot be read, and None without an upload.
pub(crate) async fn read_background(server: &Server, person: &Person) -> Result<Option<ResumeDocument>> {
    match document_in_use(server, &server.db, person).await? {
        Some(InUse::Checked(document)) => return Ok(Some(document)),
        Some(InUse::Written(_)) => return Ok(None),
        None => {}
    }
    let Some(file) = upload_of(server, person).await? else {
        return Ok(None);
    };
    let read = read_from(server, person, file).await?;
    let document = read.map(|read| read.document).unwrap_or_default();
    Ok(Some(background_of(document)))
}

/// `file` says since when the PDF is there that they looked at.
pub(crate) async fn check_background(
    server: &Server,
    person: &Person,
    file: &Time,
    document: &ResumeDocument,
) -> Result<Profile> {
    let document = background_of(clean_document(document));
    let mut tx = server.db.begin().await?;
    hold_person(&mut tx, person.id).await?;
    // The time comes back from the caller in milliseconds, and Postgres keeps a thousandth of those.
    let kept = sqlx::query(
        "INSERT INTO built_resumes (person_id, sha256, document, uploaded)
         SELECT profiles.person_id, resume_versions.sha256, $2, true
         FROM profiles JOIN resume_versions ON resume_versions.id = profiles.resume_version_id
         WHERE profiles.person_id = $1 AND resume_versions.created_at < $3 + interval '2 milliseconds'
         ON CONFLICT (person_id) DO UPDATE
         SET sha256 = excluded.sha256, document = excluded.document, uploaded = true
         WHERE built_resumes.uploaded OR built_resumes.sha256 <> excluded.sha256",
    )
    .bind(person.id)
    .bind(
        server
            .settings
            .secret
            .seal_json(Purpose::BuiltResume, person.id, &document),
    )
    .bind(file.utc())
    .execute(&mut tx)
    .await?;
    if kept.rows_affected() == 0 {
        let words = "Your resume was changed in another tab or app. Open this page again.";
        return Err(ApiError::new(409, "resume_changed", words).into());
    }
    tx.commit().await?;
    read_profile(server, person).await
}
