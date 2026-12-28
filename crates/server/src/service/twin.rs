//! The service in memory, for tests. It keeps the rules its documentation states, and a test moves it along by hand: it
//! fills in forms, asks questions, sends or fails applications, brings mail, refuses calls and loses answers.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use contract::{ListingId, MessageId, WhichJob};
use store::PersonId;
use tokio::sync::oneshot;
use uuid::Uuid;

use super::*;

/// What goes wrong with a call.
#[derive(Debug)]
pub enum Mishap {
    Refused(ServiceError),
    /// It arrived and was refused, which is told once this comes.
    RefusedLate(ServiceError, oneshot::Receiver<()>),
    /// It never arrived.
    LostBefore,
    /// It was made, and its answer never came back.
    LostAfter,
    /// It was made, and its answer comes once this does.
    Slow(oneshot::Receiver<()>),
}

/// A call that arrived.
#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    SearchJobs(Box<CatalogJobsQuery>),
    Job(ListingId),
    Apply(Box<ApplicationBody>, ApplicationIds),
    Application(String),
    Answer(String, Vec<Answer>),
    Review(String, ReviewApplicationRequest),
    CreateInbox(String, String),
    Message(MessageId),
    DeleteMember,
    Mail(Option<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Call {
    SearchJobs,
    Job,
    Apply,
    Application,
    Answer,
    Review,
    CreateInbox,
    Message,
    DeleteMember,
    Mail,
}

impl Asked {
    fn call(&self) -> Call {
        match self {
            Self::SearchJobs(_) => Call::SearchJobs,
            Self::Job(_) => Call::Job,
            Self::Apply(..) => Call::Apply,
            Self::Application(_) => Call::Application,
            Self::Answer(..) => Call::Answer,
            Self::Review(..) => Call::Review,
            Self::CreateInbox(..) => Call::CreateInbox,
            Self::Message(_) => Call::Message,
            Self::DeleteMember => Call::DeleteMember,
            Self::Mail(_) => Call::Mail,
        }
    }
}

/// A refusal as the service makes it.
pub fn refusal(status: u16, code: &str) -> ServiceError {
    refusal_of(status, code, &[])
}

fn refusal_of(status: u16, code: &str, missing_fields: &[&str]) -> ServiceError {
    ServiceError::Refused(Refusal {
        status,
        code: Some(code.into()),
        missing_fields: missing_fields.iter().map(|&field| field.into()).collect(),
        retry_after: None,
        request_id: Some("req_twin".into()),
    })
}

/// What was asked, and what goes wrong on the way.
#[derive(Default)]
struct Line {
    calls: Vec<Asked>,
    mishaps: HashMap<Call, VecDeque<Mishap>>,
}

/// What still happens to a call once its work is done.
enum After {
    Nothing,
    Lost,
    Slow(oneshot::Receiver<()>),
    Refused(ServiceError, oneshot::Receiver<()>),
}

impl Line {
    fn next(&mut self, call: Call, mishaps: impl IntoIterator<Item = Mishap>) {
        self.mishaps.entry(call).or_default().extend(mishaps);
    }

    fn made(&self, call: Call) -> Vec<Asked> {
        self.calls
            .iter()
            .filter(|asked| asked.call() == call)
            .cloned()
            .collect()
    }

    fn arrive(&mut self, asked: Asked) -> Answered<After> {
        let mishap = self.mishaps.get_mut(&asked.call()).and_then(VecDeque::pop_front);
        if matches!(mishap, Some(Mishap::LostBefore)) {
            return Err(ServiceError::NoAnswer);
        }
        self.calls.push(asked);
        match mishap {
            Some(Mishap::Refused(error)) => Err(error),
            Some(Mishap::RefusedLate(error, until)) => Ok(After::Refused(error, until)),
            Some(Mishap::LostBefore | Mishap::LostAfter) => Ok(After::Lost),
            Some(Mishap::Slow(until)) => Ok(After::Slow(until)),
            None => Ok(After::Nothing),
        }
    }
}

impl After {
    async fn then<T>(self, answer: Answered<T>) -> Answered<T> {
        // A test that lets go of the other end has waited long enough.
        match self {
            Self::Nothing => answer,
            Self::Lost => Err(ServiceError::NoAnswer),
            Self::Slow(until) => {
                drop(until.await);
                answer
            }
            Self::Refused(error, until) => {
                drop(until.await);
                Err(error)
            }
        }
    }
}

const HELD: &str = "nothing in here panics while it holds this";

/// All of it: everyone's mail in one list, and what it does for each person.
#[derive(Default)]
pub struct Twin {
    mail: Arc<Mail>,
    members: Mutex<HashMap<PersonId, Arc<TwinService>>>,
}

impl Twin {
    pub fn mail(&self) -> &Mail {
        &self.mail
    }

    pub fn member(&self, person: PersonId) -> Arc<TwinService> {
        let mut members = self.members.lock().expect(HELD);
        let member = members
            .entry(person)
            .or_insert_with(|| Arc::new(TwinService::new(person, self.mail.clone())));
        member.clone()
    }
}

#[async_trait]
impl Connections for Twin {
    fn service(&self, person: PersonId, _: Option<Duration>) -> Arc<dyn Service> {
        self.member(person)
    }

    async fn mail(&self, cursor: Option<&str>) -> Answered<MailPage> {
        self.mail.read(cursor).await
    }
}

#[derive(Default)]
pub struct Mail(Mutex<(Line, Vec<Letter>)>);

impl Mail {
    fn lock(&self) -> MutexGuard<'_, (Line, Vec<Letter>)> {
        self.0.lock().expect(HELD)
    }

    /// What happens to the next reads of the mail.
    pub fn next(&self, mishaps: impl IntoIterator<Item = Mishap>) {
        self.lock().0.next(Call::Mail, mishaps);
    }

    /// The cursors it was read from.
    pub fn read_from(&self) -> Vec<Option<String>> {
        let cursor = |asked| {
            if let Asked::Mail(cursor) = asked {
                Some(cursor)
            } else {
                None
            }
        };
        self.lock().0.made(Call::Mail).into_iter().filter_map(cursor).collect()
    }

    pub fn keep(&self, letter: Letter) {
        self.lock().1.push(letter);
    }

    async fn read(&self, cursor: Option<&str>) -> Answered<MailPage> {
        let (after, page) = {
            let (line, kept) = &mut *self.lock();
            let after = line.arrive(Asked::Mail(cursor.map(str::to_owned)))?;
            let from = cursor.and_then(|cursor| cursor.parse().ok()).unwrap_or(0);
            let until = kept.len().min(from + 100);
            let person_of = |member: &str| member.strip_suffix(".me")?.parse().ok().map(PersonId);
            let messages = kept[from.min(until)..until]
                .iter()
                .map(|letter| (person_of(&letter.message.external_user_id), letter.message.clone()))
                .collect();
            let page = MailPage {
                messages,
                next_cursor: Some(until.to_string()),
                has_more: until < kept.len(),
            };
            (after, page)
        };
        after.then(Ok(page)).await
    }
}

struct Sent {
    body: ApplicationBody,
    idempotency_key: Uuid,
    job_key: String,
    event: ApplicationEvent,
}

impl Sent {
    /// Whether it still stands in the way of another one for the same job.
    fn stands(&self) -> bool {
        let unknown = |failure: &Failure| failure.reason == FailureReason::OutcomeUnconfirmed;
        self.event.status != ApplicationStatus::Failed || self.event.failure.as_ref().is_some_and(unknown)
    }
}

struct State {
    line: Line,
    /// What is in the jobs database.
    jobs: Vec<CatalogJobDetail>,
    not_reviewable: HashSet<String>,
    closed: HashSet<String>,
    applications: HashMap<String, Sent>,
    address: Option<String>,
    /// The filters each cursor was made for, and where it goes on.
    cursors: HashMap<String, (CatalogJobsQuery, usize)>,
    clock: DateTime<Utc>,
}

/// What the service does for one person.
pub struct TwinService {
    person: PersonId,
    mail: Arc<Mail>,
    state: Mutex<State>,
}

/// What a test does to it.
impl TwinService {
    pub fn new(person: PersonId, mail: Arc<Mail>) -> Self {
        let state = State {
            line: Line::default(),
            jobs: invented_jobs(),
            not_reviewable: HashSet::new(),
            closed: HashSet::new(),
            applications: HashMap::new(),
            address: None,
            cursors: HashMap::new(),
            clock: Utc::now(),
        };
        Self {
            person,
            mail,
            state: Mutex::new(state),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect(HELD)
    }

    /// What happens to the next calls of this kind, in turn.
    pub fn next(&self, call: Call, mishaps: impl IntoIterator<Item = Mishap>) {
        self.lock().line.next(call, mishaps);
    }

    /// The calls of this kind that arrived, in order.
    pub fn made(&self, call: Call) -> Vec<Asked> {
        self.lock().line.made(call)
    }

    /// From here on nothing goes wrong any more.
    pub fn forgive(&self) {
        self.lock().line.mishaps.clear();
    }

    /// The applications that were taken and have not failed, by their ids.
    pub fn standing(&self) -> Vec<String> {
        let state = self.lock();
        let stand = state.applications.iter().filter(|(_, sent)| sent.stands());
        let mut ids: Vec<_> = stand.map(|(id, _)| id.clone()).collect();
        ids.sort_unstable();
        ids
    }

    pub fn change_jobs(&self, change: impl FnOnce(&mut Vec<CatalogJobDetail>)) {
        change(&mut self.lock().jobs);
    }

    /// The job is open no more, though a search found it.
    pub fn close(&self, listing: &str) {
        self.lock().closed.insert(listing.into());
    }

    /// Its form cannot be shown before it is sent.
    pub fn cannot_be_reviewed(&self, listing: &str) {
        self.lock().not_reviewable.insert(listing.into());
    }

    /// The form is filled in and waits. Called again, it is another form, as after a change by the employer.
    pub fn ask_review(&self, id: &str, fields: Vec<ReviewField>) -> Review {
        let mut state = self.lock();
        let review = Review {
            review_id: Uuid::new_v4().to_string(),
            fields,
            expires_at: iso(state.now() + TimeDelta::weeks(1)),
        };
        let waits = ApplicationEvent {
            status: ApplicationStatus::NeedsReview,
            review: Some(review.clone()),
            ..Default::default()
        };
        state.go_on(id, waits).expect("the application is there");
        review
    }

    pub fn ask_questions(&self, id: &str, questions: Vec<Question>) {
        let waits = ApplicationEvent {
            status: ApplicationStatus::NeedsAnswers,
            questions: Some(questions),
            ..Default::default()
        };
        self.lock().go_on(id, waits).expect("the application is there");
    }

    pub fn submit(&self, id: &str, proof: SubmissionProof) {
        let mut state = self.lock();
        let form = state.sent(id).expect("the application is there").event.review.take();
        let fields = form.map(|review| review.fields).unwrap_or_default();
        let sent = ApplicationEvent {
            status: ApplicationStatus::Submitted,
            submission: Some(Submission {
                proof,
                submitted_at: iso(state.clock),
                ..Default::default()
            }),
            submitted_form: Some(SubmittedForm {
                fields: as_another(&fields),
            }),
            ..Default::default()
        };
        state.go_on(id, sent).expect("the application is there");
    }

    pub fn fail(&self, id: &str, reason: FailureReason, retryable: bool) {
        self.lock()
            .fail(id, reason, retryable)
            .expect("the application is there");
    }

    /// A company wrote. `change` says what is different from the usual letter.
    pub fn receive(&self, change: impl FnOnce(&mut Letter)) -> Letter {
        let mut letter = {
            let mut state = self.lock();
            Letter {
                message: InboxMessage {
                    message_id: Uuid::new_v4().to_string(),
                    external_user_id: self.name(),
                    to: state.address.clone().unwrap_or_default(),
                    from: "jobs@harborlight.example.com".into(),
                    from_name: Some("Harborlight".into()),
                    subject: Some("We have your application".into()),
                    snippet: Some("Thank you for applying.".into()),
                    verification: false,
                    attachments: Vec::new(),
                    received_at: iso(state.now()),
                },
                text: Some("Thank you for applying.".into()),
                html: None,
            }
        };
        change(&mut letter);
        self.mail.keep(letter.clone());
        letter
    }

    fn name(&self) -> String {
        format!("{}.me", self.person)
    }

    async fn answered<T>(&self, asked: Asked, work: impl FnOnce(&mut State) -> Answered<T>) -> Answered<T> {
        let (after, answer) = {
            let mut state = self.lock();
            let after = state.line.arrive(asked)?;
            let answer = match &after {
                After::Refused(error, _) => Err(error.clone()), // nothing is done for it
                _ => work(&mut state),
            };
            (after, answer)
        };
        after.then(answer).await
    }
}

#[async_trait]
impl Service for TwinService {
    async fn search_jobs(&self, query: &CatalogJobsQuery) -> Answered<CatalogJobsPage> {
        self.answered(Asked::SearchJobs(Box::new(query.clone())), |state| state.search(query))
            .await
    }

    async fn job(&self, listing: &ListingId) -> Answered<CatalogJobDetail> {
        self.answered(Asked::Job(listing.clone()), |state| {
            let open = !state.closed.contains(listing.as_str());
            let job = state.jobs.iter().find(|job| open && job.listing_id == listing.as_str());
            job.cloned().ok_or_else(|| refusal(404, "job_not_found"))
        })
        .await
    }

    async fn apply(&self, body: &ApplicationBody, ids: ApplicationIds) -> Answered<ApplicationAccepted> {
        self.answered(Asked::Apply(Box::new(body.clone()), ids), |state| {
            state.apply(self.name(), body, ids.idempotency_key)
        })
        .await
    }

    async fn application(&self, id: &str) -> Answered<ApplicationEvent> {
        self.answered(Asked::Application(id.into()), |state| Ok(state.sent(id)?.event.clone()))
            .await
    }

    async fn answer(&self, id: &str, answers: Vec<Answer>) -> Answered<ApplicationAccepted> {
        self.answered(Asked::Answer(id.into(), answers.clone()), |state| {
            state.answer(id, &answers)
        })
        .await
    }

    async fn review(&self, id: &str, decision: &ReviewApplicationRequest) -> Answered<ReviewApplicationResult> {
        self.answered(Asked::Review(id.into(), decision.clone()), |state| {
            state.review(id, decision).map(Into::into)
        })
        .await
    }

    async fn create_inbox(&self, first_name: &str, last_name: &str) -> Answered<String> {
        self.answered(Asked::CreateInbox(first_name.into(), last_name.into()), |state| {
            let address = format!("{}@inbox.example.com", first_name.to_lowercase());
            Ok(state.address.get_or_insert(address).clone())
        })
        .await
    }

    async fn message(&self, id: &MessageId) -> Answered<Letter> {
        let name = self.name();
        self.answered(Asked::Message(id.clone()), |_| {
            let theirs =
                |letter: &&Letter| letter.message.external_user_id == name && letter.message.message_id == id.as_str();
            let letter = self.mail.lock().1.iter().find(theirs).cloned();
            letter.ok_or_else(|| refusal(404, "message_not_found"))
        })
        .await
    }

    async fn delete_member(&self) -> Answered<()> {
        let name = self.name();
        self.answered(Asked::DeleteMember, |state| {
            state.applications.clear();
            state.address = None;
            let of_others = |letter: &Letter| letter.message.external_user_id != name;
            self.mail.lock().1.retain(of_others);
            Ok(())
        })
        .await
    }
}

impl State {
    /// Always later than the last time, so that events have one order.
    fn now(&mut self) -> DateTime<Utc> {
        self.clock = Utc::now().max(self.clock + TimeDelta::milliseconds(1));
        self.clock
    }

    fn sent(&mut self, id: &str) -> Answered<&mut Sent> {
        self.applications
            .get_mut(id)
            .ok_or_else(|| refusal(404, "application_not_found"))
    }

    /// The next event of an application. What is about the job stays.
    fn go_on(&mut self, id: &str, to: ApplicationEvent) -> Answered<ApplicationAccepted> {
        let occurred_at = iso(self.now());
        let status = to.status.clone();
        let event = &mut self.sent(id)?.event;
        *event = ApplicationEvent {
            event_id: Uuid::new_v4().to_string(),
            application_id: id.into(),
            external_user_id: event.external_user_id.clone(),
            listing_id: event.listing_id.clone(),
            job_url: event.job_url.clone(),
            review_before_submit: event.review_before_submit,
            occurred_at,
            ..to
        };
        Ok(ApplicationAccepted {
            application_id: id.into(),
            status,
            ..Default::default()
        })
    }

    fn submitting(&mut self, id: &str) -> Answered<ApplicationAccepted> {
        let submitting = ApplicationEvent {
            status: ApplicationStatus::Submitting,
            ..Default::default()
        };
        self.go_on(id, submitting)
    }

    fn fail(&mut self, id: &str, reason: FailureReason, retryable: bool) -> Answered<ApplicationAccepted> {
        let failed = ApplicationEvent {
            status: ApplicationStatus::Failed,
            failure_reason: Some(reason.as_str().into()),
            failure: Some(Failure {
                message: format!("It failed: {}.", reason.as_str()),
                reason,
                retryable,
                ..Default::default()
            }),
            refunded: true,
            ..Default::default()
        };
        self.go_on(id, failed)
    }

    fn search(&mut self, query: &CatalogJobsQuery) -> Answered<CatalogJobsPage> {
        let paid = query.salary_min.is_none() || (query.salary_currency.is_some() && query.salary_period.is_some());
        let narrow = query.q.is_some()
            || query.role_family.is_some()
            || query.job_type.is_some()
            || query.state.is_some()
            || query.city.is_some()
            || query.company_name.is_some();
        if !paid || !narrow {
            return Err(refusal(400, "invalid_input"));
        }
        let filters = CatalogJobsQuery {
            cursor: None,
            limit: None,
            ..query.clone()
        };
        let from = match &query.cursor {
            None => 0,
            Some(cursor) => match self.cursors.get(cursor) {
                Some((made_for, from)) if *made_for == filters => *from,
                _ => return Err(refusal(400, "invalid_cursor")),
            },
        };
        let mut found: Vec<_> = self.jobs.iter().filter(|job| matches(job, &filters)).collect();
        if query.sort == Some(CatalogSort::Newest) || query.q.is_none() {
            found.sort_by(|one, other| other.posted_at.cmp(&one.posted_at));
        }
        let limit = query.limit.unwrap_or(25);
        let until = from + usize::try_from(limit).unwrap_or(0);
        let page = &found[from.min(found.len())..until.min(found.len())];
        let has_more = found.len() > until;
        let next_cursor = has_more.then(|| Uuid::new_v4().to_string());
        let page = CatalogJobsPage {
            jobs: as_another(&page),
            pagination: CatalogPagination {
                limit,
                has_more,
                next_cursor: next_cursor.clone(),
            },
        };
        if let Some(cursor) = next_cursor {
            self.cursors.insert(cursor, (filters, until));
        }
        Ok(page)
    }

    fn apply(
        &mut self,
        external_user_id: String,
        body: &ApplicationBody,
        idempotency_key: Uuid,
    ) -> Answered<ApplicationAccepted> {
        let earlier = self
            .applications
            .iter()
            .find(|(_, sent)| sent.idempotency_key == idempotency_key);
        if let Some((id, sent)) = earlier {
            if sent.body != *body {
                return Err(refusal(409, "idempotency_conflict"));
            }
            // Whatever has become of it since.
            return Ok(ApplicationAccepted {
                application_id: id.clone(),
                status: ApplicationStatus::Queued,
                ..Default::default()
            });
        }
        let job = match &body.job {
            WhichJob::Listing { listing_id } => {
                if self.closed.contains(listing_id.as_str()) {
                    return Err(refusal(410, "job_closed"));
                }
                let job = self.jobs.iter().find(|job| job.listing_id == listing_id.as_str());
                let open = job.filter(|job| job.can_apply);
                Some(open.ok_or_else(|| refusal(422, "unsupported_listing"))?)
            }
            WhichJob::Address { job_url } => self.jobs.iter().find(|job| job.url == job_url.as_str()),
        };
        if body.review_before_submit && job.is_some_and(|job| self.not_reviewable.contains(&job.listing_id)) {
            return Err(refusal(422, "review_unsupported"));
        }
        let candidate = &body.candidate;
        let missing: Vec<_> = [
            ("firstName", &candidate.first_name),
            ("lastName", &candidate.last_name),
            ("email", &candidate.email),
            ("phone", &candidate.phone),
        ]
        .into_iter()
        .filter_map(|(name, value)| value.is_empty().then_some(name))
        .collect();
        if !missing.is_empty() {
            return Err(refusal_of(422, "missing_fields", &missing));
        }
        let listing_id = job.map(|job| job.listing_id.clone());
        let job_key = match (&body.job, job) {
            (_, Some(job)) => job.url.clone(),
            (WhichJob::Address { job_url }, None) => job_url.as_str().to_owned(),
            (WhichJob::Listing { listing_id }, None) => listing_id.to_string(),
        };
        if self
            .applications
            .values()
            .any(|other| other.job_key == job_key && other.stands())
        {
            return Err(refusal(409, "already_applied"));
        }
        let id = format!("app_{}", Uuid::new_v4());
        let event = ApplicationEvent {
            event_id: Uuid::new_v4().to_string(),
            application_id: id.clone(),
            external_user_id,
            listing_id: listing_id.clone(),
            job_url: Some(job_key.clone()),
            review_before_submit: body.review_before_submit.then_some(true),
            status: ApplicationStatus::Queued,
            occurred_at: iso(self.now()),
            ..Default::default()
        };
        let sent = Sent {
            body: body.clone(),
            idempotency_key,
            job_key: job_key.clone(),
            event,
        };
        self.applications.insert(id.clone(), sent);
        Ok(ApplicationAccepted {
            application_id: id,
            status: ApplicationStatus::Queued,
            listing_id,
            job_url: Some(job_key),
            ..Default::default()
        })
    }

    fn answer(&mut self, id: &str, answers: &[Answer]) -> Answered<ApplicationAccepted> {
        let event = &self.sent(id)?.event;
        if event.status != ApplicationStatus::NeedsAnswers {
            return Err(refusal(409, "not_awaiting_answers"));
        }
        let questions = event.questions.as_deref().unwrap_or_default();
        let given = |question: &Question| answers.iter().any(|answer| answer.question_id == question.question_id);
        let missing: Vec<_> = questions.iter().filter(|question| !given(question)).collect();
        if !missing.is_empty() {
            let missing: Vec<_> = missing.iter().map(|question| question.question_id.as_str()).collect();
            return Err(refusal_of(422, "missing_fields", &missing));
        }
        let fits = |answer: &&Answer| {
            let question = questions
                .iter()
                .find(|question| question.question_id == answer.question_id);
            question.is_some_and(|question| {
                let options = question.options.as_deref();
                options.is_none_or(|options| match &answer.value {
                    StringOrList::String(one) => options.contains(one),
                    StringOrList::List(several) => several.iter().all(|one| options.contains(one)),
                    _ => false,
                })
            })
        };
        let wrong: Vec<_> = answers
            .iter()
            .filter(|answer| !fits(answer))
            .map(|answer| answer.question_id.as_str())
            .collect();
        if !wrong.is_empty() {
            return Err(refusal_of(422, "invalid_answer", &wrong));
        }
        self.submitting(id)
    }

    fn review(&mut self, id: &str, decision: &ReviewApplicationRequest) -> Answered<ApplicationAccepted> {
        let event = &self.sent(id)?.event;
        let Some(review) = event
            .review
            .as_ref()
            .filter(|_| event.status == ApplicationStatus::NeedsReview)
        else {
            return Err(refusal(409, "not_awaiting_review"));
        };
        if review.review_id != decision.review_id {
            return Err(refusal(409, "review_outdated"));
        }
        if decision.decision == ReviewDecision::Reject {
            return self.fail(id, FailureReason::ReviewRejected, false);
        }
        let edits = decision.edits.as_deref().unwrap_or_default();
        let fits = |edit: &&ReviewEdit| {
            let field = review.fields.iter().find(|field| field.field_id == edit.field_id);
            field.is_some_and(|field| match (&edit.value, &field.options) {
                (value, _) if !field.editable => field.removable == Some(true) && value.is_none(),
                (Some(value), Some(options)) => {
                    let allowed = |one: &String| options.iter().any(|option| option.value == *one);
                    texts_of(value).iter().all(allowed)
                }
                _ => true,
            })
        };
        let wrong: Vec<_> = edits
            .iter()
            .filter(|edit| !fits(edit))
            .map(|edit| edit.field_id.as_str())
            .collect();
        if !wrong.is_empty() {
            return Err(refusal_of(422, "invalid_edit", &wrong));
        }
        let missing: Vec<_> = unanswered_fields(review, edits)
            .iter()
            .map(|field| field.field_id.as_str())
            .collect();
        if !missing.is_empty() {
            return Err(refusal_of(422, "missing_fields", &missing));
        }
        self.submitting(id)
    }
}

fn iso(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// The same facts in another of the service's types, which has fewer of them.
fn as_another<T: serde::de::DeserializeOwned>(value: &impl Serialize) -> T {
    let value = serde_json::to_value(value).expect("the service's types are JSON");
    serde_json::from_value(value).expect("one type has all that the other has")
}

fn texts_of(value: &FieldValue) -> Vec<String> {
    match value {
        FieldValue::String(text) => vec![text.clone()],
        FieldValue::Number(number) => vec![number.to_string()],
        FieldValue::Bool(flag) => vec![flag.to_string()],
        FieldValue::List(texts) => texts.clone(),
        _ => Vec::new(),
    }
}

fn matches(job: &CatalogJobDetail, query: &CatalogJobsQuery) -> bool {
    /// Whether it is not asked for, or as asked.
    fn is<T>(asked: &Option<T>, so: impl FnOnce(&T) -> bool) -> bool {
        asked.as_ref().is_none_or(so)
    }
    let title = job.title.to_lowercase();
    let pays = |least: &f64| {
        *least == 0.0
            || (job.salary_currency == query.salary_currency
                && job.salary_period.as_deref() == query.salary_period.as_ref().map(SalaryPeriod::as_str)
                && job.salary_max.or(job.salary_min).unwrap_or(0.0) >= *least)
    };
    let since = Utc::now() - TimeDelta::days(query.posted_within_days.unwrap_or(7));
    let has_all_of = |words: &str| words.split_whitespace().all(|word| title.contains(word));
    is(&query.q, |q| q.to_lowercase().split('|').any(has_all_of))
        && is(&query.country, |country| job.countries.contains(country))
        && is(&query.state, |state| job.states.contains(state))
        && is(&query.city, |city| {
            job.cities.iter().any(|known| known.to_lowercase() == city.to_lowercase())
        })
        // These hold the very words of the listing.
        && is(&query.workplace_type, |kind| job.workplace_type == *kind)
        && is(&query.job_type, |kind| job.job_type == *kind)
        && is(&query.employment_type, |kind| job.employment_type.as_ref() == Some(kind))
        && is(&query.role_family, |kind| job.role_family.as_ref() == Some(kind))
        && is(&query.salary_min, pays)
        && is(&query.employer_h1b, |filed| {
            job.employer_h1b.as_ref().is_some_and(|employer| employer.has_filings == *filed)
        })
        && !(query.exclude_clearance == Some(true) && job.clearance_required)
        && !(query.exclude_citizen_only == Some(true) && job.citizen_only)
        && is(&query.company_name, |name| {
            job.company_name.to_lowercase().contains(&name.to_lowercase())
        })
        && is(&query.can_apply, |can| job.can_apply == *can)
        && job.posted_at.parse::<DateTime<Utc>>().is_ok_and(|posted| posted >= since)
}

/// A form with one of each thing that matters: filled in, locked, an upload to leave out, and an open question.
pub fn invented_form() -> Vec<ReviewField> {
    let field = |id: &str, label: &str, kind: &str| ReviewField {
        field_id: id.into(),
        label: label.into(),
        kind: kind.into(),
        required: true,
        editable: true,
        ..Default::default()
    };
    let option = |label: &str, value: &str| FieldOption {
        label: label.into(),
        value: value.into(),
    };
    vec![
        ReviewField {
            value: Some("Jane".into()),
            ..field("first_name", "First name", "text")
        },
        ReviewField {
            value: Some("jane.doe@example.com".into()),
            editable: false,
            ..field("email", "Email", "email")
        },
        ReviewField {
            file_name: Some("Jane-Doe.pdf".into()),
            editable: false,
            ..field("resume", "Resume", "file")
        },
        ReviewField {
            file_name: Some("portfolio.pdf".into()),
            required: false,
            editable: false,
            removable: Some(true),
            ..field("portfolio", "Portfolio", "file")
        },
        ReviewField {
            section: Some("Questions".into()),
            needs_answer: true,
            options: Some(vec![option("Yes", "1"), option("No", "0")]),
            ..field("weekends", "Can you work on weekends?", "radio")
        },
    ]
}

/// A job in Austin that nothing is wrong with.
pub fn invented_job(listing_id: &str) -> CatalogJobDetail {
    let yesterday = iso(Utc::now() - TimeDelta::days(1));
    CatalogJobDetail {
        listing_id: listing_id.into(),
        url: format!("https://jobs.example.com/{listing_id}"),
        title: "Backend Engineer".into(),
        company_name: "Harborlight".into(),
        company_domain: Some("harborlight.example.com".into()),
        job_type: JobType::MidLevel,
        workplace_type: WorkplaceType::Onsite,
        employment_type: Some(CatalogEmploymentType::FullTime),
        role_family: Some(RoleFamily::SoftwareEngineering),
        locations: vec!["Austin, TX".into()],
        cities: vec!["Austin".into()],
        states: vec!["TX".into()],
        countries: vec!["US".into()],
        posted_at: yesterday.clone(),
        created_at: yesterday.clone(),
        updated_at: yesterday,
        can_apply: true,
        description: Some(
            "<p>You will build the services our customers use every day.</p><ul><li>Go or Python</li></ul>".into(),
        ),
        ..Default::default()
    }
}

fn invented_jobs() -> Vec<CatalogJobDetail> {
    let at = |listing_id: &str, company: &str| CatalogJobDetail {
        company_name: company.into(),
        ..invented_job(listing_id)
    };
    vec![
        CatalogJobDetail {
            salary_min: Some(120_000.0),
            salary_max: Some(150_000.0),
            salary_currency: Some("USD".into()),
            salary_period: Some("yearly".into()),
            ..invented_job("job_austin")
        },
        CatalogJobDetail {
            locations: vec!["Berlin, Germany".into()],
            cities: vec!["Berlin".into()],
            states: vec!["BE".into()],
            countries: vec!["DE".into()],
            ..at("job_berlin", "Kiefernwerk")
        },
        CatalogJobDetail {
            title: "Senior Backend Engineer".into(),
            workplace_type: WorkplaceType::Remote,
            locations: vec!["Remote, United States".into()],
            cities: Vec::new(),
            states: Vec::new(),
            ..at("job_remote", "Paper Lantern")
        },
        CatalogJobDetail {
            title: "Data Analyst".into(),
            role_family: Some(RoleFamily::Data),
            ..at("job_data", "Northbeam Foods")
        },
        CatalogJobDetail {
            can_apply: false,
            ..at("job_closed_door", "Quarry & Sons")
        },
        CatalogJobDetail {
            posted_at: iso(Utc::now() - TimeDelta::days(20)),
            ..at("job_old", "Tidewater")
        },
    ]
}
