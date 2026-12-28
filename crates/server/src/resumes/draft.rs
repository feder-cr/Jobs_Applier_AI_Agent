//! The resume a person writes here, before it goes anywhere.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock};

use chrono::{DateTime, Utc};
use contract::{
    ApiError, Details, File, Language, Location, Paper, ResumeDocument, ResumeDraft, ResumeDraftInput, ResumeLook,
    ResumeUploaded, Template, Time, WebProfile, trimmed,
};
use regex::Regex;
use resume::{clean_document, file_name_for, refuse_too_long, texts};
use serde::{Deserialize, Serialize};
use sqlx::PgExecutor;
use sqlx::types::Json;
use store::limits::{Limit, count_against};
use store::seal::Purpose;

use super::drawing::{draw, pdf, pdf_to_send, pictures};
use super::file::{get_resume, put};
use super::reading::pdf_resume;
use crate::people::{Person, read_profile};
use crate::{Error, Result, Server};

/// What is sealed of a draft.
#[derive(Serialize, Deserialize)]
pub(super) struct Content {
    pub document: ResumeDocument,
    unsure: Vec<String>,
}

impl Content {
    fn with(self, look: ResumeLook, updated_at: Option<DateTime<Utc>>) -> ResumeDraft {
        ResumeDraft {
            document: self.document,
            look,
            unsure: self.unsure,
            updated_at: updated_at.map(Into::into),
        }
    }
}

/// The saved one, or one read from their PDF, or an empty one with their name and address.
pub(crate) async fn read_draft(server: &Server, person: &Person) -> Result<ResumeDraft> {
    if let Some(saved) = saved_draft(server, person).await? {
        return Ok(saved);
    }
    let read = match upload_of(server, person).await? {
        Some(file) => read_from(server, person, file).await?,
        None => None,
    };
    let nothing = Content {
        document: ResumeDocument::default(),
        unsure: Vec::new(),
    };
    begun(server, person, read.unwrap_or(nothing)).await
}

pub(crate) async fn read_upload(server: &Server, person: &Person) -> Result<ResumeDraft> {
    let file = get_resume(server, person).await?;
    let Some(read) = read_from(server, person, file).await? else {
        let words = "We cannot tell the parts of this PDF apart. It still goes with your applications as it is. To \
                     edit it here, type it in.";
        return Err(ApiError::new(422, "resume_not_read", words).into());
    };
    begun(server, person, read).await
}

pub(crate) async fn save_draft(server: &Server, person: &Person, input: ResumeDraftInput) -> Result<ResumeDraft> {
    let document = clean_document(&input.document);
    refuse_too_long(&document)?;
    let mut unsure = input.unsure.unwrap_or_default();
    let said: HashSet<_> = texts(&document).into_iter().map(|(path, _)| path).collect();
    unsure.retain(|path| said.contains(path));
    let content = Content { document, unsure };
    let whatever_is_there = input.replaces.is_none();
    let replaces = input.replaces.flatten();
    // The time comes back from the caller in milliseconds, and Postgres keeps a thousandth of those.
    let saved: Option<DateTime<Utc>> = sqlx::query_scalar(
        "INSERT INTO resume_drafts (person_id, document, look)
         SELECT $1, $2, $3
         WHERE $4 OR $5::timestamptz IS NULL OR EXISTS (SELECT 1 FROM resume_drafts WHERE person_id = $1)
         ON CONFLICT (person_id) DO UPDATE SET document = excluded.document, look = excluded.look, updated_at = now()
         WHERE $4 OR resume_drafts.updated_at < $5::timestamptz + interval '2 milliseconds'
         RETURNING updated_at",
    )
    .bind(person.id)
    .bind(
        server
            .settings
            .secret
            .seal_json(Purpose::ResumeDraft, person.id, &content),
    )
    .bind(Json(input.look))
    .bind(whatever_is_there)
    .bind(replaces.as_ref().map(Time::as_str))
    .fetch_optional(&server.db)
    .await?;
    if saved.is_none() {
        // Two tabs, or a tab and another app: the older text must not take the place of the newer one unseen.
        let words = "Your resume was changed in another tab or app since you opened it here.";
        return Err(ApiError::new(409, "draft_changed", words).into());
    }
    Ok(content.with(input.look, saved))
}

/// The PDF of what is being written.
pub(crate) async fn render(server: &Server, person: &Person, input: ResumeDraftInput) -> Result<Vec<u8>> {
    Ok(pdf(draw(server, person, input.document, input.look).await?).await)
}

/// The same as an SVG for each page, for a preview that needs no reader of PDFs in the browser. Asking for both draws
/// it once.
pub async fn draft_pictures(server: &Server, person: &Person, input: ResumeDraftInput) -> Result<Vec<String>> {
    Ok(pictures(draw(server, person, input.document, input.look).await?).await)
}

/// The saved draft becomes the PDF that goes with applications, as if they had uploaded it.
pub(crate) async fn use_draft(server: &Server, person: &Person) -> Result<ResumeUploaded> {
    let Some(ResumeDraft { document, look, .. }) = saved_draft(server, person).await? else {
        return Err(ApiError::new(409, "no_draft", "There is no resume to use yet. Save it first.").into());
    };
    let bytes = pdf_to_send(server, person, &document, look).await?;
    let file_name = file_name_for(&document);
    put(server, person, File { bytes, file_name }, Some(&document)).await
}

/// What the resume in use says in fields.
pub(super) enum InUse {
    /// All of it, because it was written here.
    Written(ResumeDocument),
    /// The work, education and skills of an upload, which its owner has checked.
    Checked(ResumeDocument),
}

/// None for an upload that nobody has checked.
pub(super) async fn document_in_use(
    server: &Server,
    on: impl PgExecutor<'_>,
    person: &Person,
) -> Result<Option<InUse>> {
    let row: Option<(Vec<u8>, bool)> = sqlx::query_as(
        "SELECT document, uploaded FROM built_resumes
         JOIN profiles USING (person_id)
         JOIN resume_versions ON resume_versions.id = profiles.resume_version_id
           AND resume_versions.sha256 = built_resumes.sha256
         WHERE built_resumes.person_id = $1",
    )
    .bind(person.id)
    .fetch_optional(on)
    .await?;
    let Some((sealed, uploaded)) = row else {
        return Ok(None);
    };
    let secret = &server.settings.secret;
    let document = secret.open_json(Purpose::BuiltResume, person.id, &sealed)?;
    Ok(Some(if uploaded { InUse::Checked } else { InUse::Written }(document)))
}

pub(super) async fn upload_of(server: &Server, person: &Person) -> Result<Option<File>> {
    match get_resume(server, person).await {
        Ok(file) => Ok(Some(file)),
        Err(Error::Refused(refusal)) if refusal.code == "no_resume" => Ok(None),
        Err(error) => Err(error),
    }
}

async fn saved_draft(server: &Server, person: &Person) -> Result<Option<ResumeDraft>> {
    let row: Option<(Vec<u8>, Json<ResumeLook>, DateTime<Utc>)> =
        sqlx::query_as("SELECT document, look, updated_at FROM resume_drafts WHERE person_id = $1")
            .bind(person.id)
            .fetch_optional(&server.db)
            .await?;
    let Some((sealed, Json(look), updated_at)) = row else {
        return Ok(None);
    };
    let secret = &server.settings.secret;
    let content: Content = secret.open_json(Purpose::ResumeDraft, person.id, &sealed)?;
    Ok(Some(content.with(look, Some(updated_at))))
}

pub(super) async fn read_from(server: &Server, person: &Person, file: File) -> Result<Option<Content>> {
    count_against(&server.db, Limit::Resume, person.id).await?;
    let read = pdf_resume(person.id, Arc::new(file.bytes)).await?;
    Ok(read.map(|read| Content {
        document: read.document,
        unsure: read.unsure,
    }))
}

/// A draft nobody has saved: what is missing at its top is taken from what they told us about themselves.
async fn begun(server: &Server, person: &Person, mut content: Content) -> Result<ResumeDraft> {
    let details = read_profile(server, person).await?.details;
    let basics = &mut content.document.basics;
    if basics.name.is_empty() {
        let name = format!("{} {}", details.first_name, details.last_name);
        basics.name = trimmed(&name).into();
    }
    let empty = |field: &Option<String>| field.as_ref().is_none_or(String::is_empty);
    for (field, told) in [
        (&mut basics.email, Some(&details.email)),
        (&mut basics.phone, Some(&details.phone)),
        (&mut basics.url, details.website.as_ref()),
    ] {
        if empty(field) {
            *field = told.filter(|told| !told.is_empty()).cloned();
        }
    }
    if empty(&basics.location.city) && empty(&basics.location.country_code) && !empty(&details.city) {
        basics.location = Location {
            city: details.city.clone(),
            region: details.state.clone(),
            country_code: Some(details.country.clone()),
        };
    }
    if basics.profiles.is_empty() {
        let told = [("LinkedIn", &details.linkedin), ("GitHub", &details.github)];
        let profile = |(network, url): (&str, &Option<String>)| {
            Some(WebProfile {
                network: network.into(),
                url: url.clone()?,
            })
        };
        basics.profiles = told.into_iter().filter_map(profile).collect();
    }
    let look = look_for(&content.document, &details);
    Ok(content.with(look, None))
}

/// The template that fits anyone, on the paper of their country and in the language they wrote in.
fn look_for(document: &ResumeDocument, details: &Details) -> ResumeLook {
    let country = document
        .basics
        .location
        .country_code
        .as_ref()
        .unwrap_or(&details.country);
    let words: Vec<_> = texts(document).into_iter().map(|(_, text)| text).collect();
    ResumeLook {
        template: Template::Classic,
        paper: match country.as_str() {
            "US" | "CA" | "MX" | "PH" | "CO" | "CL" => Paper::Letter,
            _ => Paper::A4,
        },
        language: if is_german(&words.join(" ")) {
            Language::De
        } else {
            Language::En
        },
    }
}

fn is_german(text: &str) -> bool {
    static WORDS: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [
            "und|der|die|das|mit|für|von|bei|im|zur|zum|des",
            "and|the|with|for|of|to|at|by",
        ]
        .map(|words| Regex::new(&format!(r"(?i)\b(?:{words})\b")).expect("the pattern is a constant"))
    });
    let [german, english] = WORDS.each_ref().map(|words| words.find_iter(text).count());
    german > english
}
