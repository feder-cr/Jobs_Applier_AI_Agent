//! What their AI made of the resume for one job. The person takes each change or leaves it, and approves the whole.
use super::desk::{Side, TwoSides, use_sides};
use super::form::{ResumeForm, use_form};
use super::kept::{Choices, choices_left, on_one_line, place_for, with_words};
use super::paper::{Keep, Paper, Sheet, use_pages};
use super::words::{Marked, Yes, approve_words, changes_words, place_of, shown};
use crate::answer::Head;
use crate::data::resume::{ForJob, JobName, Version, approve_resume, delete_resume_for, resume_for};
use crate::pages::NotFound;
use crate::pages::ai::work::{AiTrouble, Going, use_ai_work, use_when_done};
use crate::route::Route;
use contract::{AiTaskInput, AiTaskKind, ApiError, ListingId, ResumeChange, ResumeDocument, TailoredState, Time};
use dioxus::prelude::*;
use resume::{change_key, changes_between, without_changes};
use rules::resume_form::{Editing, text_at, with_value};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::time::Duration;
use ui::device::{Keeping, Moment};
use ui::{
    Back, Button, ButtonLink, CompanyLogo, CopyButton, Dialog, Does, Empty, Look, Mark, Size, Square, State, TextArea,
    Trouble, all_saved, say, use_act, use_device, use_keys, use_listening,
};

static HINTS: [(&str, &str); 3] = [
    ("j k", "The next change, or the one before"),
    ("Space", "Take it or leave it"),
    ("a", "Approve"),
];

#[component]
pub fn ResumeForJob(listing: String) -> Element {
    rsx! {
        Head { title: "Resume for one job" }
        for listing in [listing] {
            ForOne { key: "{listing}", listing }
        }
    }
}

#[component]
fn ForOne(listing: String) -> Element {
    let asked = listing.clone();
    let mut found = use_loader(move || {
        let listing = asked.clone();
        async move {
            // It is made from their own resume, which may still be on its way.
            all_saved().await;
            resume_for(listing).await
        }
    })?;
    let Some(ForJob {
        who,
        version,
        job,
        has_resume,
    }) = found()
    else {
        return rsx! { NotFound { path: Vec::new() } };
    };
    let Some(version) = version else {
        return rsx! {
            NoneYet { listing, job, has_resume, onmade: move |made| found.set(Some(made)) }
        };
    };
    rsx! {
        for version in [version] {
            Made { key: "{version.made.created_at}", who: who.clone(), version, logo: job.as_ref().and_then(|job| job.logo.clone()) }
        }
    }
}

/// When to look again whether one is there: after 3 seconds, and then less and less often, up to a minute.
fn next_wait(wait: Duration) -> Duration {
    wait.mul_f32(1.4).min(Duration::from_secs(60))
}

const FIRST_WAIT: Duration = Duration::from_secs(3);

/// None is there yet. Their AI makes one from here, and one that it makes elsewhere shows up here by itself.
#[component]
fn NoneYet(listing: String, job: Option<JobName>, has_resume: bool, onmade: EventHandler<ForJob>) -> Element {
    let ai = use_ai_work()?;
    let id = ListingId::new(listing.clone());
    let look = use_callback(move |()| {
        let listing = listing.clone();
        spawn(async move {
            if let Ok(Some(made)) = resume_for(listing).await
                && made.version.is_some()
            {
                onmade.call(made);
            }
        });
    });
    let is_mine = {
        let id = id.clone();
        move |asked: &AiTaskInput| matches!(asked, AiTaskInput::TailorResume { listing_id } if *listing_id == id)
    };
    let mine = is_mine.clone();
    use_when_done(AiTaskKind::TailorResume, move |asked| {
        if mine(&asked) {
            look.call(());
        }
    });
    let (wait, is_hidden) = use_hook(|| (Rc::new(Cell::new(FIRST_WAIT)), Rc::new(Cell::new(false))));
    let (waits, hidden) = (wait.clone(), is_hidden.clone());
    use_future(move || {
        let (wait, is_hidden) = (waits.clone(), hidden.clone());
        async move {
            loop {
                dioxus_timers::sleep(wait.get()).await;
                wait.set(next_wait(wait.get()));
                if !is_hidden.get() {
                    look.call(());
                }
            }
        }
    });
    let moment = use_callback(move |moment| {
        match moment {
            Moment::Hidden => is_hidden.set(true),
            Moment::Seen | Moment::Online => {
                is_hidden.set(false);
                wait.set(FIRST_WAIT);
                look.call(());
            }
            Moment::Leaving => {}
        }
        true
    });
    use_listening(move |device| device.on_moment(moment));

    let going = ai.going(is_mine);
    let name = job.map_or_else(|| "this job".into(), |job| format!("{} at {}", job.title, job.company));
    let command = format!("Use AIHawk to propose a resume for the job {id}.");
    let is_busy = ai.is_busy(AiTaskKind::TailorResume);
    rsx! {
        main { class: "one-empty", id: "page",
            Empty { title: "No resume for this job yet", does: if going == Some(Going::Working) { Does::LookAround } else { Does::Sleep },
                p {
                    "Your AI can fit your resume to {name}: other words and another order, and nothing you did not write. It \
                     shows up here, and nothing is used before you say so."
                }
                div { role: "status",
                    if going == Some(Going::Working) {
                        p { "Your AI fits your resume to this job. You can go on meanwhile." }
                    }
                }
                if let Some(Going::Failed(words)) = going {
                    AiTrouble { words, no_resume: !has_resume }
                } else if let Some(words) = ai.stand.words() {
                    p { "{words}" }
                }
                div { class: "btns",
                    if ai.stand.words().is_some() {
                        ButtonLink { look: Look::Main, size: Size::Big, to: "/ai", "Look at Your AI" }
                    } else {
                        Button {
                            look: Look::Main,
                            size: Size::Big,
                            busy: is_busy.then_some("Tailoring it"),
                            onclick: move |_| ai.start([AiTaskInput::TailorResume { listing_id: id.clone() }]),
                            "Tailor resume"
                        }
                    }
                    ButtonLink { size: Size::Big, to: Route::Resume {}, "Your own resume" }
                }
                p { class: "aside",
                    "Or say this to the Claude or ChatGPT you connected: “{command}” "
                    CopyButton { words: command.clone(), look: Look::Bare, size: Size::Small }
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asking {
    Approve,
    Delete,
}

/// What the yes means, before it is given.
fn approve_says(company: &str, taken: usize, is_prepared: bool) -> String {
    let with = match taken {
        0 => String::new(),
        _ => format!(", with {},", changes_words(taken)),
    };
    if is_prepared {
        format!(
            "This resume{with} is kept for a new application to {company} for this job. The one already prepared keeps the \
             resume it has. Nothing is sent now."
        )
    } else {
        format!(
            "This resume{with} goes with your application to {company} for this job, and with no other. Nothing is sent now."
        )
    }
}

fn delete_says(company: &str, is_approved: bool) -> String {
    let start = if is_approved { "" } else { "Nothing else changes. " };
    format!(
        "{start}Your usual resume goes with your application to {company} then. An application that is already prepared \
         keeps the resume it has."
    )
}

/// One version, as it is read.
#[component]
fn Made(who: String, version: Version, logo: Option<String>) -> Element {
    let Version { made, own, is_prepared } = version;
    let device = use_device();
    let act = use_act();
    let sides = use_sides();
    let listing = made.listing_id.to_string();
    let company = made.company.clone().unwrap_or_else(|| "this company".into());
    let own = use_hook(|| Rc::new(own));

    let mut proposal = use_signal(|| made.document.clone());
    let mut dropped = use_signal(HashSet::<String>::new);
    // Other words that are being written for a change, by its place.
    let mut words = use_signal(BTreeMap::<String, String>::new);
    let mut folds = use_signal(Vec::<String>::new);
    let mut is_all = use_signal(|| false);
    let mut asking = use_signal(|| None::<Asking>);
    let mut trouble = use_signal(|| None::<String>);

    let base = own.clone();
    let changes = use_memo(move || changes_between(&base, &proposal.read()));
    let with_open = use_memo(move || with_words(&proposal.read(), &changes.read(), &dropped.read(), &words.read()));
    let is_writing = use_memo(move || *with_open.read() != *proposal.read());
    let base = own.clone();
    let mut unread = use_signal(Vec::new);
    let editing = use_memo(move || Editing {
        document: without_changes(&base, &proposal.read(), &dropped.read()),
        unsure: Vec::new(),
        open: folds(),
        unread: unread(),
    });
    let document = use_memo(move || editing.read().tidied().document);
    let look = made.look;
    let sheet = use_memo(move || Sheet {
        document: document(),
        look,
    });
    let pages = use_pages(sheet);
    let first = use_hook(|| document.peek().clone());
    let mut approved = use_signal(|| (made.state == TailoredState::Approved).then(|| first.clone()));
    let yes = use_memo(move || match &*approved.read() {
        None => Yes::Waits,
        Some(approved) if *approved == *document.read() => Yes::Given,
        Some(_) => Yes::Changed,
    });
    let is_touched = use_memo(move || *document.read() != first && yes() != Yes::Given);
    let form = use_form(
        editing.into(),
        use_callback(move |new: Editing| {
            folds.set(new.open);
            unread.set(new.unread);
            if new.document != editing.peek().document {
                proposal.set(new.document);
                dropped.write().clear();
            }
        }),
    );

    // What is changed here is kept on the server when it is approved, and in this tab before.
    let kept = use_hook(|| {
        Rc::new(RefCell::new(Kept {
            who,
            place: place_for(&listing),
            made: made.created_at.clone(),
            own: own.clone(),
            is_first: true,
        }))
    });
    let tab = device.clone();
    use_effect(move || {
        let (is_touched, now_proposal, now_dropped) = (is_touched() || is_writing(), with_open(), dropped());
        let mut kept = kept.borrow_mut();
        if std::mem::take(&mut kept.is_first) {
            let text = tab.kept(&kept.place, Keeping::Visit);
            if let Some((left, unticked)) = choices_left(text.as_deref(), &kept.who, &kept.made, &kept.own) {
                proposal.set(left);
                dropped.set(unticked);
                return;
            }
        }
        let choices = is_touched.then(|| Choices {
            who: kept.who.clone(),
            made: kept.made.clone(),
            own: (*kept.own).clone(),
            proposal: now_proposal,
            dropped: now_dropped,
            result: document.peek().clone(),
        });
        let choices = choices.and_then(|choices| serde_json::to_string(&choices).ok());
        tab.keep(&kept.place, choices.as_deref(), Keeping::Visit);
    });
    let leaving = use_callback(move |moment| moment != Moment::Leaving || !(*is_touched.peek() || *is_writing.peek()));
    use_listening(move |device| device.on_moment(leaving));

    let taken = {
        let dropped = dropped.read();
        changes
            .read()
            .iter()
            .filter(|change| !dropped.contains(&change_key(change)))
            .count()
    };
    let ask = use_callback(move |what| {
        if what == Asking::Approve {
            // Who says yes with words still open means them, too. The page shows them before the yes can be given.
            let new = with_open.peek().clone();
            if *proposal.peek() != new {
                proposal.set(new);
            }
            words.write().clear();
        }
        trouble.set(None);
        asking.set(Some(what));
    });
    // The change that the keys are at.
    let mut here = use_signal(|| None::<usize>);
    let walker = device.clone();
    use_keys(&HINTS, move |key| {
        let last = changes.peek().len().checked_sub(1);
        let to = match (key, here.peek().as_ref()) {
            ("j", at) => at.map_or(0, |at| at + 1),
            ("k", at) => at.map_or(usize::MAX, |at| at.saturating_sub(1)),
            ("a", _) if *yes.peek() != Yes::Given => {
                ask.call(Asking::Approve);
                return true;
            }
            _ => return false,
        };
        if let Some(to) = last.map(|last| to.min(last)) {
            here.set(Some(to));
            walker.focus(&format!(".edit:nth-child({}) .box", to + 1));
        }
        true
    });

    let (id, name) = (listing.clone(), company.clone());
    let approve = move |()| {
        let (listing, company) = (id.clone(), name.clone());
        async move {
            if act.is_busy() || !pages.are_good() {
                return;
            }
            let read = document.peek().clone();
            let sent = act.run(async { approve_resume(listing, read.clone()).await.map_err(ApiError::from) });
            match sent.await {
                Ok(()) => {
                    approved.set(Some(read));
                    asking.set(None);
                    say(if is_prepared {
                        "Approved.".to_owned()
                    } else {
                        format!("Approved. It goes with your application to {company}.")
                    });
                }
                Err(refusal) => trouble.set(Some(refusal.message)),
            }
        }
    };
    let (id, tab) = (listing.clone(), device.clone());
    let delete = move |()| {
        let (listing, tab) = (id.clone(), tab.clone());
        async move {
            if act.is_busy() {
                return;
            }
            let place = place_for(&listing);
            match act
                .run(async { delete_resume_for(listing).await.map_err(ApiError::from) })
                .await
            {
                Ok(()) => {
                    tab.keep(&place, None, Keeping::Visit);
                    say("Deleted.");
                    navigator().replace(Route::Resume {});
                }
                Err(refusal) => trouble.set(Some(refusal.message)),
            }
        }
    };

    let title = made.job_title.clone().unwrap_or_else(|| "Resume for one job".into());
    let count = changes.read().len();
    let by = if *proposal.read() == made.document {
        "Your AI made "
    } else {
        ""
    };
    let action = move |size: Size| {
        if yes() == Yes::Given {
            rsx! { State { mark: Mark::Sent, "Approved for this job" } }
        } else {
            rsx! { Button { look: Look::Main, size, onclick: move |_| ask.call(Asking::Approve), {approve_words(taken)} } }
        }
    };
    let page = rsx! {
        div { class: "paper-bar",
            p { class: "soft",
                if yes() == Yes::Given { "Goes only to {company}." } else { "Goes only to {company}, once you approve it." }
            }
            {action(Size::Medium)}
        }
        Paper {
            pages,
            onplace: move |path: String| {
                sides.show(Side::Edit);
                is_all.set(true);
                form.go_to(&path);
            },
        }
    };
    rsx! {
        TwoSides { sides, title, edit: "Changes", is_version: true, back: rsx! { Back { to: Route::Resume {}, "Resume" } }, page,
            p { class: "tailored-for",
                CompanyLogo { name: company.clone(), logo, size: Square::Small }
                span { "For {company}" }
                State { mark: yes().mark(), {yes().words()} }
            }
            p { class: "soft",
                if count == 0 {
                    "This version says the same as your own resume."
                } else {
                    "{by}{changes_words(count)} to your own resume. Untick what should stay as it was."
                }
            }
            if is_prepared {
                p { class: "soft",
                    "Your application to {company} is already prepared, and it keeps the resume it has. This version goes \
                     along only if you apply there again."
                }
            }
            if count > 0 {
                ol { class: "edits",
                    for (at , change) in changes().into_iter().enumerate() {
                        Edit {
                            key: "{change_key(&change)}",
                            place: if change.after.is_none() { place_of(&own, &change.path) } else { place_of(&proposal.read(), &change.path) },
                            taken: !dropped.read().contains(&change_key(&change)),
                            onhere: move |()| here.set(Some(at)),
                            ontake: {
                                let key = change_key(&change);
                                move |take| {
                                    let mut dropped = dropped.write();
                                    if take { dropped.remove(&key) } else { dropped.insert(key.clone()) };
                                }
                            },
                            writing: words.read().get(&change.path).cloned(),
                            onwriting: {
                                let path = change.path.clone();
                                move |typed: Option<String>| {
                                    let mut words = words.write();
                                    match typed {
                                        Some(typed) => words.insert(path.clone(), typed),
                                        None => words.remove(&path),
                                    };
                                }
                            },
                            may_write: change.after.is_some() && text_at(&proposal.read(), &change.path).is_some(),
                            onwords: {
                                let path = change.path.clone();
                                move |words: String| {
                                    let new = with_value(&proposal.peek(), &path, &words);
                                    proposal.set(new);
                                }
                            },
                            change,
                        }
                    }
                }
            }
            p { class: "end-do to-phone", {action(Size::Big)} }
            div { class: "btns",
                Button {
                    look: Look::Bare,
                    size: Size::Small,
                    "aria-expanded": "{is_all}",
                    onclick: move |_| is_all.toggle(),
                    if is_all() { "Close the form" } else { "Edit all of it" }
                }
                Keep { pages }
                Button { look: Look::Bare, size: Size::Small, onclick: move |_| ask.call(Asking::Delete), "Delete this version" }
            }
            if is_all() {
                p { class: "soft", "Only this version changes. Your own resume stays as it is." }
                ResumeForm { form }
            }
        }
        Dialog {
            id: "approve-version",
            open: asking() == Some(Asking::Approve),
            title: "Approve it for {company}?",
            onclose: move |()| asking.set(None),
            onsubmit: approve,
            foot: rsx! {
                Button { look: Look::Main, size: Size::Big, submit: true, disabled: !pages.are_good(), busy: act.is_busy().then_some("Approving"), {approve_words(taken)} }
                Button { look: Look::Bare, size: Size::Big, onclick: move |_| asking.set(None), "Keep reading" }
            },
            p { {approve_says(&company, taken, is_prepared)} }
            p { class: "soft",
                "AIHawk checked what your AI wrote for names, numbers and claims that your resume does not have. It cannot \
                 notice every sentence that says too much, so read it as your own."
            }
            Trouble { words: trouble().or_else(|| pages.trouble()) }
        }
        Dialog {
            id: "delete-version",
            open: asking() == Some(Asking::Delete),
            title: "Delete this version?",
            onclose: move |()| asking.set(None),
            onsubmit: delete,
            foot: rsx! {
                Button { look: Look::Bad, size: Size::Big, submit: true, busy: act.is_busy().then_some("Deleting it"), "Delete it" }
                Button { look: Look::Bare, size: Size::Big, onclick: move |_| asking.set(None), "Keep it" }
            },
            p { {delete_says(&company, approved.read().is_some())} }
            Trouble { words: trouble() }
        }
    }
}

/// What tells apart the choices that this tab keeps.
struct Kept {
    who: String,
    place: String,
    made: Time,
    own: Rc<ResumeDocument>,
    is_first: bool,
}

/// One change: what was, what is, and whether it stays.
#[component]
fn Edit(
    change: ResumeChange,
    place: String,
    taken: bool,
    onhere: EventHandler<()>,
    ontake: EventHandler<bool>,
    /// It is a line of text, for which the person may have other words.
    may_write: bool,
    /// The other words, while they are being written.
    writing: Option<String>,
    onwriting: EventHandler<Option<String>>,
    onwords: EventHandler<String>,
) -> Element {
    let shown = shown(&change);
    let device = use_device();
    let (id, take_id) = (format!("words-{}", change.path), format!("take-{}", change.path));
    // Who gets the focus once what a press made is there.
    let mut next = use_signal(|| None::<String>);
    use_effect(move || {
        if let Some(id) = next() {
            device.focus(&format!("[id=\"{id}\"]"));
            next.set(None);
        }
    });
    let (to_words, to_box) = (id.clone(), take_id.clone());
    let mut close = move || {
        onwriting.call(None);
        next.set(Some(to_box.clone()));
    };
    let mut cancel = close.clone();
    let after = change.after.clone().unwrap_or_default();
    let typed = writing.as_deref().map(on_one_line).filter(|words| !words.is_empty());
    let keep = move |_| {
        if let Some(words) = typed.clone() {
            onwords.call(words);
            close();
        }
    };
    rsx! {
        li { class: "edit", onfocusin: move |_| onhere.call(()),
            label { class: "edit-top",
                input { class: "box", id: take_id, r#type: "checkbox", checked: taken, onchange: move |event| ontake.call(event.checked()) }
                b { "{place}" }
                if !shown.kind.is_empty() {
                    span { class: "soft", {shown.kind} }
                }
                span { class: "soft edit-says", if !taken { "Stays as it was" } }
            }
            if !shown.was.is_empty() {
                p { class: "was",
                    span { class: "sr", "Was: " }
                    Words { pieces: shown.was, gone: true }
                }
            }
            if let Some(words) = writing {
                TextArea {
                    id,
                    label: "Other words for {place}",
                    unnamed: true,
                    value: words,
                    maxlength: 1000,
                    oninput: move |typed| onwriting.call(Some(typed)),
                }
                div { class: "btns",
                    Button { size: Size::Small, onclick: keep, "Keep these words" }
                    Button { look: Look::Bare, size: Size::Small, onclick: move |_| cancel(), "Cancel" }
                }
            } else if !shown.now.is_empty() {
                p { class: "now",
                    span { class: "sr", "Now: " }
                    Words { pieces: shown.now }
                }
                if taken && may_write {
                    button { class: "edit-more", r#type: "button", onclick: move |_| {
                            onwriting.call(Some(after.clone()));
                            next.set(Some(to_words.clone()));
                        },
                        "Change the words"
                    }
                }
            }
            for (at , (line , was)) in shown.order.iter().enumerate() {
                p { key: "{at}", class: "now",
                    "{at + 1}. {line}"
                    if let Some(was) = was {
                        span { class: "soft", " was {was}" }
                    }
                }
            }
        }
    }
}

/// Words, of which those that differ are marked: struck out where they are gone, and lit where they are new.
#[component]
fn Words(pieces: Vec<Marked>, #[props(default)] gone: bool) -> Element {
    rsx! {
        for (at , Marked { text , is_on }) in pieces.iter().enumerate() {
            if !is_on {
                Fragment { key: "{at}", "{text}" }
            } else if gone {
                Fragment { key: "{at}", del { "{text.trim_end()}" } " " }
            } else {
                Fragment { key: "{at}", mark { "{text.trim_end()}" } " " }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_yes_says_where_it_goes_and_that_nothing_is_sent() {
        let new = approve_says("Tessera", 4, false);
        assert!(new.starts_with("This resume, with 4 changes, goes with your application to Tessera for this job"));
        let prepared = approve_says("Tessera", 1, true);
        assert!(prepared.contains("with 1 change, is kept for a new application to Tessera"));
        for words in [new, prepared, approve_says("Tessera", 0, false)] {
            assert!(words.ends_with("Nothing is sent now."), "{words}");
        }
    }

    #[test]
    fn deleting_says_what_goes_along_instead() {
        assert!(
            delete_says("Tessera", true).starts_with("Your usual resume goes with your application to Tessera then.")
        );
        assert!(delete_says("Tessera", false).starts_with("Nothing else changes. "));
    }

    #[test]
    fn it_looks_less_and_less_often_whether_one_is_there() {
        let mut wait = FIRST_WAIT;
        for _ in 0..20 {
            assert!(next_wait(wait) >= wait);
            wait = next_wait(wait);
        }
        assert_eq!(wait, Duration::from_secs(60));
    }
}
