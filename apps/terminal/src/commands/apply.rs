//! Applying, and how the applications stand.

use crate::args;
use crate::ending::{End, Exit};
use crate::screen::{Page, confirm, is_attended, note, out, out_json, out_lines};
use crate::session::Session;
use crate::show;
use crate::store::Wanted;
use crate::wording::{left_words, sent_word};
use client::{Refusal, calls};
use contract::{ApplicationId, ApplicationList, ListingId, WhichJob};
use rules::words::plural;
use serde_json::{Value, json};
use std::collections::HashSet;

pub async fn run(session: &mut Session, given: args::Apply) -> Result<(), End> {
    if given.no_review && !given.yes && !is_attended() {
        return Err(End::WrongUse(
            "Without review, applications are sent in your name as soon as the forms are filled in. Add --yes if that is \
             what the person wants."
                .into(),
        ));
    }
    let (asked, mut results) = look_up(session, &given.ids).await?;
    if given.no_review && !asked.is_empty() && !given.yes && !says_yes(&asked).await? {
        note("Nothing was sent.");
        return Ok(());
    }
    let requests = session.say_yes(&asked, !given.no_review)?;
    for (number, request) in requests.iter().enumerate() {
        let mut refusal = match session.finish(request).await {
            Ok(said) => {
                results.extend(said);
                continue;
            }
            Err(End::Refused(refusal)) => refusal,
            Err(end) => return Err(end),
        };
        if refusal.is_unanswered() {
            refusal.message += " Run the same command again: no job is applied to twice.";
        } else {
            // The rest would be refused for the same reason: none of them is asked later by itself.
            for request in &requests {
                session.store.end_request(request)?;
            }
        }
        if number == 0 {
            return Err(refusal.into());
        }
        // Each job given has a result, the ones that were not asked for any more too.
        let rest = requests[number..].iter().flat_map(|request| &request.jobs);
        results.extend(rest.map(|job| not_started(&job.which, &refusal.code, &refusal.message)));
        break;
    }
    if session.left.is_null()
        && let Ok(answer) = session.ask(&calls::account()).await
    {
        session.left = answer.json["applicationsLeft"].clone();
    }
    say(&results, &session.left, given.print.json)
}

async fn says_yes(jobs: &[Wanted]) -> Result<bool, End> {
    for job in jobs {
        note(&if job.title.is_empty() {
            job.name().to_owned()
        } else {
            format!("{}: {}", job.company, job.title)
        });
    }
    let how_many = plural(jobs.len() as i64, "application");
    let question = format!("Send {how_many} in your name, without reading the forms first?");
    confirm(&question, false).await
}

/// What came of a job that the API was not asked about, in the shape of what it says itself.
fn not_started(which: &WhichJob, code: &str, message: &str) -> Value {
    let (listing_id, job_url) = match which {
        WhichJob::Listing { listing_id } => (Some(listing_id), None),
        WhichJob::Address { job_url } => (None, Some(job_url)),
    };
    json!({ "listingId": listing_id, "jobUrl": job_url, "ok": false, "code": code, "message": message })
}

/// The jobs to apply to, with what they are called, and an outcome for each that cannot be: one that is gone, and one that
/// an earlier version sent, which the API does not know of. Under this link or another one, it is not sent again.
async fn look_up(session: &Session, ids: &[String]) -> Result<(Vec<Wanted>, Vec<Value>), End> {
    let sent_before = session.store.sent_before()?;
    let (mut asked, mut results) = (Vec::new(), Vec::new());
    let mut seen = HashSet::new();
    for given in ids.iter().filter(|given| seen.insert(*given)) {
        let (job, url) = if given.contains("://") {
            (Wanted::address(given), given.clone())
        } else {
            match session.read(&calls::job(&ListingId::new(given))).await {
                Ok(found) => (Wanted::from(&found), found.job.url),
                Err(Refusal {
                    status: 404,
                    code,
                    message,
                    ..
                }) => {
                    let which = WhichJob::Listing {
                        listing_id: ListingId::new(given),
                    };
                    results.push(not_started(&which, &code, &message));
                    continue;
                }
                Err(refusal) => return Err(refusal.into()),
            }
        };
        if sent_before.has(&url) {
            let words = "An earlier version of AIHawk sent this one from this computer.";
            results.push(not_started(&job.which, "already_applied", words));
        } else {
            asked.push(job);
        }
    }
    Ok((asked, results))
}

fn say(results: &[Value], left: &Value, as_json: bool) -> Result<(), End> {
    if as_json {
        out_json(&json!({ "results": results, "applicationsLeft": left }))?;
    } else {
        results.iter().try_for_each(say_one)?;
    }
    let mut started = results.iter().filter(|result| result["ok"] == true).peekable();
    if started.peek().is_none() {
        let none_left = results.iter().any(|result| result["code"] == "no_applications_left");
        return Err(End::Quietly(if none_left { Exit::NoneLeft } else { Exit::Failed }));
    }
    if started.any(|result| result["application"]["review"] == true) {
        note("When a form is filled in, read it and send it with: aihawk review APPLICATION_ID");
    }
    if let Some(left) = left["total"].as_i64().filter(|_| !as_json) {
        note(&left_words(left));
    }
    Ok(())
}

fn say_one(result: &Value) -> Result<(), End> {
    fn word<'a>(of: &'a Value, name: &str) -> &'a str {
        of[name].as_str().unwrap_or_default()
    }
    fn first<'a>(of: &'a Value, one: &str, other: &str) -> &'a str {
        Some(word(of, one))
            .filter(|word| !word.is_empty())
            .unwrap_or_else(|| word(of, other))
    }
    if result["ok"] == true {
        let item = &result["application"];
        return out(&format!(
            "{}  {}: {}  {}",
            word(item, "applicationId"),
            first(item, "company", "url"),
            word(item, "title"),
            sent_word(word(item, "status"))
        ));
    }
    let name = first(result, "listingId", "jobUrl");
    let hint = if result["code"] == "not_reviewable" {
        format!(" To send it without review: aihawk apply {name} --no-review")
    } else {
        String::new()
    };
    note(&format!("{name}: {}{hint}", word(result, "message")));
    Ok(())
}

pub async fn list(session: &Session, given: args::Applications) -> Result<(), End> {
    let as_json = given.print.json;
    if let Some(id) = given.id {
        let answer = session.ask(&calls::application(&ApplicationId::new(id))).await?;
        if as_json {
            return out_json(&answer.json);
        }
        return out(&show::application(Page::of_stdout(), &answer.read()?));
    }
    let part = ApplicationList {
        status: given.status,
        limit: Some(given.part.limit),
        cursor: given.part.cursor,
    };
    let answer = session.ask(&calls::applications(&part)).await?;
    if as_json {
        return out_json(&answer.json);
    }
    let list = answer.read()?;
    out_lines(&show::applications(Page::of_stdout(), &list))?;
    let waiting = list.counts.waiting;
    if list.applications.is_empty() {
        note("No applications yet. Run: aihawk jobs, then: aihawk apply ID");
    } else if waiting > 0 {
        let wait = if waiting == 1 { "waits" } else { "wait" };
        note(&format!(
            "{waiting} {wait} for you. Run: aihawk review ID, or for questions: aihawk answer ID"
        ));
    }
    if let Some(cursor) = list.next_cursor {
        note(&format!("More: the same command with --cursor {cursor}"));
    }
    Ok(())
}
