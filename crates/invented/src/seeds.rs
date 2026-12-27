//! Everything Ada has done in nine days: an application in every state.

use crate::applications::{Kept, NOT_SENT, Next};
use crate::forms::{Form, Shape};
use crate::person::State;
use chrono::TimeDelta;
use contract::{ApplicationStatus, Choice, Question, QuestionKind};

fn weekends() -> Vec<Question> {
    let question = |id: &str, label: &str, kind| Question {
        question_id: id.into(),
        label: label.into(),
        kind,
        choices: None,
        context: None,
    };
    let levels = ["Not at all", "Basic", "Working level", "Fluent"].map(|label| Choice {
        label: label.into(),
        value: label.to_lowercase(),
    });
    vec![
        Question {
            context: Some("Two weekends in a quarter, with days off in return.".into()),
            ..question("weekends", "Are you available to work weekends?", QuestionKind::YesNo)
        },
        Question {
            choices: Some(levels.into()),
            ..question("german", "How well do you speak German?", QuestionKind::Choice)
        },
        question(
            "project",
            "Tell us about something you built that you still use.",
            QuestionKind::Text,
        ),
    ]
}

impl State {
    /// Everything Ada has done in nine days.
    pub(crate) fn seed(&mut self) {
        let now = self.now;
        let (minutes, hours, days) = (TimeDelta::minutes, TimeDelta::hours, TimeDelta::days);
        let review = |kept: &mut Kept, open, left: TimeDelta, form| {
            kept.app.status = ApplicationStatus::NeedsReview;
            kept.app.question_count = open;
            kept.app.review_expires_at = Some((now + left).into());
            kept.form = form;
        };
        let form = |shape, complete| Form {
            shape,
            complete,
            ..Form::default()
        };
        self.add(1, minutes(36), |kept| {
            let drafts = Form {
                drafts: true,
                ..Form::default()
            };
            review(kept, 2, hours(24 * 7) - minutes(144), drafts);
        });
        self.add(4, hours(3), |kept| {
            review(kept, 3, days(6) + minutes(576), form(Shape::Consent, false));
        });
        self.add(6, hours(148), |kept| {
            review(kept, 0, hours(20), form(Shape::Short, true))
        });
        self.add(7, hours(2), |kept| {
            kept.app.status = ApplicationStatus::NeedsAnswers;
            kept.app.question_count = 3;
            kept.app.review = false;
            kept.questions = weekends();
        });
        self.add(5, minutes(3), |kept| {
            kept.next = Some((now + TimeDelta::seconds(25), Next::Ready))
        });
        self.add(12, TimeDelta::seconds(72), |kept| {
            kept.app.review = false;
            kept.next = Some((now + TimeDelta::seconds(40), Next::Sent));
        });
        for (listing, ago, confirmed, shape) in [
            (9, 28, true, Shape::Consent),
            (19, 122, true, Shape::Long),
            (13, 80, false, Shape::Short),
        ] {
            self.add(listing, hours(ago), |kept| {
                let updated_at = kept.app.updated_at.clone();
                kept.sent(now - hours(ago - 1));
                kept.app.updated_at = updated_at;
                kept.app.confirmed = Some(confirmed);
                kept.form = form(shape, true);
            });
        }
        self.add(20, hours(50), |kept| {
            kept.change(now - hours(49), |app| app.status = ApplicationStatus::NotConfirmed);
        });
        let stopped = "The company’s site stopped answering while the form was being sent.";
        let closed = "The company closed this job before the application was sent.";
        for (listing, ago, reason, message, can_retry) in [
            (16, 52, "site_unavailable", stopped, true),
            (11, 75, "job_closed", closed, false),
            (21, 100, "review_rejected", NOT_SENT, false),
        ] {
            self.add(listing, hours(ago), |kept| {
                kept.fail(now - hours(ago - 1), reason, message, can_retry);
            });
        }
    }

    fn add(&mut self, listing: usize, ago: TimeDelta, change: impl FnOnce(&mut Kept)) {
        let mut kept = self.fresh(listing, self.now - ago);
        kept.app.updated_at = (self.now - ago + TimeDelta::seconds(40)).into();
        change(&mut kept);
        if kept.app.status == ApplicationStatus::Sent {
            kept.sent_form = Some(self.form(&kept));
        }
        self.mine.push(kept);
    }
}
