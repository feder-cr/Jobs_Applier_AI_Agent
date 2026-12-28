//! What a resume says that jobs are compared with. It is made when a resume is put in and kept sealed beside it, so that
//! a search only has to look it up.

use std::cmp::Reverse;
use std::sync::Arc;
use std::time::Duration;

use chrono::{Datelike, Utc};
use contract::{Details, ResumeDocument, ResumeFacts, Suggestions};
use matching::facts_from;
use resume::read::{PdfText, facts_of};
use serde_json::json;
use store::later::later;
use store::limits::{Limit, wait_for};
use store::log::log_failure;
use store::seal::{OpenError, Purpose};
use store::{PersonId, Tx, hold_person};
use tokio::sync::oneshot;
use tokio::time::timeout;
use uuid::Uuid;

use super::draft::{InUse, document_in_use};
use super::reading::{Whose, pdf_resume, pdf_text};
use super::{aside, resume_version};
use crate::jobs::{country_of_code, home_country, state_code};
use crate::people::{Person, details_of_their_own, read_profile};
use crate::{Error, Result, Server};

/// How long a search waits for them, when they were never made. It can also go without.
const PATIENCE: Duration = Duration::from_millis(1500);

/// None without a resume, and when it says nothing or cannot be read right now. It is never a reason to show no jobs.
pub(crate) async fn facts_for(server: &Server, person: &Person) -> Option<ResumeFacts> {
    let (kept, details) = match kept(server, person).await {
        Ok(kept) => kept,
        Err(error) => {
            log_failure("facts_not_read", &error, json!({ "person": person.id }));
            return None;
        }
    };
    let facts = match kept {
        Kept::Facts(facts) => facts,
        Kept::NotMade { version, unread } => made_soon(server, person, version, unread).await?,
        Kept::NoResume => return None,
    };
    fitting(match details {
        Some(details) => at_home(facts, &details),
        None => facts,
    })
}

/// Where someone says that they live goes before what their resume says, which can be from before they moved.
fn at_home(facts: ResumeFacts, said: &Details) -> ResumeFacts {
    let country = said.country.as_str();
    let is_there = |place: &String| {
        let there = home_country(place, facts.country.as_deref(), Some(country));
        there.is_none_or(|there| there == country)
    };
    ResumeFacts {
        place: place_at_home(facts.place.filter(is_there), said),
        country: Some(country.to_owned()),
        ..facts
    }
}

/// As jobs have it: "Austin, TX". `of_resume` is in the country they said, and can say more than they did.
fn place_at_home(of_resume: Option<String>, said: &Details) -> Option<String> {
    let state = |name: &str| state_code(&said.country, name);
    let region = said.state.as_deref().map(|name| state(name).unwrap_or(name));
    let (town, around) = of_resume
        .as_deref()
        .map(|place| place.split_once(',').unwrap_or((place, "")))
        .unwrap_or_default();
    match (said.city.as_deref(), region) {
        (Some(city), Some(region)) => Some(format!("{city}, {region}")),
        (Some(city), None) if town.trim().to_lowercase() == city.to_lowercase() => of_resume,
        (Some(city), None) => Some(city.to_owned()),
        // "Munich" can be in "Bayern", and "Austin, TX" is not in "OH".
        (None, Some(region)) => {
            let is_elsewhere = state(around.trim())
                .zip(state(region))
                .is_some_and(|(there, here)| there != here);
            of_resume.filter(|_| !is_elsewhere).or_else(|| Some(region.to_owned()))
        }
        (None, None) => of_resume,
    }
}

enum Kept {
    NoResume,
    /// The resume is from before jobs were compared with it, or could not be read when it came. `unread` is why the facts
    /// that are there say nothing: another version of the server or another secret made them.
    NotMade {
        version: Uuid,
        unread: Option<OpenError>,
    },
    Facts(ResumeFacts),
}

/// With the details of someone who said themselves where they live.
async fn kept(server: &Server, person: &Person) -> Result<(Kept, Option<Details>)> {
    type Row = (Option<Uuid>, Option<Vec<u8>>, Option<Vec<u8>>);
    let row: Option<Row> = sqlx::query_as(
        "SELECT profiles.resume_version_id, resume_facts.content, profiles.details FROM profiles
         LEFT JOIN resume_facts USING (person_id, resume_version_id)
         WHERE profiles.person_id = $1",
    )
    .bind(person.id)
    .fetch_optional(&server.db)
    .await?;
    let Some((Some(version), facts, details)) = row else {
        return Ok((Kept::NoResume, None));
    };
    let secret = &server.settings.secret;
    let facts = match facts {
        Some(sealed) => match secret.open_json(Purpose::ResumeFacts, person.id, &sealed) {
            Ok(facts) => Kept::Facts(facts),
            Err(error) => Kept::NotMade {
                version,
                unread: Some(error),
            },
        },
        None => Kept::NotMade { version, unread: None },
    };
    Ok((facts, details_of_their_own(server, person, details)?))
}

/// Reads them from the resume again. When that takes long it goes on behind the answer, for the next search.
async fn made_soon(server: &Server, person: &Person, version: Uuid, unread: Option<OpenError>) -> Option<ResumeFacts> {
    let (tell, told) = oneshot::channel();
    let (here, person) = (server.clone(), person.clone());
    later(&*server.later, "facts_not_made", async move {
        // One that cannot be read right now is not tried again with each search.
        if wait_for(&here.db, Limit::FactsRead, person.id).await? > 0 {
            return Ok(());
        }
        if let Some(error) = unread {
            log_failure("facts_not_read", &error, json!({ "person": person.id }));
        }
        if let Some(facts) = make(&here, &person, version).await? {
            let mut tx = here.db.begin().await?;
            hold_person(&mut tx, person.id).await?;
            keep_facts(&here, &mut tx, person.id, version, &facts).await?;
            tx.commit().await?;
            // Nobody listens any more when it took too long.
            drop(tell.send(facts));
        }
        Ok::<_, Error>(())
    });
    timeout(PATIENCE, told).await.ok()?.ok()
}

async fn make(server: &Server, person: &Person, version: Uuid) -> Result<Option<ResumeFacts>> {
    let country = read_profile(server, person).await?.details.country;
    if let Some(InUse::Written(document)) = document_in_use(server, &server.db, person).await? {
        return Ok(Some(facts_of_parts(&document, Some(&country))));
    }
    let Some(pdf) = resume_version(server, person.id, version).await? else {
        return Ok(None);
    };
    let pdf = Arc::new(pdf);
    let Some(read) = pdf_text(person.id, pdf.clone()).await? else {
        // It will not read any better the next time.
        return Ok(Some(ResumeFacts::default()));
    };
    let said = aside(move || (facts_of(&read), read)).await;
    let facts = facts_in(person.id, pdf, &said.1, &said.0, Some(&country)).await?;
    Ok(Some(facts))
}

/// Only while that version is the one in use. Whoever calls this holds the person, so nothing comes back after they
/// erased it.
pub(super) async fn keep_facts(
    server: &Server,
    tx: &mut Tx,
    person: PersonId,
    version: Uuid,
    facts: &ResumeFacts,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO resume_facts (person_id, resume_version_id, content)
         SELECT person_id, resume_version_id, $3 FROM profiles WHERE person_id = $1 AND resume_version_id = $2
         ON CONFLICT (person_id) DO UPDATE
         SET resume_version_id = excluded.resume_version_id, content = excluded.content",
    )
    .bind(person)
    .bind(version)
    .bind(server.settings.secret.seal_json(Purpose::ResumeFacts, person, facts))
    .execute(tx)
    .await
    .map(drop)
}

/// From the parts of a resume. `country` is the one its owner is in, as far as anyone knows.
pub(super) fn facts_of_parts(document: &ResumeDocument, country: Option<&str>) -> ResumeFacts {
    let facts = facts_from(document, this_year());
    let home = facts.place.as_deref();
    let settled = home.and_then(|place| {
        let named = home_country(place, facts.country.as_deref(), country);
        // "Greater Minneapolis-St. Paul Area" is near their work.
        named.or_else(|| facts.country.is_none().then(|| country_of_work(document, country))?)
    });
    ResumeFacts {
        country: settled.map(str::to_owned).or(facts.country),
        ..facts
    }
}

/// Where the newest job is that says it. `around` as for [`facts_of_parts`]: who left a job in another country than that
/// has moved, and lives where the job is no more.
fn country_of_work(document: &ResumeDocument, around: Option<&str>) -> Option<&'static str> {
    let mut jobs: Vec<_> = document.work.iter().collect();
    // One without an end goes on. No year has a sign after its digits. Without any dates the first is the newest.
    jobs.sort_by_key(|job| Reverse((job.end_date.as_deref().unwrap_or("~"), job.start_date.as_deref())));
    let (job, country) = jobs
        .into_iter()
        .find_map(|job| Some((job, home_country(job.location.as_deref()?, None, around)?)))?;
    let around = around.and_then(country_of_code);
    let is_there = job.end_date.is_none() || around.is_none_or(|around| around == country);
    is_there.then_some(country)
}

/// From a PDF of which the text was read already: its parts say more, when they can be told apart.
pub(super) async fn facts_in(
    whose: impl Into<Whose>,
    pdf: Arc<Vec<u8>>,
    read: &PdfText,
    said: &Suggestions,
    country: Option<&str>,
) -> Result<ResumeFacts> {
    let parts = pdf_resume(whose, pdf).await?;
    let mut facts = parts.map_or_else(ResumeFacts::default, |parts| facts_of_parts(&parts.document, country));
    if facts.titles.is_empty() {
        facts.titles = said.titles.clone().unwrap_or_default();
    }
    // Or everything a job asks for would be missing in it.
    if facts.text.trim().is_empty() {
        facts.text = without_contacts(&read.text, said);
    }
    Ok(facts)
}

/// The lines that neither name whoever it is about nor say how to reach them.
fn without_contacts(text: &str, said: &Suggestions) -> String {
    let digits = |of: &str| of.chars().filter(char::is_ascii_digit).collect::<String>();
    let phone = said.phone.as_deref().map(digits).filter(|phone| !phone.is_empty());
    let name = [&said.first_name, &said.last_name].map(|name| name.as_deref().unwrap_or_default().to_lowercase());
    let is_contact = |line: &str| {
        let lower = line.to_lowercase();
        ["@", "://", "www.", "linkedin.com", "github.com"]
            .iter()
            .any(|sign| lower.contains(sign))
            || phone
                .as_ref()
                .is_some_and(|phone| digits(line).contains(phone.as_str()))
            || name.iter().any(|name| !name.is_empty()) && name.iter().all(|name| lower.contains(name.as_str()))
    };
    let lines: Vec<_> = text.lines().filter(|line| !is_contact(line)).collect();
    lines.join("\n")
}

fn this_year() -> i32 {
    Utc::now().year()
}

/// Within what the contract holds, whoever they come from. None when they say nothing a job can be compared with.
pub(crate) fn fitting(facts: ResumeFacts) -> Option<ResumeFacts> {
    let cut = |text: &str, most| text.trim().chars().take(most).collect::<String>();
    let each = |texts: Vec<String>, count, most| -> Vec<String> {
        let texts = texts.iter().map(|text| cut(text, most));
        texts.filter(|text| !text.is_empty()).take(count).collect()
    };
    let is_code = |code: &String| code.len() == 2 && code.bytes().all(|one| one.is_ascii_uppercase());
    let facts = ResumeFacts {
        titles: each(facts.titles, 12, 120),
        skills: each(facts.skills, 100, 80),
        text: cut(&facts.text, 20_000),
        years: facts.years.filter(|years| (0..=60).contains(years)),
        place: facts
            .place
            .map(|place| cut(&place, 120))
            .filter(|place| !place.is_empty()),
        country: facts.country.filter(is_code),
    };
    let says_nothing = facts.titles.is_empty() && facts.skills.is_empty() && facts.text.is_empty();
    (!says_nothing).then_some(facts)
}

#[cfg(test)]
mod tests {
    use contract::Work;

    use super::*;

    #[test]
    fn words_that_nobody_could_tell_apart_are_kept_without_whom_they_are_about() {
        let text = "JANE DOE\njane.doe@example.com | Austin\n(312) 555-0123\nlinkedin.com/in/jane-doe-example\n\
                    Baker\nBaked 400 loaves a day, 2019 to 2024";
        let read = PdfText {
            text: text.into(),
            links: Vec::new(),
        };
        let said = facts_of(&read);
        assert_eq!(said.first_name.as_deref(), Some("Jane"));
        assert_eq!(
            without_contacts(text, &said),
            "Baker\nBaked 400 loaves a day, 2019 to 2024"
        );
        // When nobody found a name, the words are all the same without an address.
        let words = without_contacts("Baker\nbaker@example.com", &Suggestions::default());
        assert_eq!(words, "Baker");
    }

    #[test]
    fn a_place_nobody_knows_is_in_the_country_of_the_newest_job_that_says_it() {
        let country = |place: Option<&str>, jobs: &[(&str, Option<&str>, Option<&str>)], around| {
            let work = jobs.iter().map(|(start, end, location)| Work {
                position: "Planner".into(),
                start_date: Some((*start).into()),
                end_date: end.map(Into::into),
                location: location.map(Into::into),
                ..Work::default()
            });
            let mut document = ResumeDocument {
                work: work.collect(),
                ..ResumeDocument::default()
            };
            document.basics.location.city = place.map(Into::into);
            facts_of_parts(&document, around).country
        };
        let abroad = ("2015", Some("2019"), Some("Lyon, France"));
        let now = ("2022-04", None, Some("Minneapolis, Minnesota, United States"));
        let says_nothing = ("2020", Some("2022"), None);
        let area = Some("Greater Minneapolis-St. Paul Area");
        let is = |code: &str| Some(code.to_owned());
        assert_eq!(country(area, &[abroad, says_nothing, now], None), is("US"));
        assert_eq!(country(area, &[says_nothing, abroad], None), is("FR"));
        // They moved, and have no job there yet.
        assert_eq!(country(area, &[says_nothing, abroad], Some("US")), None);
        assert_eq!(country(area, &[abroad, now], Some("DE")), is("US"));
        assert_eq!(country(area, &[says_nothing], Some("US")), None);
        // Two letters are a state, or the country they are in.
        let two_letters = [("2022", None, Some("Unterdorf, DE"))];
        assert_eq!(country(Some("Oberdorf"), &two_letters, Some("DE")), is("DE"));
        // Their own line says it, or there is none: then where they are now says more than where they worked.
        assert_eq!(country(Some("Berlin"), &[now], None), is("DE"));
        assert_eq!(country(None, &[now], Some("DE")), None);
    }

    #[test]
    fn what_a_page_sends_back_is_cut_to_what_the_contract_holds() {
        let facts = ResumeFacts {
            titles: vec!["Baker ".repeat(40); 20],
            skills: vec![" ".into(), "Bread".into()],
            text: "ß".repeat(30_000),
            years: Some(-1),
            place: Some("  ".into()),
            country: Some("de".into()),
        };
        let fits = fitting(facts).unwrap();
        assert_eq!((fits.titles.len(), fits.titles[0].len()), (12, 120));
        assert_eq!((fits.skills, fits.text.chars().count()), (vec!["Bread".into()], 20_000));
        assert_eq!((fits.years, fits.place, fits.country), (None, None, None));
        let says_nothing = ResumeFacts {
            years: Some(4),
            country: Some("DE".into()),
            ..ResumeFacts::default()
        };
        assert_eq!(fitting(says_nothing), None);
    }
}
