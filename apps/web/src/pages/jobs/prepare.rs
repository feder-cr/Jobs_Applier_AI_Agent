//! The question before anything is prepared: which jobs, what it costs, and whether each form is shown before it goes.
//! Then what came of it.
use super::open::mark;
use super::words::state_words;
use super::yes::{Outcome, Requests, blind_words, button, job_of, new_request, review_words, too_many};
use crate::data::jobs::apply;
use crate::data::to_its_end;
use crate::pages::applications::set_said;
use contract::{
    ApiError, ApplicationsLeft, Applied, ApplyInput, ApplyResult, Job, ListingId, MAX_JOBS_PER_APPLY, MissingPart,
    WhichJob,
};
use dioxus::prelude::*;
use rules::words::{place_words, plural};
use std::cell::RefCell;
use std::rc::Rc;
use ui::{
    Button, ButtonLink, CompanyLogo, Cross, Dialog, Look, News, Size, State, Switch, Trouble, say, tell_hawk, use_act,
    use_device,
};

/// Asked anew each time, so that whoever wanted one form unread once sees the next one first.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// Everything it was opened with, for the names of what came of it.
    all: Vec<Job>,
    /// What is still to be sent.
    jobs: Vec<Job>,
    review: bool,
    outcome: Option<Outcome>,
    trouble: Option<ApiError>,
}

impl Question {
    pub fn about(jobs: Vec<Job>) -> Self {
        Self {
            all: jobs.clone(),
            jobs,
            review: true,
            outcome: None,
            trouble: None,
        }
    }

    /// The one job it is about. None for several.
    pub fn only_job(&self) -> Option<ListingId> {
        match &self.all[..] {
            [job] => Some(job.listing_id.clone()),
            _ => None,
        }
    }

    /// The question that these were asked in, if it is still open. An answer can come late, and then another may be.
    fn on<'a>(now: &'a mut Option<Self>, all: &[Job]) -> Option<&'a mut Self> {
        now.as_mut().filter(|now| now.all == all)
    }
}

fn ids(jobs: &[Job]) -> Vec<ListingId> {
    jobs.iter().map(|job| job.listing_id.clone()).collect()
}

#[component]
pub fn Prepare(
    /// None while nothing is asked.
    question: Signal<Option<Question>>,
    missing: Vec<MissingPart>,
    /// The work and education in their resume, once.
    to_check: bool,
    /// Where that is set up, and back to this question.
    setup: String,
    /// None when nobody knows. Then the server says it.
    left: Option<ApplicationsLeft>,
    packs_on_sale: bool,
    /// This job is not to be prepared after all.
    onleave: EventHandler<ListingId>,
    /// After each answer.
    oncame: EventHandler<ApplyResult>,
) -> Element {
    let act = use_act();
    let requests = use_hook(|| Rc::new(RefCell::new(Requests::default())));
    let send = use_callback(move |(jobs, review): (Vec<ListingId>, bool)| {
        if act.is_busy() || jobs.is_empty() {
            return;
        }
        let requests = requests.clone();
        let all = question.peek().as_ref().map(|now| now.all.clone()).unwrap_or_default();
        spawn(async move {
            let mut has_begun = false;
            for group in jobs.chunks(MAX_JOBS_PER_APPLY) {
                let request_id = requests.borrow_mut().id_for(review, group, new_request);
                let asked = ApplyInput {
                    request_id,
                    review: Some(review),
                    jobs: group
                        .iter()
                        .cloned()
                        .map(|listing_id| WhichJob::Listing { listing_id })
                        .collect(),
                };
                let answer = to_its_end(async { apply(asked).await.map_err(ApiError::from) });
                let answer = act.run(answer).await;
                let came = match answer {
                    Ok(came) => came,
                    Err(refusal) => {
                        match Question::on(&mut question.write(), &all) {
                            Some(question) => question.trouble = Some(refusal),
                            None => say(refusal.message),
                        }
                        return;
                    }
                };
                requests.borrow_mut().answered(review, group);
                let has_started = came.results.iter().any(|one| matches!(one, Applied::Started { .. }));
                if has_started && !has_begun {
                    has_begun = true;
                    tell_hawk(News::Done);
                }
                for one in &came.results {
                    // Without a review it goes out with the yes that was given here.
                    if let Applied::Started { application, .. } = one
                        && !application.review
                    {
                        set_said(&application.application_id, true);
                    }
                }
                oncame.call(came.clone());
                let mut outcome = Outcome::default();
                match Question::on(&mut question.write(), &all) {
                    Some(question) => {
                        question.trouble = None;
                        question.outcome.get_or_insert_default().take_in(came.results);
                    }
                    // It was closed before the answer came.
                    None => {
                        outcome.take_in(came.results);
                        say(outcome.title());
                    }
                }
            }
        });
    });
    // What had the focus before the question went with it when the answer took its place.
    let device = use_device();
    let mut was_answered = use_signal(|| false);
    use_effect(move || {
        let is_answered = question.read().as_ref().map(|now| now.outcome.is_some());
        if was_answered.replace(is_answered == Some(true)) && is_answered.is_none() {
            device.focus("#job-title");
        }
    });
    let mut close = move |()| question.set(None);
    let Some(now) = question() else {
        return rsx! { Dialog { id: "prepare", open: false, title: "", onclose: close, onsubmit: |()| {}, foot: rsx! {} } };
    };
    let busy = act.is_busy();
    if let Some(outcome) = now.outcome {
        return rsx! {
            Came { rest: outcome.rest(&now.jobs), outcome, jobs: now.all, trouble: now.trouble, busy, onclose: close,
                onsend: move |jobs| send.call((jobs, false)),
                onagain: move |jobs| send.call((jobs, now.review)),
                onskip: move |()| {
                    if let Some(now) = question.write().as_mut()
                        && let Some(outcome) = now.outcome.as_mut()
                    {
                        let blind = outcome.blind();
                        now.jobs.retain(|job| !blind.contains(&job.listing_id));
                        outcome.skip_blind();
                    }
                },
            }
        };
    }

    let (jobs, review) = (now.jobs, now.review);
    let count = jobs.len();
    let does = button(count, review);
    let too_many = left
        .as_ref()
        .and_then(|left| too_many(count, left.total, packs_on_sale));
    let first = super::words::first_words(&missing, to_check);
    let is_ready = first.is_none() && too_many.is_none();
    let asked = ids(&jobs);
    let not_now = rsx! {
        Button { look: Look::Bare, size: Size::Big, onclick: move |_| close(()), "Not now" }
    };
    let foot = if is_ready {
        rsx! {
            Button { look: Look::Main, size: Size::Big, submit: true, busy: busy.then_some(if review { "Preparing" } else { "Sending" }), "data-start": "true", "{does}" }
            {not_now}
            if let Some(left) = left {
                p { class: "soft", "Uses {count} of your {left.total}" }
            }
        }
    } else if first.is_some() {
        rsx! {
            ButtonLink { to: setup, look: Look::Main, size: Size::Big, "data-start": "true", "Finish setting up" }
            {not_now}
        }
    } else {
        rsx! {
            if packs_on_sale {
                ButtonLink { to: "/packs", look: Look::Main, size: Size::Big, "data-start": "true", "Get a pack" }
            }
            {not_now}
        }
    };
    rsx! {
        Dialog {
            id: "prepare",
            open: true,
            title: does.trim_end_matches(" now").to_owned(),
            onclose: close,
            onsubmit: move |()| {
                if is_ready {
                    send.call((asked.clone(), review));
                }
            },
            foot,
            ul { class: "takes",
                for job in &jobs {
                    li { key: "{job.listing_id}",
                        Named { job: job.clone() }
                        if count > 1 {
                            button {
                                class: "x",
                                r#type: "button",
                                "aria-label": "Take out {job.title} at {job.company}",
                                disabled: busy,
                                onclick: {
                                    let id = job.listing_id.clone();
                                    move |_| {
                                        if let Some(question) = question.write().as_mut() {
                                            question.jobs.retain(|job| job.listing_id != id);
                                        }
                                        onleave.call(id.clone());
                                    }
                                },
                                Cross {}
                            }
                        }
                    }
                }
            }
            if let Some((title, needs)) = first {
                div {
                    h3 { "{title}" }
                    p { "{needs}" }
                }
            } else if let Some((title, helps)) = too_many {
                div { role: "status",
                    h3 { "{title}" }
                    p { "{helps}" }
                }
            } else {
                Switch {
                    id: "prepare-shows",
                    checked: review,
                    onchange: move |on| {
                        if let Some(question) = question.write().as_mut() {
                            question.review = on;
                        }
                    },
                    says: if review { review_words(count).to_owned() } else { blind_words(count) },
                    "Show me every form before it goes"
                }
                if review {
                    p { class: "soft", "Some companies’ sites save a draft while you read. Nothing is submitted until you approve." }
                }
                if let Some(refusal) = now.trouble {
                    Refused { refusal }
                }
            }
        }
    }
}

/// The square, the title, and under it the company and the place, or what became of it.
#[component]
pub fn Named(job: Job, says: Option<String>) -> Element {
    let place = place_words(&job);
    rsx! {
        CompanyLogo { name: job.company.clone(), logo: job.logo.clone() }
        span {
            b { "{job.title}" }
            span { class: "soft",
                "{job.company}"
                if says.is_none() && !place.is_empty() {
                    ", {place}"
                }
            }
            if let Some(says) = says {
                span { class: "wrong", "{says}" }
            }
        }
    }
}

#[component]
fn Refused(refusal: ApiError) -> Element {
    rsx! {
        div {
            Trouble { words: refusal.message.clone() }
            if refusal.code == "no_applications_left" {
                Link { class: "link", to: "/packs", "See the packs" }
            }
        }
    }
}

#[component]
fn Came(
    outcome: Outcome,
    /// All that were asked about.
    jobs: Vec<Job>,
    /// Those that no answer came for: many jobs go in several requests, and one of them did not get through.
    rest: Vec<ListingId>,
    trouble: Option<ApiError>,
    busy: bool,
    onclose: EventHandler<()>,
    /// Without a review.
    onsend: EventHandler<Vec<ListingId>>,
    /// As the first time.
    onagain: EventHandler<Vec<ListingId>>,
    onskip: EventHandler<()>,
) -> Element {
    let (started, refused, blind) = (outcome.started(), outcome.refused(), outcome.blind());
    let blind_jobs: Vec<_> = jobs
        .iter()
        .filter(|job| blind.contains(&job.listing_id))
        .cloned()
        .collect();
    let line = |one: &Applied| {
        let job = job_of(one, &jobs).cloned();
        let says = match one {
            Applied::NotStarted { message, .. } => Some(message.clone()),
            Applied::Started { .. } => None,
        };
        let state = match one {
            Applied::Started { application, .. } => Some(state_words(application.status, !application.review)),
            Applied::NotStarted { .. } => None,
        };
        rsx! {
            if let Some(job) = job {
                li { key: "{job.listing_id}",
                    Named { job: job.clone(), says }
                    if let Some((words, tone)) = state {
                        State { mark: mark(tone), "{words}" }
                    }
                }
            }
        }
    };
    let count = blind.len();
    let foot = if count > 0 {
        rsx! {
            Button { look: Look::Main, size: Size::Big, submit: true, busy: busy.then_some("Sending"),
                if count == 1 { "Send it without review" } else { "Send these {count} without review" }
            }
            Button { look: Look::Bare, size: Size::Big, disabled: busy, onclick: move |_| onskip.call(()), "Skip" }
        }
    } else if !rest.is_empty() {
        rsx! {
            Button { look: Look::Main, size: Size::Big, submit: true, busy: busy.then_some("Starting"), "Try again" }
            Button { look: Look::Bare, size: Size::Big, onclick: move |_| onclose.call(()), "Keep looking" }
        }
    } else {
        rsx! {
            if !started.is_empty() {
                ButtonLink { to: "/applications", look: Look::Main, size: Size::Big, "Go to applications" }
            }
            Button { look: if started.is_empty() { Look::Plain } else { Look::Bare }, size: Size::Big, onclick: move |_| onclose.call(()), "Keep looking" }
        }
    };
    // Both go through the dialog, which takes no yes in the moment it is new: it stands where the question before it was.
    let unsaid = rest.clone();
    let yes = move |()| match (blind.is_empty(), unsaid.is_empty()) {
        (false, _) => onsend.call(blind.clone()),
        (true, false) => onagain.call(unsaid.clone()),
        (true, true) => {}
    };
    rsx! {
        Dialog { id: "prepare", open: true, title: outcome.title(), onclose, onsubmit: yes, foot,
            if !started.is_empty() {
                p { role: "status", {outcome.follow()} }
                ul { class: "takes",
                    for one in started.iter().copied() {
                        {line(one)}
                    }
                }
            }
            if !refused.is_empty() {
                div {
                    if started.is_empty() {
                        p { "Nothing was charged." }
                    } else {
                        h3 { "Not started, not charged" }
                    }
                    ul { class: "takes",
                        for one in refused.iter().copied() {
                            {line(one)}
                        }
                    }
                }
            }
            if count > 0 {
                div {
                    h3 { if count == 1 { "One form cannot be shown first" } else { "{count} forms cannot be shown first" } }
                    p {
                        if count == 1 { "This company’s form" } else { "These companies’ forms" }
                        " cannot be stopped before the end. You can send without reading, or skip."
                    }
                    ul { class: "takes",
                        for job in blind_jobs {
                            li { key: "{job.listing_id}", Named { job } }
                        }
                    }
                }
            }
            if let Some(refusal) = trouble {
                div {
                    if !rest.is_empty() {
                        h3 { "No answer yet for {plural(rest.len() as i64, \"application\")}" }
                    }
                    Refused { refusal }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_answer_that_comes_late_is_not_shown_in_another_question() {
        let job = |id: &str| -> Job {
            let job = json!({ "listingId": id, "title": "Baker", "company": "Northwind", "logo": null, "locations": [],
                "workplace": null, "employment": null, "salary": null, "postedAt": null, "url": "https://example.com",
                "application": null, "score": null });
            serde_json::from_value(job).expect("it is a job")
        };
        let (first, both) = (vec![job("a")], vec![job("a"), job("b")]);
        let mut now = Some(Question::about(both.clone()));
        assert!(Question::on(&mut now, &first).is_none());
        assert!(Question::on(&mut now, &both).is_some());
        assert!(Question::on(&mut None, &both).is_none());
    }
}
