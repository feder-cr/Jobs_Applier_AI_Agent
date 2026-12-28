//! The form is filled in and waits. The person reads it, changes answers, and says yes or no: once, to exactly the form
//! they saw.

use std::time::Duration;

use contract::{
    ApiError, Application, ApplicationId, ApplicationStatus, Edit, Extra, Problem, ReviewDraftInput, SentWithIt,
};
use serde::{Deserialize, Serialize};
use sqlx::PgExecutor;
use store::hold_person;
use store::seal::Purpose;
use uuid::Uuid;

use super::edits::{NOT_ANSWERED, NOT_TAKEN, carried_over, changes_of, problem, problems_in};
use super::form::{edit_for_the_service, edit_of, field_of, lines_of};
use super::read::{application_now, row_of};
use super::refresh::{apply_event, read_event, was_not_sent};
use super::row::{Kept, Row, State};
use super::to_its_end;
use crate::ai::answer_drafts_for;
use crate::jobs::country_name;
use crate::money::give_back;
use crate::people::Person;
use crate::service::{
    self, ApplicationBody, FailureReason, Outcome, Refusal, Review, ReviewApplicationRequest, ReviewDecision,
    ReviewEdit, ReviewField,
};
use crate::{Result, Server};

/// When to look what became of a decision that got no answer.
const LOOK_AGAIN_AFTER: [Duration; 3] = if cfg!(any(test, feature = "testing")) {
    [Duration::from_millis(1); 3]
} else {
    [Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(10)]
};

fn not_waiting() -> ApiError {
    ApiError::new(409, "not_waiting", "There is nothing to review here right now.")
}

fn form_changed() -> ApiError {
    let words = "The company's form changed. Read it again. Your answers to the same questions are kept.";
    ApiError::new(409, "form_changed", words)
}

fn already_deciding() -> ApiError {
    let words = "This application is being sent or rejected already. Look again in a minute.";
    ApiError::new(409, "already_deciding", words)
}

fn fix_answers(message: &str, problems: Vec<Problem>) -> ApiError {
    ApiError::new(422, "fix_answers", message).with(Extra {
        problems,
        ..Extra::default()
    })
}

/// Some lines of the form need another look.
fn fix_these(problems: Vec<Problem>) -> ApiError {
    fix_answers("Some answers need another look before this can be sent.", problems)
}

fn unknown_outcome() -> ApiError {
    let words = "AIHawk could not tell whether that arrived. Open the application again before you decide.";
    ApiError::new(503, "unknown_outcome", words)
}

fn refusal_of(refusal: Refusal) -> ApiError {
    let code = refusal.code.as_deref();
    if refusal.status == 422 && !refusal.missing_fields.is_empty() {
        let words = match code {
            Some("missing_fields") => NOT_ANSWERED,
            _ => NOT_TAKEN,
        };
        return fix_these(
            refusal
                .missing_fields
                .iter()
                .map(|field| problem(field, words))
                .collect(),
        );
    }
    match (refusal.status, code) {
        (_, Some("review_outdated")) => form_changed(),
        (_, Some("review_in_progress")) => already_deciding(),
        (404 | 409 | 410, _) => not_waiting(),
        _ => {
            let words = "The company's form does not take these answers. Check them and try again.";
            fix_answers(words, Vec::new())
        }
    }
}

/// What the person has done on a form and not sent, and the form they did it on.
#[derive(Serialize, Deserialize)]
struct Draft {
    fields: Vec<ReviewField>,
    edits: Vec<ReviewEdit>,
}

/// An application whose form waits for the person.
struct Waiting {
    id: Uuid,
    /// What the service calls it.
    sent_id: String,
}

pub async fn read_review(server: &Server, person: &Person, id: &ApplicationId) -> Result<contract::Review> {
    let (waiting, form) = waiting_form(server, person, id, None).await?;
    let (row, edits, mut drafts, (body, resume_file_name, tailored)) = tokio::try_join!(
        row_of(server, person, id),
        edits_for(server, person, waiting.id, &form),
        answer_drafts_for(server, person, id),
        request_of(server, person, waiting.id),
    )?;
    let service::Candidate {
        first_name,
        last_name,
        email,
        phone,
        street_address,
        city,
        state,
        postal_code,
        country,
        ..
    } = body.candidate;
    let country = country.as_deref().and_then(country_name).map(str::to_owned);
    let place = [street_address, city, state, postal_code, country]
        .into_iter()
        .flatten();
    let place: Vec<_> = place.filter(|part| !part.is_empty()).collect();
    let field = |field: ReviewField| {
        let draft = drafts.remove(field.field_id.as_str());
        field_of(field, draft)
    };
    Ok(contract::Review {
        application: row.application(&server.settings.secret)?,
        review_id: form.review_id.into(),
        fields: form.fields.into_iter().map(field).collect(),
        sent_with_it: SentWithIt {
            name: format!("{first_name} {last_name}"),
            email,
            phone,
            place: place.join(", "),
            resume_file_name,
            tailored,
        },
        edits: edits.into_iter().map(edit_of).collect(),
        expires_at: contract::Time::new(form.expires_at),
    })
}

pub async fn save_draft(server: &Server, person: &Person, id: &ApplicationId, input: ReviewDraftInput) -> Result<()> {
    let row = row_of(server, person, id).await?;
    if row.shown.0 != ApplicationStatus::NeedsReview {
        return Err(not_waiting().into());
    }
    let content: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT content FROM review_drafts WHERE application_id = $1 AND review_id = $2")
            .bind(row.id)
            .bind(input.review_id.as_str())
            .fetch_optional(&server.db)
            .await?;
    // The form was kept when it was shown. Another one is here now, or this one was never shown.
    let content = content.filter(|_| row.review_id.as_deref() == Some(input.review_id.as_str()));
    let content = content.ok_or_else(form_changed)?;
    let Draft { fields, .. } = server.settings.secret.open_json(Purpose::Review, person.id, &content)?;
    let edits = changes_of(&fields, for_the_service(input.edits));
    keep(
        server,
        person,
        row.id,
        input.review_id.as_str(),
        &Draft { fields, edits },
    )
    .await
}

fn for_the_service(edits: Vec<Edit>) -> Vec<ReviewEdit> {
    edits.into_iter().map(edit_for_the_service).collect()
}

/// Sends it, with the person's changes in it. Only their own yes to exactly this version of the form gets here.
pub async fn approve(
    server: &Server,
    person: &Person,
    id: &ApplicationId,
    review: ReviewDraftInput,
) -> Result<Application> {
    decide(server, person, id, ReviewDecision::Approve, review).await
}

pub async fn reject(
    server: &Server,
    person: &Person,
    id: &ApplicationId,
    review: &contract::ReviewId,
) -> Result<Application> {
    let review = ReviewDraftInput {
        review_id: review.clone(),
        edits: Vec::new(),
    };
    decide(server, person, id, ReviewDecision::Reject, review).await
}

async fn decide(
    server: &Server,
    person: &Person,
    id: &ApplicationId,
    decision: ReviewDecision,
    review: ReviewDraftInput,
) -> Result<Application> {
    let (here, person, id) = (server.clone(), person.clone(), id.clone());
    to_its_end(server, async move {
        Deciding::begin(&here, &person, &id, decision, review)
            .await?
            .make()
            .await?;
        application_now(&here, &person, &id).await
    })
    .await
}

/// One yes or no that nobody else can give at the same time.
struct Deciding<'a> {
    server: &'a Server,
    person: &'a Person,
    waiting: Waiting,
    review_id: String,
    decision: ReviewDecision,
    draft: Draft,
    /// Its row in `review_decisions`.
    claim: Uuid,
}

impl<'a> Deciding<'a> {
    async fn begin(
        server: &'a Server,
        person: &'a Person,
        id: &ApplicationId,
        decision: ReviewDecision,
        input: ReviewDraftInput,
    ) -> Result<Self> {
        let review_id = input.review_id.into_string();
        let (waiting, form) = waiting_form(server, person, id, Some(&review_id)).await?;
        let edits = changes_of(&form.fields, for_the_service(input.edits));
        let problems = match decision {
            ReviewDecision::Approve => problems_in(&form, &edits),
            _ => Vec::new(),
        };
        let draft = Draft {
            fields: form.fields,
            edits,
        };
        if decision == ReviewDecision::Approve {
            // Kept first: whatever happens next, their answers are not lost.
            keep(server, person, waiting.id, &review_id, &draft).await?;
        }
        if !problems.is_empty() {
            return Err(fix_these(problems).into());
        }
        // Of two devices that decide at the same moment, one gets the claim.
        let claim: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO review_decisions (application_id, review_id, decision, content, key_id)
             VALUES ($1, $2, $3, $4, $5::uuid) ON CONFLICT DO NOTHING RETURNING id",
        )
        .bind(waiting.id)
        .bind(&review_id)
        .bind(decision.as_str())
        .bind(server.settings.secret.seal_json(Purpose::Review, person.id, &draft))
        .bind(person.key_id.as_str())
        .fetch_optional(&server.db)
        .await?;
        Ok(Self {
            claim: claim.ok_or_else(already_deciding)?,
            server,
            person,
            waiting,
            review_id,
            decision,
            draft,
        })
    }

    async fn make(self) -> Result<()> {
        let request = ReviewApplicationRequest {
            review_id: self.review_id.clone(),
            decision: self.decision.clone(),
            edits: (!self.draft.edits.is_empty()).then(|| self.draft.edits.clone()),
            validate_only: None,
        };
        let service = self.server.service_for(self.person.id);
        let Err(error) = service.review(&self.waiting.sent_id, &request).await else {
            return self.made().await;
        };
        let outcome = error.outcome();
        if outcome == Outcome::Unknown {
            return self.look_again().await;
        }
        self.settle("refused", error.code()).await?;
        Err(match error {
            error if error.is_our_trouble() => error.into(),
            service::ServiceError::Refused(refusal) if outcome == Outcome::Refused => refusal_of(refusal).into(),
            _ => {
                let words = "AIHawk is busy, and nothing was sent. Try again in a minute.";
                ApiError::new(503, "unavailable", words).into()
            }
        })
    }

    /// Not made, or nobody knows.
    async fn settle(&self, outcome: &str, code: Option<&str>) -> Result<()> {
        Ok(settle(&self.server.db, self.claim, outcome, code).await?)
    }

    /// What came of it is written down with it, and a rejected one is given back.
    async fn made(&self) -> Result<()> {
        let (secret, person, id) = (&self.server.settings.secret, self.person.id, self.waiting.id);
        let mut tx = self.server.db.begin().await?;
        hold_person(&mut tx, person).await?;
        settle(&mut tx, self.claim, "made", None).await?;
        if self.decision == ReviewDecision::Approve {
            let answers = lines_of(&self.draft.fields, &self.draft.edits);
            // Another form that arrived in the meantime still waits for them.
            sqlx::query(
                "UPDATE applications SET answers = $2, updated_at = now(), reads = 0,
                   status = CASE WHEN status = 'NEEDS_REVIEW' AND review_id = $3 THEN 'SUBMITTING' ELSE status END,
                   next_read_at = CASE WHEN status = 'NEEDS_REVIEW' AND review_id = $3 THEN now() + interval '5 seconds'
                     ELSE next_read_at END
                 WHERE id = $1",
            )
            .bind(id)
            .bind(secret.seal_json(Purpose::Answers, person, &answers))
            .bind(&self.review_id)
            .execute(&mut tx)
            .await?;
        } else {
            let rejected = Kept::failed(FailureReason::ReviewRejected, true);
            let ended = sqlx::query(
                "UPDATE applications SET status = 'FAILED', event = $2, blocks_job = false, updated_at = now(),
                   reads = 0, next_read_at = now() + interval '5 seconds'
                 WHERE id = $1 AND status = 'NEEDS_REVIEW'",
            )
            .bind(id)
            .bind(secret.seal_json(Purpose::Event, person, &rejected));
            if ended.execute(&mut tx).await?.rows_affected() > 0 {
                give_back(&mut tx, id).await?;
            }
        }
        Ok(tx.commit().await?)
    }

    /// The decision went out and no answer came back. It is never sent a second time from here: we look what became of
    /// it.
    async fn look_again(&self) -> Result<()> {
        let mut still_waits = false;
        for wait in LOOK_AGAIN_AFTER {
            tokio::time::sleep(wait).await;
            let service = self.server.service_for(self.person.id);
            let Ok(event) = service.application(&self.waiting.sent_id).await else {
                still_waits = false;
                continue;
            };
            let form = event
                .review
                .as_ref()
                .filter(|_| event.status == service::ApplicationStatus::NeedsReview);
            still_waits = form.is_some_and(|form| form.review_id == self.review_id);
            if still_waits {
                continue;
            }
            let (person, id) = (self.person.id, self.waiting.id);
            if event.status == service::ApplicationStatus::NeedsReview {
                apply_event(self.server, person, id, event).await?;
                self.settle("unknown", Some("another_form")).await?;
                return Err(form_changed().into());
            }
            if self.decision == ReviewDecision::Reject && !was_not_sent(&event) {
                // A yes from before arrived after all, and this no came too late.
                self.settle("refused", Some("not_awaiting_review")).await?;
                apply_event(self.server, person, id, event).await?;
                return Err(not_waiting().into());
            }
            self.made().await?;
            apply_event(self.server, person, id, event).await?;
            return Ok(());
        }
        if still_waits {
            // The same form is there: the decision did not arrive, and they can make it again.
            self.settle("refused", Some("not_arrived")).await?;
        } else {
            self.settle("unknown", None).await?;
        }
        Err(unknown_outcome().into())
    }
}

async fn settle(on: impl PgExecutor<'_>, claim: Uuid, outcome: &str, code: Option<&str>) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE review_decisions SET outcome = $2, code = $3, settled_at = now() WHERE id = $1")
        .bind(claim)
        .bind(outcome)
        .bind(code)
        .execute(on)
        .await?;
    Ok(())
}

/// The form that waits, read this moment. With `review_id`, only if it is still the one the person read.
async fn waiting_form(
    server: &Server,
    person: &Person,
    id: &ApplicationId,
    review_id: Option<&str>,
) -> Result<(Waiting, Review)> {
    let Row {
        id,
        sent_id: Some(sent_id),
        state: State::Accepted,
        ..
    } = row_of(server, person, id).await?
    else {
        return Err(not_waiting().into());
    };
    let event = read_event(server, person.id, id, &sent_id, None).await?;
    let event = event.ok_or_else(not_waiting)?;
    apply_event(server, person.id, id, event.clone()).await?;
    let form = event
        .review
        .filter(|_| event.status == service::ApplicationStatus::NeedsReview);
    let form = form.ok_or_else(not_waiting)?;
    if is_decided(server, id, &form.review_id).await? {
        return Err(not_waiting().into());
    }
    if review_id.is_some_and(|read| read != form.review_id) {
        return Err(form_changed().into());
    }
    Ok((Waiting { id, sent_id }, form))
}

/// Whether this form had its yes or no a moment ago, which the service may not show yet. When the form still waits
/// minutes later, that decision never arrived, and the person can make it again. Only one is taken for each form, so a
/// very late first one cannot send the application twice.
async fn is_decided(server: &Server, id: Uuid, review_id: &str) -> Result<bool> {
    sqlx::query(
        "UPDATE review_decisions SET outcome = 'refused', code = 'not_arrived', settled_at = now()
         WHERE application_id = $1 AND review_id = $2 AND outcome <> 'refused'
           AND created_at < now() - interval '2 minutes'",
    )
    .bind(id)
    .bind(review_id)
    .execute(&server.db)
    .await?;
    let made = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM review_decisions
           WHERE application_id = $1 AND review_id = $2 AND outcome = 'made')",
    );
    Ok(made.bind(id).bind(review_id).fetch_one(&server.db).await?)
}

async fn keep(server: &Server, person: &Person, id: Uuid, review_id: &str, draft: &Draft) -> Result<()> {
    sqlx::query(
        "INSERT INTO review_drafts (application_id, review_id, content) VALUES ($1, $2, $3)
         ON CONFLICT (application_id) DO UPDATE
           SET review_id = excluded.review_id, content = excluded.content, updated_at = now()",
    )
    .bind(id)
    .bind(review_id)
    .bind(server.settings.secret.seal_json(Purpose::Review, person.id, draft))
    .execute(&server.db)
    .await?;
    Ok(())
}

/// Their edits for this form, taken over from the one before it where the question is the same.
async fn edits_for(server: &Server, person: &Person, id: Uuid, form: &Review) -> Result<Vec<ReviewEdit>> {
    let kept: Option<(String, Vec<u8>)> =
        sqlx::query_as("SELECT review_id, content FROM review_drafts WHERE application_id = $1")
            .bind(id)
            .fetch_optional(&server.db)
            .await?;
    let edits = match kept {
        None => Vec::new(),
        Some((review_id, content)) => {
            let before: Draft = server.settings.secret.open_json(Purpose::Review, person.id, &content)?;
            if review_id == form.review_id {
                return Ok(before.edits);
            }
            carried_over(&before.fields, before.edits, &form.fields)
        }
    };
    let draft = Draft {
        fields: form.fields.clone(),
        edits,
    };
    keep(server, person, id, &form.review_id, &draft).await?;
    Ok(draft.edits)
}

/// What the application was sent with, the name of the resume that went along, and whether that was made for the job.
async fn request_of(server: &Server, person: &Person, id: Uuid) -> Result<(ApplicationBody, String, bool)> {
    let (request, resume_file_name, tailored): (Vec<u8>, String, bool) =
        sqlx::query_as("SELECT request, resume_file_name, tailored FROM applications WHERE id = $1")
            .bind(id)
            .fetch_one(&server.db)
            .await?;
    let body = server
        .settings
        .secret
        .open_json(Purpose::Request, person.id, &request)?;
    Ok((body, resume_file_name, tailored))
}
