//! What the server knows about someone: their details, sealed, and the search they saved.

use chrono::{DateTime, Utc};
use contract::{ApiError, Details, Mail, MissingPart, Profile, ProfilePatch, Ready, ResumeFile};
use rules::details::{empty_details, is_complete};
use rules::search::empty_search;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use store::Tx;
use store::seal::Purpose;

use super::details::{Known, patched};
use super::keys::Person;
use crate::{Result, Server};

/// Beside the details, where only the server sees it.
const COUNTRY_IS_A_GUESS: &str = "countryIsAGuess";

#[derive(sqlx::FromRow)]
struct Row {
    details: Option<Vec<u8>>,
    search: Option<Value>,
    inbox_address: Option<String>,
    file_name: Option<String>,
    bytes: Option<i32>,
    created_at: Option<DateTime<Utc>>,
    to_check: bool,
}

/// Everything the server knows about someone. Nothing is missing from it: what they have not said yet is empty.
pub async fn read_profile(server: &Server, person: &Person) -> Result<Profile> {
    let row: Option<Row> = sqlx::query_as(
        "SELECT details, search, inbox_address, file_name, bytes, created_at,
           resume_versions.id IS NOT NULL AND NOT EXISTS (
             SELECT 1 FROM built_resumes
             WHERE built_resumes.person_id = profiles.person_id AND built_resumes.sha256 = resume_versions.sha256
           ) AS to_check
         FROM profiles LEFT JOIN resume_versions ON resume_versions.id = resume_version_id
         WHERE profiles.person_id = $1",
    )
    .bind(person.id)
    .fetch_optional(&server.db)
    .await?;
    let Some(row) = row else {
        return Ok(shown(known(server, person, None, None)?, None, None, false));
    };
    let resume = match (row.file_name, row.bytes, row.created_at) {
        (Some(file_name), Some(bytes), Some(uploaded_at)) => Some(ResumeFile {
            file_name,
            bytes: bytes.into(),
            uploaded_at: uploaded_at.into(),
        }),
        _ => None,
    };
    let known = known(server, person, row.details, row.search)?;
    Ok(shown(known, resume, row.inbox_address, row.to_check))
}

/// The details of someone who said themselves in which country they live. `sealed` is how `profiles` keeps them.
pub fn details_of_their_own(server: &Server, person: &Person, sealed: Option<Vec<u8>>) -> Result<Option<Details>> {
    let known = known(server, person, sealed, None)?;
    let is_said = !known.country_is_a_guess && !known.details.country.is_empty();
    Ok(is_said.then_some(known.details))
}

fn shown(
    Known { details, search, .. }: Known,
    resume: Option<ResumeFile>,
    address: Option<String>,
    to_check: bool,
) -> Profile {
    let (has_resume, has_details) = (resume.is_some(), is_complete(&details));
    let missing = [(MissingPart::Resume, has_resume), (MissingPart::Details, has_details)];
    Profile {
        details,
        resume,
        search,
        mail: Mail { address },
        ready: Ready {
            resume: has_resume,
            details: has_details,
            missing: missing
                .into_iter()
                .filter_map(|(part, there)| (!there).then_some(part))
                .collect(),
            to_check,
        },
    }
}

fn known(server: &Server, person: &Person, details: Option<Vec<u8>>, search: Option<Value>) -> Result<Known> {
    let details = details.map(|sealed| {
        let secret = &server.settings.secret;
        secret.open_json::<Value>(Purpose::Details, person.id, &sealed)
    });
    let details = details.transpose()?;
    let guessed = details.as_ref().map(|said| said[COUNTRY_IS_A_GUESS].as_bool());
    let details: Details = over(empty_details(person.email.as_str()), details)?;
    let mut known = Known {
        // Details from before this was noted have the country of the network in them, until someone said it all.
        country_is_a_guess: guessed.is_none_or(|noted| noted.unwrap_or(!is_complete(&details))),
        details,
        search: over(empty_search(), search)?,
    };
    if known.details.email.is_empty() {
        known.details.email.clone_from(&person.email);
    }
    Ok(known)
}

/// What was saved, and what a newer version of the site knows besides, as if it had been left empty.
fn over<T: Serialize + DeserializeOwned>(empty: T, saved: Option<Value>) -> Result<T> {
    let Some(Value::Object(saved)) = saved else {
        return Ok(empty);
    };
    let mut all = serde_json::to_value(empty)?;
    if let Value::Object(all) = &mut all {
        all.extend(saved);
    }
    Ok(serde_json::from_value(all)?)
}

pub async fn update_profile(server: &Server, person: &Person, patch: ProfilePatch) -> Result<Profile> {
    let mut tx = server.db.begin().await?;
    change(server, &mut tx, person, |now| patched(now, patch)).await?;
    tx.commit().await?;
    read_profile(server, person).await
}

/// What they did not say themselves. A country that was a guess stays one.
pub async fn fill_in_profile(
    server: &Server,
    tx: &mut Tx,
    person: &Person,
    guess: impl FnOnce(&Known) -> ProfilePatch,
) -> Result<()> {
    let filled_in = |now: Known| {
        let country_is_a_guess = now.country_is_a_guess;
        let patch = guess(&now);
        Ok(Known {
            country_is_a_guess,
            ..patched(now, patch)?
        })
    };
    change(server, tx, person, filled_in).await
}

/// Changes details and wishes, one change after the other, so that two devices do not undo each other.
async fn change(
    server: &Server,
    tx: &mut Tx,
    person: &Person,
    next: impl FnOnce(Known) -> Result<Known, ApiError>,
) -> Result<()> {
    sqlx::query("INSERT INTO profiles (person_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(person.id)
        .execute(&mut *tx)
        .await?;
    let (details, search) = sqlx::query_as("SELECT details, search FROM profiles WHERE person_id = $1 FOR UPDATE")
        .bind(person.id)
        .fetch_one(&mut *tx)
        .await?;
    let next = next(known(server, person, details, search)?)?;
    let mut details = serde_json::to_value(&next.details)?;
    details[COUNTRY_IS_A_GUESS] = next.country_is_a_guess.into();
    let secret = &server.settings.secret;
    let sealed = secret.seal_json(Purpose::Details, person.id, &details);
    sqlx::query("UPDATE profiles SET details = $2, search = $3, updated_at = now() WHERE person_id = $1")
        .bind(person.id)
        .bind(sealed)
        .bind(sqlx::types::Json(next.search))
        .execute(tx)
        .await?;
    Ok(())
}
