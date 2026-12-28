//! Looking for jobs.

use crate::args;
use crate::ending::End;
use crate::screen::{Page, note, out, out_json, out_lines};
use crate::session::Session;
use crate::show;
use client::calls::{self, Call};
use contract::{JobPage, ListingId};
use serde_json::json;

pub async fn list(session: &Session, given: args::Jobs) -> Result<(), End> {
    let answer = session.ask(&search(&given)).await?;
    if given.print.json {
        let unknown = answer.json["unknownPlaces"].as_array().into_iter().flatten();
        unknown.filter_map(|place| place.as_str()).for_each(unknown_place);
        return out_json(&answer.json);
    }
    let page = answer.read()?;
    page.unknown_places.iter().for_each(|place| unknown_place(place));
    out_lines(&show::jobs(
        Page::of_stdout(),
        &page.jobs,
        &session.store.sent_before()?,
    ))?;
    if page.jobs.is_empty() {
        note("No jobs found for this.");
    } else if let Some(cursor) = page.next_cursor {
        note(&format!("More: the same command with --cursor {cursor}"));
    }
    Ok(())
}

fn unknown_place(place: &str) {
    note(&format!(
        "AIHawk does not know {place} as a place. Write it another way."
    ));
}

/// What was given, as it was given: whether a title is long enough is for the site to say.
fn search(given: &args::Jobs) -> Call<JobPage> {
    let mut search = json!({ "limit": given.part.limit });
    let several = [
        ("title", &given.titles),
        ("place", &given.places),
        ("exclude", &given.exclude),
    ];
    for (name, words) in several.into_iter().filter(|(_, words)| !words.is_empty()) {
        search[name] = json!(words);
    }
    if given.remote {
        search["remote"] = json!(true);
    }
    if let Some(days) = given.days {
        search["postedWithinDays"] = json!(days);
    }
    if let Some(cursor) = &given.part.cursor {
        search["cursor"] = json!(cursor);
    }
    calls::jobs(&serde_json::from_value(search).expect("a search has these fields, and its limits are looked at apart"))
}

pub async fn one(session: &Session, id: &str, as_json: bool) -> Result<(), End> {
    let answer = session.ask(&calls::job(&ListingId::new(id))).await?;
    if as_json {
        return out_json(&answer.json);
    }
    out(&show::job(Page::of_stdout(), &answer.read()?))
}
