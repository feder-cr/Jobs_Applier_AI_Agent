//! Reading a company's form, changing it, and the yes or the no to it. And the questions of a form that is not read first.

use super::pairs;
use crate::args;
use crate::ending::{End, Failure};
use crate::forms::{NotAnAnswer, Reviewed, Sheet, bare, options, parse};
use crate::screen::{Page, confirm, is_attended, note, out, out_json, prompt};
use crate::session::Session;
use crate::show;
use client::{Refusal, calls};
use contract::{ApplicationId, ApplicationStatus, ReviewField};
use serde_json::{Value, json};

pub async fn run(session: &mut Session, given: args::Review) -> Result<(), End> {
    let as_json = given.print.json;
    let decides = given.send || given.reject;
    if given.send && given.reject {
        return Err(End::WrongUse("Give --send or --reject, not both.".into()));
    }
    let form_id = given.form.filter(|form| !form.is_empty());
    if decides && form_id.is_none() && (as_json || !is_attended()) {
        return Err(End::WrongUse(
            "Add --form REVIEW_ID, the id printed with the form: only the form that was read is sent.".into(),
        ));
    }
    let id = ApplicationId::new(given.id);
    let read = session.ask(&calls::review(&id)).await?;
    let mut form = Reviewed::from(read.read()?);
    if form_id.as_deref().is_some_and(|read| read != form.review_id.as_str()) {
        return Err(
            Failure::new("The company's form is another one now. Read it again: nothing was sent.")
                .named("form_changed")
                .with("reviewId", json!(form.review_id))
                .into(),
        );
    }
    if !given.set.is_empty() {
        change(&mut form.sheet, &given.set)?;
        session.ask(&calls::save_review_draft(&id, &form.as_draft())).await?;
    }
    if !decides && as_json {
        let mut now = read.json;
        now["edits"] = json!(form.sheet.edits);
        return out_json(&now);
    }
    if !decides || form_id.is_none() {
        out(&show::form(Page::of_stdout(), &form))?;
    }
    if !decides {
        return Ok(());
    }
    if form_id.is_none() && !says_yes(&form.sheet, given.send).await? {
        note("Nothing was sent.");
        return Ok(());
    }
    if given.reject {
        let dropped = session.reject(&id, &form.review_id).await?;
        return said(as_json, &dropped, "Dropped. Nothing was sent.");
    }
    if form.sheet.open_fields().next().is_some() {
        return Err(unanswered(&form.sheet).into());
    }
    let sent = session.approve(&id, &form.as_draft()).await.inspect_err(|end| {
        if let End::Refused(refusal) = end
            && !as_json
        {
            say_problems(refusal, &form.sheet);
        }
    })?;
    said(as_json, &sent, &format!("On its way to {}.", form.sheet.company))
}

async fn says_yes(sheet: &Sheet, send: bool) -> Result<bool, End> {
    let company = &sheet.company;
    let question = if send {
        format!("Send this application to {company}?")
    } else {
        format!("Not apply to {company}?")
    };
    confirm(&question, false).await
}

fn said(as_json: bool, item: &Value, words: &str) -> Result<(), End> {
    if as_json {
        return out_json(item);
    }
    note(words);
    Ok(())
}

fn unanswered(sheet: &Sheet) -> Failure {
    let labels: Vec<&str> = sheet.open_fields().map(|field| bare(&field.label)).collect();
    let problems = sheet
        .open_fields()
        .map(|field| json!({ "fieldId": field.field_id, "message": "This one needs an answer." }));
    Failure::new(format!("Nothing was sent. These need an answer: {}", labels.join(", ")))
        .named("fix_answers")
        .with("problems", problems.collect())
}

/// What the site found wrong with the answers, each by the label of its field.
fn say_problems(refusal: &Refusal, sheet: &Sheet) {
    for problem in refusal
        .extra
        .get("problems")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let word = |name: &str| problem[name].as_str().unwrap_or_default();
        let id = word("fieldId");
        let field = sheet.fields.iter().find(|field| field.field_id.as_str() == id);
        let label = field.map_or(id, |field| &field.label);
        note(&format!("{label}: {}", word("message")));
    }
}

/// The fields named by --set, changed in the form.
fn change(sheet: &mut Sheet, given: &[String]) -> Result<(), End> {
    let mut answers: Vec<(usize, Vec<&str>)> = Vec::new();
    for (name, value) in pairs(given)? {
        let at = sheet.find(name).map_err(not_an_answer)?;
        match answers.iter_mut().find(|(field, _)| *field == at) {
            Some((_, values)) => values.push(value),
            None => answers.push((at, vec![value])),
        }
    }
    for (at, values) in answers {
        let field = &sheet.fields[at];
        if field.file_name.is_some() && field.removable && values.iter().all(|value| value.is_empty()) {
            sheet.leave_out(at);
        } else if !field.editable {
            return Err(Failure::new(format!("{} cannot be changed here.", field.label)).into());
        } else {
            let value = parse(field, &values).map_err(not_an_answer)?;
            sheet.set(at, value);
        }
    }
    Ok(())
}

fn not_an_answer(error: NotAnAnswer) -> Failure {
    Failure::new(error.to_string()).named("invalid_answer")
}

pub async fn answer(session: &mut Session, given: args::Answer) -> Result<(), End> {
    let as_json = given.print.json;
    let id = ApplicationId::new(given.id);
    let read = session.ask(&calls::application(&id)).await?;
    let item = read.read()?;
    if item.application.status != ApplicationStatus::NeedsAnswers {
        let hint = if item.application.status == ApplicationStatus::NeedsReview {
            format!(" Read its form with: aihawk review {id}")
        } else {
            String::new()
        };
        return Err(Failure::new(format!("This application asks nothing.{hint}"))
            .named("not_waiting")
            .into());
    }
    let mut sheet = Sheet::from(&item);
    change(&mut sheet, &given.set)?;
    if given.set.is_empty() && as_json {
        return out_json(&read.json);
    }
    if given.set.is_empty() && !is_attended() {
        return out(&show::application(Page::of_stdout(), &item));
    }
    if is_attended() {
        ask_the_rest(&mut sheet).await?;
    }
    let open: Vec<&str> = sheet.open_fields().map(|field| field.label.as_str()).collect();
    if !open.is_empty() {
        let words = format!("Nothing was sent. These need an answer too: {}", open.join(", "));
        return Err(Failure::new(words).named("invalid_answer").into());
    }
    let sent = session.answer(&id, &sheet.as_answers()).await?;
    let company = if sheet.company.is_empty() {
        "the company"
    } else {
        &sheet.company
    };
    said(
        as_json,
        &sent,
        &format!("Answered. The application to {company} goes on."),
    )
}

/// Each question that has no answer, until it has one.
async fn ask_the_rest(sheet: &mut Sheet) -> Result<(), End> {
    for at in 0..sheet.fields.len() {
        while sheet.is_open(&sheet.fields[at]) {
            let field = &sheet.fields[at];
            let typed = prompt(&question(field)).await?;
            match parse(field, &[typed]) {
                Ok(value) => sheet.set(at, value),
                Err(error) => note(&error.to_string()),
            }
        }
    }
    Ok(())
}

fn question(field: &ReviewField) -> String {
    let labels: Vec<String> = options(field).iter().map(|choice| choice.label.clone()).collect();
    if labels.is_empty() {
        field.label.clone()
    } else {
        format!("{} ({})", field.label, labels.join(", "))
    }
}
