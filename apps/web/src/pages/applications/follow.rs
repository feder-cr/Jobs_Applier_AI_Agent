//! The person's applications as this tab knows them: read once, followed while something moves, and told by the open form
//! what the server does not know yet.
use super::said::{is_going, set_said, use_said};
use crate::data::applications::{Everything, my_applications};
use crate::data::me;
use crate::frame::Person;
use contract::{Application, ApplicationId, ApplicationStatus, Time};
use dioxus::core::Task;
use dioxus::fullstack::Loader;
use dioxus::prelude::*;
use rules::words::{Tone, plural, status_words};
use std::borrow::Cow;
use std::collections::HashMap;
use std::time::Duration;
use ui::device::Moment;
use ui::{Mark, News, tell_hawk, use_listening};

/// How long until the applications are read again: 3 seconds, then more slowly while nothing changes, up to a minute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace(u64);

impl Default for Pace {
    fn default() -> Self {
        Self(3000)
    }
}

impl Pace {
    pub fn next(&mut self) -> Duration {
        let now = self.0;
        self.0 = (now * 7 / 5).min(60_000);
        Duration::from_millis(now)
    }
}

/// What the open form knows of its application before the server says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Told {
    /// How many answers are still missing. The server counts what the company left open, not what was answered since.
    ToGo(usize),
    /// It was approved, and nobody knows yet whether that arrived.
    Checking,
    /// The yes to it was given. One that is on its way does not say whether its form is being filled in or is being sent.
    Approved,
}

/// The same with when the server moved the application last. Once it has moved again, its word is the newer one.
type Since = (Time, Told);

pub fn mark(tone: Tone) -> Mark {
    match tone {
        Tone::Waiting => Mark::Turn,
        Tone::Working => Mark::Work,
        Tone::Sent => Mark::Sent,
        Tone::Confirmed => Mark::Sure,
        Tone::Unsure => Mark::Maybe,
        Tone::Failed => Mark::Not,
    }
}

/// Where an application stands, in the words of its row. `is_going` when it was sent from this tab at some time.
fn stands(app: &Application, told: Option<&Since>, is_going: bool) -> (Cow<'static, str>, Mark) {
    let waits = matches!(
        app.status,
        ApplicationStatus::NeedsReview | ApplicationStatus::NeedsAnswers
    );
    let is_behind = |since: &Time| waits && *since == app.updated_at;
    match told {
        _ if is_going => ("Sending".into(), Mark::Work),
        Some((since, Told::Approved)) if is_behind(since) => ("Sending".into(), Mark::Work),
        Some((since, Told::Checking)) if is_behind(since) => ("Checking whether it went".into(), Mark::Work),
        Some((since, Told::ToGo(count))) if is_behind(since) => match i64::try_from(*count) {
            Ok(0) => ("Ready to send".into(), Mark::Turn),
            count => (
                format!("{} left", plural(count.unwrap_or(i64::MAX), "question")).into(),
                Mark::Turn,
            ),
        },
        _ => {
            let (words, tone) = status_words(app);
            (words, mark(tone))
        }
    }
}

/// What a person hears who does not see the list: which ones are no longer on their way.
fn news(before: &HashMap<String, ApplicationStatus>, now: &Everything) -> Vec<(String, News)> {
    let moved = now.all().filter(|app| {
        app.status != ApplicationStatus::Sending
            && before.get(app.application_id.as_str()) == Some(&ApplicationStatus::Sending)
    });
    let one = |app: &Application| {
        let is_good = app.status != ApplicationStatus::Failed && app.status != ApplicationStatus::NotConfirmed;
        let words = format!("{}: {}", name_of(app), status_words(app).0);
        (words, if is_good { News::Done } else { News::Nothing })
    };
    moved.map(one).collect()
}

/// "Baker at Crust"
pub fn name_of(app: &Application) -> String {
    let title = app.title.as_deref().unwrap_or("Application");
    match app.company.as_deref().filter(|company| !company.is_empty()) {
        Some(company) => format!("{title} at {company}"),
        None => title.to_owned(),
    }
}

/// The person's applications, for the list and for what is open beside it.
#[derive(Clone, Copy, PartialEq)]
pub struct Mine {
    list: Loader<Everything>,
    told: Signal<HashMap<String, Since>>,
    /// How often the person came back to this tab.
    returned: Signal<u32>,
    pub news: Signal<String>,
    /// Reads everything again, also when who asked for it is gone by then.
    pub refresh: Callback<()>,
}

impl Mine {
    pub fn list(&self) -> ReadableRef<'_, Loader<Everything>> {
        self.list.read()
    }

    pub fn find(self, id: &str) -> Option<Application> {
        self.list.read().find(id).cloned()
    }

    /// Something that differs whenever the server may have something new to say of this one.
    fn version(self, id: &str) -> (u32, Option<(ApplicationStatus, Time)>) {
        let found = self.find(id).map(|app| (app.status, app.updated_at));
        ((self.returned)(), found)
    }

    pub fn stands(self, app: &Application) -> (Cow<'static, str>, Mark) {
        let is_going = is_going(&app.application_id, app.status);
        stands(app, self.told.read().get(app.application_id.as_str()), is_going)
    }

    /// What was told of it last.
    pub fn told(self, app: &Application) -> Option<Told> {
        let told = self.told.try_peek().ok()?;
        told.get(app.application_id.as_str()).map(|(_, told)| *told)
    }

    /// None takes back what was told. Once the person has left the list as well, only the yes is remembered.
    pub fn tell(mut self, app: &Application, told: Option<Told>) {
        let is_yes = matches!(told, Some(Told::Approved | Told::Checking));
        if is_yes || app.status == ApplicationStatus::NeedsReview {
            set_said(&app.application_id, is_yes);
        }
        let id = app.application_id.as_str();
        let now = told.map(|told| (app.updated_at.clone(), told));
        if self.told.try_peek().map_or(true, |all| all.get(id) == now.as_ref()) {
            return;
        }
        let mut all = self.told.write();
        match now {
            Some(now) => all.insert(id.to_owned(), now),
            None => all.remove(id),
        };
    }

    /// Reads everything again, unless the person has left the list.
    pub fn look_again(self) {
        if self.told.try_peek().is_ok() {
            self.refresh.call(());
        }
    }

    /// The form that closes first, after this one.
    pub fn next_form(self, id: &str) -> Option<Application> {
        let is_next = |app: &&Application| {
            app.status == ApplicationStatus::NeedsReview
                && app.application_id.as_str() != id
                && self.stands(app).1 == Mark::Turn
        };
        self.list.read().waiting.iter().find(is_next).cloned()
    }

    fn is_moving(self) -> bool {
        let told = self.told.read();
        let decided = |app: &Application| {
            let told = told.get(app.application_id.as_str());
            told.is_some_and(|(since, told)| *since == app.updated_at && !matches!(told, Told::ToGo(_)))
        };
        let list = self.list.read();
        !list.sending.is_empty() || list.waiting.iter().any(decided)
    }
}

/// Calls `on` when the server may have something new to say of this one.
pub fn use_moves(mine: Mine, id: &ApplicationId, mut on: impl FnMut() + 'static) {
    let id = id.clone();
    let mut heard = use_signal(|| None);
    use_effect(move || {
        let version = mine.version(id.as_str());
        let had = heard.replace(Some(version.clone()));
        if had.is_some_and(|had| had != version) {
            on();
        }
    });
}

/// Keeps the list true while the page is open. It rests while nobody can see it, and looks at once when they come back.
pub fn use_mine(list: Loader<Everything>) -> Mine {
    use_said();
    let (mut list, mut asked) = (list, use_signal(|| 0));
    let Person(mut person) = use_context();
    let look = move || async move {
        asked += 1;
        let turn = *asked.peek();
        // Without an answer it stays as it is, and the next look tells.
        if let Ok(now) = my_applications().await
            && turn == *asked.peek()
        {
            list.set(now);
        }
    };
    let mine = Mine {
        list,
        told: use_signal(HashMap::new),
        returned: use_signal(|| 0),
        news: use_signal(String::new),
        // A decision changes how many are left, too.
        refresh: use_callback(move |()| {
            spawn(async move {
                look().await;
                if let Ok(Some(now)) = me().await {
                    person.set(now);
                }
            });
        }),
    };
    let mut pace = use_signal(Pace::default);
    let mut is_seen = use_signal(|| true);
    let mut round = use_signal(|| 0_u32);
    let mut timer = use_signal(|| None::<Task>);

    let is_moving = use_memo(move || mine.is_moving());
    use_effect(move || {
        _ = round();
        if let Some(timer) = timer.take() {
            timer.cancel();
        }
        if !is_moving() || !is_seen() {
            return;
        }
        let wait = pace.write().next();
        timer.set(Some(spawn(async move {
            dioxus_timers::sleep(wait).await;
            // Not cancelled by the next round, which begins when the list is there.
            timer.set(None);
            look().await;
            round += 1;
        })));
    });

    let mut before = use_signal(HashMap::new);
    let mut said = mine.news;
    use_effect(move || {
        let list = list.read();
        let now = list
            .all()
            .map(|app| (app.application_id.to_string(), app.status))
            .collect();
        if *before.peek() != now {
            pace.set(Pace::default());
            round += 1;
            let news = news(&before.peek(), &list);
            before.set(now);
            for (words, does) in news {
                tell_hawk(does);
                said.set(words);
            }
        }
        // The side says the same number at the same moment.
        let waiting = u32::try_from(list.counts.waiting).unwrap_or(0);
        if person.peek().waiting != waiting {
            person.write().waiting = waiting;
        }
    });

    let mut returned = mine.returned;
    let hear = use_callback(move |moment| {
        match moment {
            Moment::Hidden => is_seen.set(false),
            Moment::Seen | Moment::Online => {
                pace.set(Pace::default());
                is_seen.set(true);
                returned += 1;
                spawn(look());
            }
            Moment::Leaving => {}
        }
        true
    });
    use_listening(move |device| device.on_moment(hear));
    mine
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::applications::tests::{app, everything};
    use contract::Failure;

    #[test]
    fn it_is_asked_less_and_less_often_but_once_a_minute() {
        let mut pace = Pace::default();
        let waits: Vec<_> = (0..12).map(|_| pace.next().as_millis()).collect();
        assert_eq!(waits[..4], [3000, 4200, 5880, 8232]);
        assert_eq!(waits[10..], [60_000, 60_000]);
    }

    #[test]
    fn a_row_says_what_this_tab_knows_until_the_server_knows_more() {
        let at = "2026-12-23T08:00:00.000Z";
        let waiting = Application {
            question_count: 2,
            ..app("app_1", ApplicationStatus::NeedsReview, at)
        };
        let since = |told| (Time::new(at), told);
        let words = |app: &Application, told| stands(app, Some(&since(told)), false).0.into_owned();
        assert_eq!(stands(&waiting, None, false).0, "2 questions left");
        assert_eq!(words(&waiting, Told::ToGo(1)), "1 question left");
        assert_eq!(words(&waiting, Told::ToGo(0)), "Ready to send");
        assert_eq!(words(&waiting, Told::Checking), "Checking whether it went");
        assert_eq!(words(&waiting, Told::Approved), "Sending");

        let sending = app("app_1", ApplicationStatus::Sending, "2026-12-23T08:01:00.000Z");
        assert_eq!(stands(&sending, None, false).0, "Filling in the form");
        assert_eq!(stands(&sending, None, true).0, "Sending");
        assert_eq!(
            stands(&sending, Some(&since(Told::Checking)), true).0,
            "Sending",
            "so it did go"
        );
        // It came back with another form, and what was told is of the one before.
        let again = Application {
            updated_at: Time::new("2026-12-23T08:02:00.000Z"),
            ..waiting
        };
        for told in [Told::Approved, Told::Checking, Told::ToGo(0)] {
            assert_eq!(words(&again, told), "2 questions left");
        }
        let sent = app("app_1", ApplicationStatus::Sent, at);
        assert_eq!(
            stands(&sent, Some(&since(Told::Approved)), false),
            ("Sent".into(), Mark::Sent)
        );
    }

    #[test]
    fn it_is_told_what_became_of_one_that_was_on_its_way() {
        let at = "2026-12-23T08:00:00.000Z";
        let before = HashMap::from([
            ("gone".to_owned(), ApplicationStatus::Sending),
            ("closed".to_owned(), ApplicationStatus::Sending),
            ("still".to_owned(), ApplicationStatus::Sending),
            ("old".to_owned(), ApplicationStatus::Sent),
        ]);
        let closed = Application {
            failure: Some(Failure {
                reason: "job_closed".into(),
                message: "The job is closed.".into(),
                can_retry: false,
            }),
            ..app("closed", ApplicationStatus::Failed, at)
        };
        let now = everything(vec![
            app("gone", ApplicationStatus::Sent, at),
            closed,
            app("still", ApplicationStatus::Sending, at),
            app("old", ApplicationStatus::Sent, at),
            app("new", ApplicationStatus::Sent, at),
        ]);
        let told = news(&before, &now);
        assert_eq!(
            told,
            [
                ("Baker at Crust: Sent".to_owned(), News::Done),
                ("Baker at Crust: Job closed".to_owned(), News::Nothing),
            ]
        );
    }
}
