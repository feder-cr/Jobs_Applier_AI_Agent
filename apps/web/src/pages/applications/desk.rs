//! A form on the desk: what is read, what was answered, and what can be done with it. Nothing leaves here without the
//! person's yes to exactly what they see, one yes is taken once, and one that got no answer is never sent again from here.
use super::after::Phase;
use super::decide::{AfterYes, CHECKS, Found, after_yes, carried, found, joined};
use super::follow::{Mine, Told, name_of};
use super::pen::{Pen, use_pen};
use super::sheet::Reading;
use crate::data::applications::{Form, application, approve, form, reject};
use crate::data::to_its_end;
use contract::{
    ApiError, Application, ApplicationId, ApplicationStatus, FieldId, Review as Filled, ReviewDraftInput,
    ReviewRejectInput,
};
use dioxus::prelude::*;
use rules::review_form::{Edits, edit_list, edits_from, what_changed};
use std::time::Duration;
use ui::{Act, Flight, say, use_act, use_flight};

#[derive(Clone, Copy, PartialEq)]
pub struct Desk {
    pub mine: Mine,
    pub review: Signal<Filled>,
    pub pen: Pen,
    /// The answers as the server had them last, as far as this page knows.
    pub known: Signal<Edits>,
    pub phase: Signal<Phase>,
    /// How often something was put on the desk that the person did not write or read here.
    pub laid: Signal<u32>,
    /// What the company asks since it changed its form under the eyes of the person.
    pub added: Signal<Option<Vec<(FieldId, String)>>>,
    pub yes: Act,
    pub no: Act,
    pub flight: Flight,
}

/// `first` is the form the page began with. It stays under the hands of the person, whatever is read later.
pub fn use_desk(first: Filled, reading: Reading) -> Desk {
    let edits = edits_from(first.edits.clone());
    let known = use_signal(|| edits.clone());
    let review = use_signal(|| first);
    let fields = use_hook(|| ReadSignal::new(review.map(|review| &review.fields)));
    Desk {
        mine: use_context(),
        review,
        pen: use_pen(fields, || edits, reading),
        known,
        phase: use_signal(|| Phase::Reading),
        laid: use_signal(|| 0),
        added: use_signal(|| None),
        yes: use_act(),
        no: use_act(),
        flight: use_flight(),
    }
}

impl Desk {
    fn id(self) -> ApplicationId {
        self.review.peek().application.application_id.clone()
    }

    /// Whether the form lies there and nothing is being decided about it.
    fn is_at_rest(self) -> bool {
        *self.phase.peek() == Phase::Reading && !self.yes.is_busy() && !self.no.is_busy()
    }

    /// Exactly what is on the screen, as it is saved and sent.
    pub fn on_screen(self) -> ReviewDraftInput {
        let review = self.review.read();
        ReviewDraftInput {
            review_id: review.review_id.clone(),
            edits: edit_list(&review.fields, &self.pen.edits.read()),
        }
    }

    /// Lays a form that was read again on the desk, with the answers to the questions that are still the same. What is new
    /// in another version is said on top.
    fn lay(self, now: Filled) {
        let answers = carried(&self.review.peek().fields, &self.pen.edits.peek(), &now);
        self.lay_with(answers, now);
    }

    fn lay_with(mut self, answers: Edits, now: Filled) {
        let before = self.review.peek().clone();
        if before.review_id != now.review_id {
            let new = what_changed(&before.fields, &now.fields).added.into_iter();
            let new = new.map(|field| (field.field_id.clone(), field.label.clone())).collect();
            self.added.set(Some(new));
            self.pen.reading.write().problems.clear();
            self.pen.here.set(None);
            self.pen.to_focus.set(Some("#changed".into()));
        }
        self.known.set(edits_from(now.edits.clone()));
        self.review.set(now);
        self.pen.edits.set(answers);
        self.laid += 1;
        self.phase.set(Phase::Reading);
    }

    /// Whether it was decided, here or elsewhere, and then the page says so.
    async fn is_decided(mut self) -> bool {
        let Ok(Some(now)) = application(self.id()).await else {
            return false;
        };
        let now = now.application;
        let is_decided = found(Some(now.status)) != Found::Waits;
        if is_decided {
            if now.status == ApplicationStatus::Sending {
                self.mine.tell(&now, Some(Told::Approved));
            }
            self.phase.set(Phase::of(now));
            self.mine.refresh.call(());
        }
        is_decided
    }

    /// False when nobody answers.
    async fn read_again(self) -> bool {
        match form(self.id()).await {
            Ok(Some(Form { review: Some(now), .. })) => {
                self.lay(now);
                true
            }
            _ => self.is_decided().await,
        }
    }

    /// The person's yes. Whoever calls this has made sure that the form is ready and was so for a moment.
    pub async fn send(mut self) {
        if !self.is_at_rest() {
            return;
        }
        self.pen.trouble.set(None);
        let app = self.review.peek().application.clone();
        let sending = to_its_end(self.ask_to_send(app, self.on_screen()));
        match after_yes(self.yes.run(sending).await) {
            AfterYes::Sent => {
                self.phase.set(Phase::Leaving);
                self.flight.carry_off(64).await;
                self.phase.set(Phase::Sent);
            }
            AfterYes::ReadAgain => {
                if !self.read_again().await {
                    let words = "The company changed its form, and nothing was sent. Reload the page to read it.";
                    self.pen.trouble.set(Some(words.into()));
                }
            }
            AfterYes::Fix { words, problems } => {
                self.pen.trouble.set(Some(words));
                self.pen.point(problems);
            }
            AfterYes::Look(words) => {
                if !self.is_decided().await {
                    self.pen.trouble.set(Some(words));
                }
            }
            AfterYes::Check => self.check().await,
            AfterYes::Say(words) => self.pen.trouble.set(Some(words)),
        }
    }

    /// Whoever leaves before the answer finds what came of it in the list. A refusal, which the form would have said, is
    /// said at the foot of the page they are on.
    async fn ask_to_send(
        self,
        app: Application,
        shown: ReviewDraftInput,
    ) -> Result<Result<Application, ApiError>, ApiError> {
        let before = self.mine.told(&app);
        self.mine.tell(&app, Some(Told::Approved));
        let answer = approve(app.application_id.clone(), shown).await.map_err(ApiError::from);
        match (after_yes(answer.clone()), &answer) {
            (AfterYes::Sent, _) => self.mine.look_again(),
            (AfterYes::Check, _) => self.mine.tell(&app, Some(Told::Checking)),
            (_, Ok(Err(refusal)) | Err(refusal)) => {
                self.mine.tell(&app, before);
                self.say_if_left(&app, refusal);
            }
            _ => {}
        }
        answer
    }

    fn say_if_left(self, app: &Application, refusal: &ApiError) {
        if self.phase.try_peek().is_err() {
            say(format!("{}: {}", name_of(app), refusal.message));
        }
    }

    /// Nobody knows whether it went. It is looked at until somebody does.
    async fn check(mut self) {
        let app = self.review.peek().application.clone();
        self.phase.set(Phase::Checking);
        self.mine.tell(&app, Some(Told::Checking));
        let mut looks = 0;
        loop {
            dioxus_timers::sleep(Duration::from_secs(CHECKS[looks.min(CHECKS.len() - 1)])).await;
            looks += 1;
            let now = application(self.id()).await.ok().flatten();
            match found(now.map(|now| now.application.status)) {
                Found::Sent => {
                    self.mine.tell(&app, Some(Told::Approved));
                    self.mine.refresh.call(());
                    return self.phase.set(Phase::Sent);
                }
                Found::Other => {
                    self.mine.tell(&app, None);
                    self.mine.refresh.call(());
                    _ = navigator().replace(format!("/applications/{}", app.application_id));
                    return;
                }
                Found::Waits if looks >= CHECKS.len() && self.read_again().await => break,
                Found::Waits | Found::Nothing => {}
            }
        }
        if *self.phase.peek() == Phase::Reading {
            self.mine.tell(&app, None);
            let words =
                "The form still waits for you, so it does not look sent. You can send it again. It cannot go twice.";
            self.pen.trouble.set(Some(words.into()));
            // What had the focus went with the page between.
            self.pen.to_focus.set(Some("#form-title".into()));
        }
    }

    /// The person's no.
    pub async fn reject(mut self) {
        if !self.is_at_rest() {
            return;
        }
        let input = ReviewRejectInput {
            review_id: self.review.peek().review_id.clone(),
        };
        let app = self.review.peek().application.clone();
        let rejecting = to_its_end(async move {
            let answer = reject(app.application_id.clone(), input).await.map_err(ApiError::from);
            match &answer {
                Ok(_) => self.mine.look_again(),
                Err(refusal) => self.say_if_left(&app, refusal),
            }
            answer
        });
        match self.no.run(rejecting).await {
            Ok(_) => self.phase.set(Phase::Rejected),
            Err(refusal) => {
                let is_said = if refusal.code == "form_changed" {
                    self.read_again().await
                } else {
                    self.is_decided().await
                };
                if !is_said {
                    self.pen.trouble.set(Some(refusal.message));
                }
            }
        }
    }

    /// Somebody may have decided or answered on their phone or in another tab. What was written here since the last save
    /// stays, and so does what was written and saved while this was on its way: both are newer than what comes back.
    pub async fn catch_up(mut self) {
        if !self.is_at_rest() {
            return;
        }
        let known = self.known.peek().clone();
        let Ok(Some(read)) = form(self.id()).await else { return };
        if !self.is_at_rest() {
            return;
        }
        let Some(now) = read.review else {
            self.is_decided().await;
            return;
        };
        let here = self.pen.edits.peek().clone();
        let there = edits_from(now.edits.clone());
        if now.review_id != self.review.peek().review_id {
            // Nothing was written here, so what the server carried over is all there is.
            return if here == known {
                self.lay_with(there, now)
            } else {
                self.lay(now)
            };
        }
        let all = joined(&known, &here, &there);
        // Something that was saved on the way is newer than this.
        if *self.known.peek() == known {
            self.known.set(there);
        }
        if all != here {
            self.pen.edits.set(all);
            self.laid += 1;
        }
    }

    /// Puts what their AI proposes beside the questions, and leaves alone what the person is writing.
    pub fn propose(mut self, now: Filled) {
        for field in &mut self.review.write().fields {
            let same = now.fields.iter().find(|one| one.field_id == field.field_id);
            if let Some(draft) = same.and_then(|one| one.draft.clone()) {
                field.draft = Some(draft);
            }
        }
    }
}
