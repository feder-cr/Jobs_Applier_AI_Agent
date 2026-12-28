//! One job: beside the list, or over it on a phone. What is known from its row is there at once, and its text follows.
use super::words::{Block, blocks, state_words};
use crate::pages::ai::work::{Ai, AiTrouble, Going};
use crate::pages::applications::is_going;
use crate::when::Now;
use contract::{
    AiTaskInput, AiTaskKind, ApiError, ApplicationId, ApplicationStatus, Job, JobDetail, JobMatch, ListingId, Score,
    TailoredState, Workplace,
};
use dioxus::prelude::*;
use rules::links::encoded;
use rules::words::{Tone, where_words};
use ui::{Back, Button, ButtonLink, Fact, Fit, FitMark, Go, Look, Mark, PaneHead, Sign, Size, State, Trouble};

pub const fn mark(tone: Tone) -> Mark {
    match tone {
        Tone::Waiting => Mark::Turn,
        Tone::Working => Mark::Work,
        Tone::Sent => Mark::Sent,
        Tone::Confirmed => Mark::Sure,
        Tone::Unsure => Mark::Maybe,
        Tone::Failed => Mark::Not,
    }
}

/// Where the job is, and how one works there, each with its sign.
pub fn place_facts(job: &Job) -> Vec<Fact> {
    let (place, way) = where_words(job);
    let sign = job.workplace.map_or(Sign::Place, |way| match way {
        Workplace::Remote => Sign::Remote,
        Workplace::Hybrid => Sign::Hybrid,
        Workplace::Onsite => Sign::Onsite,
    });
    let facts = [(Sign::Place, place), (sign, way.to_owned())];
    facts.into_iter().filter(|(_, words)| !words.is_empty()).collect()
}

/// All there is to say in one line. A row names the first place, and here there is room for each.
fn facts(job: &Job, now: Now) -> Vec<Fact> {
    let mut facts = place_facts(job);
    if let ([_, _, ..], Some((Sign::Place, places))) = (job.locations.as_slice(), facts.first_mut()) {
        *places = job.locations.join("; ");
    }
    let rest = [
        (Sign::Jobs, job.employment.clone()),
        (Sign::Pay, job.salary.clone()),
        (Sign::When, job.posted_at.as_ref().map(|at| now.ago(at))),
    ];
    let rest = rest.into_iter().filter_map(|(sign, words)| Some((sign, words?)));
    facts.extend(rest.filter(|(_, words)| !words.is_empty()));
    facts
}

/// What can be done with an application that is there: "Read the form".
pub fn next_step(status: ApplicationStatus, id: &str) -> (&'static str, String) {
    match status {
        ApplicationStatus::NeedsReview => ("Read the form", format!("/applications/{id}/review")),
        ApplicationStatus::NeedsAnswers => ("Answer them", format!("/applications/{id}")),
        _ => ("Open the application", format!("/applications/{id}")),
    }
}

#[component]
pub fn OpenJob(
    job: Job,
    /// None until it was read.
    detail: Option<Result<JobDetail, ApiError>>,
    now: Now,
    /// The address says so. On a phone it lies over the list then.
    is_open: bool,
    /// The list, for the way back on a phone.
    #[props(into)]
    back: NavigationTarget,
    /// Some are picked, so the yellow button is the one under the list.
    any_picked: bool,
    /// Someone who is not signed in has no AI here, and no resume to tailor.
    is_visitor: bool,
    ai: Option<Ai>,
    no_resume: bool,
    onprepare: EventHandler<()>,
    /// Reads it once more.
    onagain: EventHandler<()>,
) -> Element {
    let look = if any_picked { Look::Plain } else { Look::Main };
    let tailored = detail.as_ref().and_then(|detail| detail.as_ref().ok()?.tailored_resume);
    let applied = job.application.as_ref();
    let waits = applied.is_none_or(|application| application.status == ApplicationStatus::NeedsReview);
    // Compared with all of its text it is known better than from its line in the list.
    let read = detail.as_ref().and_then(|detail| detail.as_ref().ok()?.job.fit.clone());
    let by_rules = read.or_else(|| job.fit.clone());
    rsx! {
        article { class: if is_open { "pane is-open" } else { "pane" }, "aria-labelledby": "job-title",
            Back { to: back, "Jobs" }
            div { class: "pane-in",
                PaneHead {
                    id: "job-title",
                    title: job.title.clone(),
                    company: job.company.clone(),
                    logo: job.logo.clone(),
                    go: rsx! { Go { to: job.url.clone(), out: true, "Company’s page" } },
                    facts: facts(&job, now),
                }
                div { class: "do",
                    if let Some(application) = applied {
                        Applied { look, status: application.status, id: application.application_id.clone() }
                    } else {
                        Button { look, size: Size::Big, onclick: move |_| onprepare.call(()),
                            if any_picked { "Prepare only this" } else { "Prepare application" }
                        }
                        if tailored.is_none() && !is_visitor {
                            TailorButton { listing: job.listing_id.clone(), ai, is_known: detail.is_some() }
                        }
                        p { class: "do-note", "Nothing is sent before your yes." }
                    }
                }
                if !is_visitor {
                    Tailored { listing: job.listing_id.clone(), state: tailored, waits, ai, no_resume }
                }
                Why { by_ai: job.score.clone(), by_rules }
                div { class: "prose",
                    match &detail {
                        None => rsx! { p { class: "soft", role: "status", "Reading the job" } },
                        Some(Err(refusal)) => rsx! {
                            Trouble { words: refusal.message.clone() }
                            Button { onclick: move |_| onagain.call(()), "Try again" }
                        },
                        Some(Ok(JobDetail { description: None, .. })) => rsx! {
                            p { class: "soft", "The company gave no text for this job here. Its own page has more." }
                        },
                        Some(Ok(JobDetail { description: Some(text), .. })) => rsx! { Prose { text: text.clone() } },
                    }
                }
            }
        }
    }
}

/// How well a job fits, why, and who says so. The window on "How it works" shows it too.
#[component]
pub fn Why(by_ai: Option<Score>, by_rules: Option<JobMatch>) -> Element {
    let (value, reason, skills, by) = match (by_ai, by_rules) {
        (None, None) => return rsx! {},
        (Some(Score { value, reason }), _) => (value, reason, vec![], "Judged by your AI, from your resume."),
        (
            None,
            Some(JobMatch {
                value,
                reason,
                has,
                lacks,
            }),
        ) => {
            let mut skills = vec![("In your resume", has), ("Not in your resume", lacks)];
            skills.retain(|(_, skills)| !skills.is_empty());
            (value, reason, skills, "Compared by plain rules, no AI.")
        }
    };
    let fit = Fit::of(value);
    rsx! {
        section { class: "why",
            h3 {
                FitMark { fit }
                {fit.words()}
            }
            p { class: "why-says", "{reason}" }
            if !skills.is_empty() {
                dl { class: "skills",
                    for (name , skills) in skills {
                        div { key: "{name}",
                            dt { "{name}" }
                            dd { {skills.join(", ")} }
                        }
                    }
                }
            }
            p { class: "by", {by} }
        }
    }
}

#[component]
fn Applied(look: Look, status: ApplicationStatus, id: ApplicationId) -> Element {
    let (words, tone) = state_words(status, is_going(&id, status));
    let (does, to) = next_step(status, id.as_str());
    let look = if tone == Tone::Waiting { look } else { Look::Plain };
    rsx! {
        ButtonLink { to, look, size: Size::Big, "{does}" }
        p { class: "do-note",
            State { mark: mark(tone), "{words}" }
        }
    }
}

fn is_for(asked: &AiTaskInput, listing: &ListingId) -> bool {
    matches!(asked, AiTaskInput::TailorResume { listing_id } if listing_id == listing)
}

#[component]
fn TailorButton(
    listing: ListingId,
    ai: Option<Ai>,
    /// Until the job was read, nobody knows whether there is a resume for it.
    is_known: bool,
) -> Element {
    let Some(ai) = ai.filter(|ai| ai.plan().is_some()) else {
        return rsx! { ButtonLink { to: "/ai", size: Size::Big, "Tailor resume" } };
    };
    // It does one resume at a time.
    let busy = ai.is_busy(AiTaskKind::TailorResume).then_some("Tailoring");
    rsx! {
        Button {
            size: Size::Big,
            busy,
            disabled: !is_known,
            onclick: move |_| ai.start([AiTaskInput::TailorResume { listing_id: listing.clone() }]),
            "Tailor resume"
        }
    }
}

/// The resume their AI made for this job, or how far it is.
#[component]
fn Tailored(
    listing: ListingId,
    state: Option<TailoredState>,
    /// The application has not gone, so a yes still counts.
    waits: bool,
    ai: Option<Ai>,
    no_resume: bool,
) -> Element {
    let read = format!("/resume/for/{}", encoded(listing.as_str()));
    let going = ai.and_then(|ai| ai.going(|asked| is_for(asked, &listing)));
    if let (None, Some(Going::Failed(words))) = (state, &going) {
        return rsx! {
            div { class: "why", AiTrouble { words: words.clone(), no_resume } }
        };
    }
    let (mark, says, link) = match state {
        None if going == Some(Going::Working) => (
            Some(Mark::Work),
            "Your AI fits your resume to this job. You can go on meanwhile.",
            None,
        ),
        Some(TailoredState::Approved) => (
            Some(Mark::Sent),
            "The resume you approved for this job goes with the application.",
            Some("Open it"),
        ),
        Some(TailoredState::Proposed) => (
            waits.then_some(Mark::Turn),
            "Your AI made a resume for this job. It goes along only once you approve it.",
            Some("Read it"),
        ),
        None => return rsx! { div { role: "status" } },
    };
    rsx! {
        div { class: "why made", role: "status",
            if let Some(mark) = mark {
                State { mark, "" }
            }
            p {
                "{says} "
                if let Some(link) = link {
                    Link { class: "link", to: read, "{link}" }
                }
            }
        }
    }
}

/// Plain text of a company, set to be read.
#[component]
fn Prose(text: String) -> Element {
    rsx! {
        for (at , block) in blocks(&text).into_iter().enumerate() {
            match block {
                Block::Title(words) => rsx! { h3 { key: "{at}", "{words}" } },
                Block::List(lines) => rsx! {
                    ul { key: "{at}",
                        for (line , words) in lines.into_iter().enumerate() {
                            li { key: "{line}", "{words}" }
                        }
                    }
                },
                Block::Text(lines) => rsx! {
                    p { key: "{at}",
                        for (line , words) in lines.into_iter().enumerate() {
                            if line > 0 {
                                br {}
                            }
                            "{words}"
                        }
                    }
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_application_says_what_comes_next_in_it() {
        let next = |status| next_step(status, "app_1");
        assert_eq!(
            next(ApplicationStatus::NeedsReview),
            ("Read the form", "/applications/app_1/review".into())
        );
        assert_eq!(
            next(ApplicationStatus::NeedsAnswers),
            ("Answer them", "/applications/app_1".into())
        );
        for status in [
            ApplicationStatus::Sending,
            ApplicationStatus::Sent,
            ApplicationStatus::NotConfirmed,
            ApplicationStatus::Failed,
        ] {
            assert_eq!(next(status).0, "Open the application");
        }
    }
}
