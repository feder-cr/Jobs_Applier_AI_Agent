//! Signing in and out, the account, the resume and the profile.

use super::{has_to_be_told, pairs, refuse_the_key_of_the_environment};
use crate::ending::{End, Failure};
use crate::screen::{Page, is_attended, note, out, out_json, prompt};
use crate::session::Session;
use crate::{profile, resume, show, wording};
use client::calls;
use contract::SignInId;
use rules::words::number;
use serde_json::{Map, Value};

/// Where the id of a sign-in waits for its code.
const SIGN_IN: &str = "sign_in";

pub async fn login(session: &mut Session, email: Option<String>, code: Option<String>) -> Result<(), End> {
    refuse_the_key_of_the_environment(
        "AIHAWK_KEY is set, and it is used before any sign-in made here. Unset it first.",
    )?;
    let code = code.filter(|code| !code.is_empty());
    if code.is_none() {
        ask_for_a_code(session, email.filter(|email| !email.is_empty())).await?;
        if !is_attended() {
            note("Now run: aihawk login --code CODE");
            return Ok(());
        }
    }
    let Some(id) = session.store.state(SIGN_IN)?.map(SignInId::new) else {
        let words = "Start with --email: a code is for the sign-in it was sent for.";
        return Err(End::WrongUse(words.into()));
    };
    loop {
        let typed = match &code {
            Some(code) => code.clone(),
            None => prompt("The code").await?,
        };
        match session.sign_in(&id, &typed).await {
            Err(End::Refused(refusal)) if code.is_none() && refusal.code == "wrong_code" => {
                note(&wording::with_tries(&refusal));
            }
            Err(End::Refused(refusal)) => {
                let failure = Failure::new(wording::with_tries(&refusal)).named(&refusal.code);
                return Err(failure.with_all_of(*refusal.extra).into());
            }
            done => break done?,
        }
    }
    session.store.forget_state(SIGN_IN)?;
    session.store.set_state(wording::TOLD, "yes")?;
    note(&format!(
        "Signed in as {}.",
        session.read(&calls::account()).await?.email
    ));
    Ok(())
}

async fn ask_for_a_code(session: &Session, email: Option<String>) -> Result<(), End> {
    let offer = session.read(&calls::offer()).await?;
    note(if has_to_be_told(session)? {
        wording::CHANGED
    } else {
        wording::KEPT
    });
    note(&format!(
        "{}\nBy signing in you accept the terms: {}\nPrivacy: {}",
        wording::price_words(&offer),
        offer.terms_url,
        offer.privacy_url
    ));
    let email = match email {
        Some(email) => email,
        None if is_attended() => prompt("Your email").await?,
        None => {
            let words = "Give --email; then run it again with --code and the code that came.";
            return Err(End::WrongUse(words.into()));
        }
    };
    let started = session.read(&calls::start_sign_in(&email)).await?;
    // Kept, so that the code can be given to another run of the command: a coding agent has no prompt to type it in.
    session.store.set_state(SIGN_IN, started.sign_in_id.as_str())?;
    note(&format!("A code was sent to {}.", started.sent_to));
    Ok(())
}

pub async fn logout(session: &Session) -> Result<(), End> {
    refuse_the_key_of_the_environment("The key comes from the AIHAWK_KEY variable: remove it there to sign out.")?;
    note(if session.sign_out().await? {
        "Signed out."
    } else {
        "Signed out here. AIHawk could not be reached, so also remove this computer on the website, under your account."
    });
    Ok(())
}

pub async fn show(session: &Session, as_json: bool) -> Result<(), End> {
    let answer = session.ask(&calls::account()).await?;
    if as_json {
        return out_json(&answer.json);
    }
    out(&show::account(Page::of_stdout(), &answer.read()?))
}

pub async fn resume(session: &Session, file: Option<&str>, as_json: bool) -> Result<(), End> {
    if let Some(file) = file {
        let bad = |error: resume::BadResume| Failure::new(error.to_string());
        let path = resume::find(file).map_err(bad)?;
        let answer = session
            .ask(&calls::put_resume(resume::read(&path).map_err(bad)?))
            .await?;
        if as_json {
            return out_json(&answer.json);
        }
        let name = answer.read()?.resume.file_name;
        note(&format!("Your resume is in your account: {name}."));
        return Ok(());
    }
    let answer = session.ask(&calls::profile()).await?;
    if as_json {
        return out_json(&answer.json["resume"]);
    }
    match answer.read()?.resume {
        Some(kept) => out(&format!("{}  {} KB", kept.file_name, number(kept.bytes / 1024 + 1))),
        None => {
            note("No resume yet. Run: aihawk resume FILE");
            Ok(())
        }
    }
}

pub async fn profile(session: &Session, set: &[String], as_json: bool) -> Result<(), End> {
    let mut answer = session.ask(&calls::profile()).await?;
    if !set.is_empty() {
        let now = answer.read()?;
        let lines = profile::lines(&now);
        let mut given = Vec::new();
        for (name, value) in pairs(set)? {
            let Some((name, _)) = lines.iter().find(|(known, _)| *known == name) else {
                let known: Vec<&str> = lines.iter().map(|(name, _)| *name).collect();
                let words = format!("There is no line called {name}. They are: {}.", known.join(", "));
                return Err(End::WrongUse(words));
            };
            given.push((*name, value.to_owned()));
        }
        let patch = profile::read(&given, &now.details).map_err(wrong_lines)?;
        answer = session
            .ask(&calls::update_profile(&patch))
            .await
            .inspect_err(|refusal| {
                let fields = refusal.extra.get("fields").and_then(Value::as_object);
                if let Some(fields) = fields.filter(|_| !as_json) {
                    for (name, words) in profile::by_line(fields, &lines) {
                        note(&format!("{name}: {words}"));
                    }
                }
            })?;
    }
    if as_json {
        return out_json(&answer.json);
    }
    out(&show::profile(Page::of_stdout(), &answer.read()?))
}

fn wrong_lines(problems: Vec<profile::Line>) -> End {
    let words: Vec<String> = problems
        .iter()
        .map(|(name, words)| format!("{name}: {words}"))
        .collect();
    let fields: Map<String, Value> = problems
        .into_iter()
        .map(|(name, words)| (name.into(), words.into()))
        .collect();
    Failure::new(words.join("\n"))
        .named("invalid_details")
        .with("fields", fields.into())
        .into()
}
