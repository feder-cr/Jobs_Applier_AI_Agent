//! The resume a person writes here. It stays a draft until they press the one button that puts it to use.
use super::desk::{Side, TwoSides, use_sides};
use super::form::{ResumeForm, guesses_words, use_form};
use super::kept::{DRAFT, Unsaved, Written, left_over};
use super::paper::{Keep, Paper, Sheet, use_pages};
use super::words::{Yes, changes_words};
use crate::answer::Head;
use crate::data::person::{Pdf, refuses, upload_resume};
use crate::data::resume::{Desk, Made, read_resume_again, resume_desk, save_resume, start_from_upload, use_resume};
use crate::route::Route;
use crate::when::use_now;
use contract::{
    ApiError, Language, Paper as PaperSize, ResumeDraft, ResumeDraftInput, ResumeFile, ResumeLook, Template, Time,
};
use dioxus::html::FileData;
use dioxus::prelude::*;
use resume::file_name_for;
use rules::resume_form::Editing;
use rules::words::{age, plural};
use std::cell::RefCell;
use std::rc::Rc;
use ui::device::Keeping;
use ui::{
    Button, Device, Dialog, Dot, Drop, Look, Mark, Menu, Opt, Row, Saved, Size, State, Trouble, all_saved, say,
    use_act, use_autosave, use_device, use_keys,
};

static HINTS: [(&str, &str); 4] = [
    ("Enter", "The next point"),
    ("Backspace", "Take an empty point out"),
    ("Alt ↑", "Move a point up"),
    ("Alt ↓", "Move a point down"),
];

/// Each template, and who it is for.
const TEMPLATES: [(Template, &str, &str); 4] = [
    (
        Template::Classic,
        "Classic",
        "Law, finance, public service, and when unsure",
    ),
    (Template::Modern, "Modern", "Product, design and technical work"),
    (Template::Compact, "Compact", "Long careers. Skills come first"),
    (
        Template::Timeline,
        "Timeline",
        "Germany, Austria and Switzerland. Dates on the left",
    ),
];
const PAPERS: [(PaperSize, &str); 2] = [(PaperSize::Letter, "US Letter"), (PaperSize::A4, "A4")];
const LANGUAGES: [(Language, &str); 2] = [(Language::En, "English"), (Language::De, "German")];

/// What a person writes, on its way to the server, and in this tab until it is there.
struct Saves {
    device: Rc<dyn Device>,
    who: String,
    /// The saved draft that this one takes the place of. When there is another by then, the person decides.
    replaces: Option<Time>,
    written: Written,
    there: Written,
    on_its_way: Option<Written>,
    /// The person chose the other one, so this one goes nowhere any more.
    given_up: bool,
}

impl Saves {
    fn keep(&self) {
        let unsaved = (self.written != self.there && !self.given_up).then(|| Unsaved {
            who: self.who.clone(),
            replaces: self.replaces.clone(),
            written: self.written.clone(),
            on_its_way: self.on_its_way.clone(),
        });
        let unsaved = unsaved.and_then(|unsaved| serde_json::to_string(&unsaved).ok());
        self.device.keep(DRAFT, unsaved.as_deref(), Keeping::Visit);
    }
}

fn is_changed(refusal: &ApiError) -> bool {
    refusal.code == "draft_changed"
}

/// Saves it, and says when. `anyway` it takes the place of whatever is there.
async fn save(saves: Rc<RefCell<Saves>>, written: Written, anyway: bool) -> Result<Time, ApiError> {
    let unheard = saves.borrow().on_its_way.clone();
    let send = async |replaces: Option<Time>| {
        let input = ResumeDraftInput {
            document: written.document.clone(),
            look: written.look,
            unsure: Some(written.unsure.clone()),
            replaces: (!anyway).then_some(replaces),
        };
        {
            let mut now = saves.borrow_mut();
            now.on_its_way = Some(written.clone());
            now.keep();
        }
        save_resume(input).await.map_err(ApiError::from)
    };
    let replaces = saves.borrow().replaces.clone();
    let mut answer = send(replaces).await;
    // The one before may have been saved without an answer that said so. Then the other tab is this one.
    if answer.as_ref().is_err_and(is_changed)
        && let Some(unheard) = unheard
        && let Ok(desk) = resume_desk().await
        && unheard.became(&desk.draft)
    {
        answer = send(desk.draft.updated_at).await;
    }
    let mut now = saves.borrow_mut();
    if let Ok(at) = &answer {
        now.replaces = Some(at.clone());
        now.there = written;
    }
    let is_heard = answer.as_ref().err().is_none_or(|refusal| refusal.status != 0);
    if is_heard {
        now.on_its_way = None;
    }
    now.keep();
    answer
}

/// What the page asks before it does it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asking {
    /// Put it to use?
    Use,
    /// Read the PDF again?
    Read,
    /// Another tab or app saved one meanwhile. Which one stays?
    Which,
}

fn begun(draft: &ResumeDraft) -> Editing {
    Editing {
        document: draft.document.clone(),
        unsure: draft.unsure.clone(),
        open: if draft.document.work.is_empty() {
            vec![]
        } else {
            vec!["work.0".into()]
        },
    }
}

/// How saving goes, beside the title.
fn saved_words(saved: &Saved, was_saved: bool) -> &'static str {
    match saved {
        Saved::Untouched if was_saved => "Saved",
        Saved::Untouched => "Nothing saved yet",
        other => other.words(),
    }
}

/// What happens when it is put to use.
fn use_words(file: &str, template: &str, in_use: Option<&str>) -> String {
    let instead = match in_use {
        Some(name) if name == file => ", in place of the one before".to_owned(),
        Some(name) => format!(", in place of {name}"),
        None => String::new(),
    };
    format!(
        "{file}, in the {template} template, goes with every application you start from now on{instead}. Applications \
         that are already prepared keep the resume they have."
    )
}

fn marked_words(guesses: usize) -> String {
    let is = if guesses == 1 { "is" } else { "are" };
    let places = plural(i64::try_from(guesses).unwrap_or(i64::MAX), "place");
    format!("{places} {is} still marked for you to check.")
}

#[component]
pub fn Resume() -> Element {
    let mut desk = use_loader(|| async {
        // What was left a moment ago may still be on its way.
        all_saved().await;
        resume_desk().await
    })?;
    let mut turn = use_signal(|| 0);
    rsx! {
        Head { title: "Resume" }
        // One that was read anew is another page, with nothing left of the one before.
        for now in [desk()] {
            Builder {
                key: "{turn}",
                desk: now,
                onnew: move |new| {
                    desk.set(new);
                    turn += 1;
                },
            }
        }
    }
}

#[component]
fn Builder(desk: Desk, onnew: EventHandler<Desk>) -> Element {
    let device = use_device();
    let act = use_act();
    let sides = use_sides();
    let mut now = use_signal(|| begun(&desk.draft));
    let mut look = use_signal(|| desk.draft.look);
    let mut in_use = use_signal(|| desk.in_use.clone());
    // What went into use while this page was open.
    let mut used = use_signal(|| None::<Sheet>);
    let mut asking = use_signal(|| None::<Asking>);
    let mut trouble = use_signal(|| None::<String>);
    let mut of_file = use_signal(|| None::<String>);

    let written = use_memo(move || {
        let Editing { document, unsure, .. } = now.read().tidied();
        let look = look();
        Written { document, look, unsure }
    });
    let sheet = use_memo(move || {
        let Written { document, look, .. } = written();
        Sheet { document, look }
    });
    let first = use_hook(|| (written.peek().clone(), sheet.peek().clone()));
    let pages = use_pages(sheet);
    let form = use_form(now.into(), use_callback(move |new| now.set(new)));
    use_keys(&HINTS, |_| false);

    let was_saved = desk.draft.updated_at.is_some();
    let saves = use_hook(|| {
        Rc::new(RefCell::new(Saves {
            device: device.clone(),
            who: desk.who.clone(),
            replaces: desk.draft.updated_at.clone(),
            written: first.0.clone(),
            there: first.0.clone(),
            on_its_way: None,
            given_up: false,
        }))
    });
    let of_tab = saves.clone();
    let mut is_first = use_signal(|| true);
    let draft = desk.draft.clone();
    use_effect(move || {
        let written = written();
        let mut saves = of_tab.borrow_mut();
        if is_first.replace(false) {
            let kept = saves.device.kept(DRAFT, Keeping::Visit);
            if let Some((left, replaces)) = left_over(kept.as_deref(), &saves.who, &draft) {
                saves.replaces = replaces;
                look.set(left.look);
                now.with_mut(|now| (now.document, now.unsure) = (left.document, left.unsure));
                return;
            }
        }
        saves.written = written;
        saves.keep();
    });
    let mut signed_out = use_signal(|| false);
    let of_autosave = saves.clone();
    let saving = use_autosave(written(), true, move |written| {
        let saves = of_autosave.clone();
        async move {
            if saves.borrow().given_up {
                return Ok(());
            }
            let answer = save(saves, written, false).await;
            // The page may be gone by now.
            if let Ok(mut signed_out) = signed_out.try_write() {
                *signed_out = answer.as_ref().is_err_and(|refusal| refusal.code == "signed_out");
            }
            if answer.as_ref().is_err_and(is_changed)
                && let Ok(mut asking) = asking.try_write()
            {
                *asking = Some(Asking::Which);
            }
            answer.map(|_| ())
        }
    });

    let is_touched = *written.read() != first.0;
    let is_used = used.read().as_ref() == Some(&*sheet.read()) || (desk.is_used && *sheet.read() == first.1);
    let ask = use_callback(move |what| {
        trouble.set(None);
        asking.set(Some(what));
    });
    let close = use_callback(move |()| asking.set(None));
    let fail = move |refusal: ApiError| {
        if is_changed(&refusal) {
            trouble.set(None);
            asking.set(Some(Asking::Which));
        } else {
            trouble.set(Some(refusal.message));
        }
    };

    let of_use = saves.clone();
    let put_to_use = move |()| {
        let saves = of_use.clone();
        async move {
            if act.is_busy() || !pages.are_good() {
                return;
            }
            let (written, seen) = (written.peek().clone(), sheet.peek().clone());
            let work = async {
                saving.flush().await;
                // Also when nothing was changed: a draft read from their PDF is not saved until now.
                let saved = save(saves, written, false).await?;
                use_resume(saved).await.map_err(ApiError::from)
            };
            match act.run(work).await {
                Ok(file) => {
                    in_use.set(Some(file));
                    used.set(Some(seen));
                    asking.set(None);
                    say("This resume goes with your applications from now on.");
                }
                Err(refusal) => {
                    let mut fail = fail;
                    fail(refusal);
                }
            }
        }
    };
    let read_again = move |()| async move {
        if act.is_busy() {
            return;
        }
        match act
            .run(async { read_resume_again().await.map_err(ApiError::from) })
            .await
        {
            Ok(draft) => {
                now.set(begun(&draft));
                asking.set(None);
                say("Read again. What it guessed is marked.");
            }
            Err(refusal) => trouble.set(Some(refusal.message)),
        }
    };
    let of_newer = saves.clone();
    let open_newer = move |()| {
        let saves = of_newer.clone();
        async move {
            if act.is_busy() {
                return;
            }
            match act.run(async { resume_desk().await.map_err(ApiError::from) }).await {
                Ok(desk) => {
                    let mut now = saves.borrow_mut();
                    now.given_up = true;
                    now.keep();
                    drop(now);
                    onnew.call(desk);
                }
                Err(refusal) => trouble.set(Some(refusal.message)),
            }
        }
    };
    let of_this = saves.clone();
    let keep_this = move |_| {
        let saves = of_this.clone();
        async move {
            if act.is_busy() {
                return;
            }
            let written = written.peek().clone();
            match act.run(save(saves, written, true)).await {
                Ok(_) => {
                    asking.set(None);
                    saving.flush().await;
                }
                Err(refusal) => trouble.set(Some(refusal.message)),
            }
        }
    };
    let of_upload = saves.clone();
    let at_first = first.0.clone();
    let take_file = use_callback(move |file: FileData| {
        let saves = of_upload.clone();
        let is_touched = was_saved || *written.peek() != at_first;
        async move {
            if act.is_busy() {
                return;
            }
            if let Some(why) = refuses(&file.name(), file.size()) {
                return of_file.set(Some(why.into()));
            }
            let sent = act.run(async {
                let unread = |_| ApiError::new(0, "unread", "This file could not be read. Choose it again.");
                let bytes = file.read_bytes().await.map_err(unread)?.to_vec();
                let name = file.name();
                upload_resume(Pdf { name, bytes }).await.map_err(ApiError::from)
            });
            match sent.await {
                Ok(profile) => in_use.set(profile.resume),
                Err(refusal) => return of_file.set(Some(refusal.message)),
            }
            of_file.set(None);
            if is_touched {
                saving.flush().await;
                return say("This PDF goes with your applications now. What you wrote here is still here.");
            }
            let replaces = saves.borrow().replaces.clone();
            let read = act.run(async {
                start_from_upload(replaces).await?;
                resume_desk().await.map_err(ApiError::from)
            });
            match read.await {
                Ok(desk) => onnew.call(desk),
                Err(refusal) => of_file.set(Some(refusal.message)),
            }
        }
    });

    let saved = saving.saved();
    let why = saved.why().map(|why| format!("Not saved. {why}"));
    // Before anything is written, the PDF they may have is what to start with.
    let is_main = in_use.read().is_some() || was_saved || is_touched;
    let action = move |size: Size| {
        if is_used {
            rsx! { State { mark: Mark::Sent, "In use" } }
        } else {
            rsx! {
                Button { look: if is_main { Look::Main } else { Look::Plain }, size, onclick: move |_| ask.call(Asking::Use), "Use this resume" }
            }
        }
    };
    let guesses = now.read().unsure.len();
    let page = rsx! {
        div { class: "paper-bar",
            LookMenus { look }
            Keep { pages, class: "paper-get" }
            {action(Size::Medium)}
        }
        Paper {
            pages,
            onplace: move |path: String| {
                sides.show(Side::Edit);
                form.go_to(&path);
            },
        }
    };
    rsx! {
        TwoSides { sides, title: "Resume", says: saved_words(&saved, was_saved), trouble: why, signed_out: signed_out(), page,
            Source { in_use, is_used, busy: act.is_busy(), trouble: of_file(), onread: move |()| ask.call(Asking::Read), onfile: move |file| take_file.call(file) }
            if guesses > 0 {
                p { class: "ask-line",
                    Dot {}
                    button {
                        class: "link",
                        r#type: "button",
                        onclick: move |_| {
                            let first = now.peek().unsure.first().cloned();
                            if let Some(path) = first {
                                form.go_to(&path);
                            }
                        },
                        {guesses_words(guesses)}
                    }
                    Button { look: Look::Bare, size: Size::Small, onclick: move |_| now.write().unsure.clear(), "All are right" }
                }
            }
            ResumeForm { form }
            p { class: "end-do to-phone", {action(Size::Big)} }
            ForJobs { made: desk.made.clone() }
        }
        Dialog {
            id: "use-resume",
            open: asking() == Some(Asking::Use),
            title: "Use this resume?",
            onclose: close,
            onsubmit: put_to_use,
            foot: rsx! {
                Button { look: Look::Main, size: Size::Big, submit: true, disabled: !pages.are_good(), busy: act.is_busy().then_some("Putting it to use"), "Use this resume" }
                Button { look: Look::Bare, size: Size::Big, onclick: move |_| close.call(()), "Not yet" }
            },
            p { {use_words(&file_name_for(&sheet.read().document), template_name(look().template), in_use.read().as_ref().map(|file| &*file.file_name))} }
            if in_use.read().is_some() {
                p { class: "soft", "AIHawk keeps one resume. To go back to the other, upload it again." }
            }
            if guesses > 0 {
                p { class: "ask-line", Dot {} {marked_words(guesses)} }
            }
            Trouble { words: trouble().or_else(|| pages.trouble()) }
        }
        Dialog {
            id: "read-again",
            open: asking() == Some(Asking::Read),
            title: "Read your PDF again?",
            onclose: close,
            onsubmit: read_again,
            foot: rsx! {
                Button { look: Look::Main, size: Size::Big, submit: true, busy: act.is_busy().then_some("Reading it"), "Read it again" }
                Button { look: Look::Bare, size: Size::Big, onclick: move |_| close.call(()), "Keep what is here" }
            },
            p { "What {in_use.read().as_ref().map(|file| &*file.file_name).unwrap_or(\"it\")} says takes the place of everything written here." }
            Trouble { words: trouble() }
        }
        Dialog {
            id: "which-resume",
            open: asking() == Some(Asking::Which),
            title: "Which one do you want to keep?",
            onclose: close,
            onsubmit: open_newer,
            foot: rsx! {
                Button { look: Look::Main, size: Size::Big, submit: true, busy: act.is_busy().then_some("Opening it"), "Open the newer one" }
                Button { size: Size::Big, disabled: act.is_busy(), onclick: keep_this, "Keep this one" }
            },
            p {
                "Your resume was changed in another tab or app since you opened it here. Only one of the two can stay, and \
                 what you wrote on this page is not saved yet."
            }
            Trouble { words: trouble() }
        }
    }
}

fn template_name(template: Template) -> &'static str {
    let found = TEMPLATES.iter().find(|(one, ..)| *one == template);
    found.map_or("Classic", |(_, name, _)| name)
}

/// Where this resume comes from, and what goes with applications now.
#[component]
fn Source(
    in_use: Signal<Option<ResumeFile>>,
    is_used: bool,
    busy: bool,
    trouble: Option<String>,
    onread: EventHandler<()>,
    onfile: EventHandler<FileData>,
) -> Element {
    let Some(file) = in_use() else {
        return rsx! {
            p { class: "soft", "Write it here, or start from a PDF you have. It goes with your applications once you say so." }
            Drop { name: "Your resume, as a PDF", kinds: "application/pdf,.pdf", onfile,
                b {
                    span { class: "by-mouse", "Drop your resume here" }
                    span { class: "by-touch", "Add your resume" }
                }
                span { class: "soft", "A PDF of up to 4 MB. Your details are read from it." }
                span { class: "btn", if busy { "Reading it" } else { "Choose a file" } }
            }
            Trouble { words: trouble }
        };
    };
    rsx! {
        p { class: "soft",
            a { class: "link", href: "/profile/resume.pdf", target: "_blank", rel: "noopener", "{file.file_name}" }
            " goes with your applications now. "
            if !is_used {
                "What you write here is a draft until you press Use this resume. "
            }
            button { class: "link", r#type: "button", onclick: move |_| onread.call(()), "Read my PDF again" }
        }
        Trouble { words: trouble }
    }
}

/// How the page looks: a menu for each thing one can choose.
#[component]
fn LookMenus(look: Signal<ResumeLook>) -> Element {
    let now = look();
    let device = use_device();
    let chosen = use_callback(move |(id, new): (&'static str, ResumeLook)| {
        look.set(new);
        device.close_menu(id);
    });
    let says = |found: Option<&'static str>| found.unwrap_or_default().to_owned();
    rsx! {
        Menu { id: "look-template", name: "Look", says: template_name(now.template),
            div { class: "opts",
                for (template , name , who) in TEMPLATES {
                    Opt {
                        key: "{name}",
                        name: "template",
                        value: name,
                        many: false,
                        checked: now.template == template,
                        onchange: move |_| chosen.call(("look-template", ResumeLook { template, ..look() })),
                        b { "{name}" }
                        span { class: "soft", " {who}" }
                    }
                }
            }
        }
        Menu { id: "look-paper", name: "Paper", says: says(PAPERS.iter().find(|(paper, _)| *paper == now.paper).map(|(_, name)| *name)),
            div { class: "opts",
                for (paper , name) in PAPERS {
                    Opt {
                        key: "{name}",
                        name: "paper",
                        value: name,
                        many: false,
                        checked: now.paper == paper,
                        onchange: move |_| chosen.call(("look-paper", ResumeLook { paper, ..look() })),
                        "{name}"
                    }
                }
            }
        }
        Menu {
            id: "look-language",
            name: "Language of the headings",
            says: says(LANGUAGES.iter().find(|(language, _)| *language == now.language).map(|(_, name)| *name)),
            div { class: "opts",
                for (language , name) in LANGUAGES {
                    Opt {
                        key: "{name}",
                        name: "language",
                        value: name,
                        many: false,
                        checked: now.language == language,
                        onchange: move |_| chosen.call(("look-language", ResumeLook { language, ..look() })),
                        "Headings in {name}"
                    }
                }
            }
        }
    }
}

/// Versions for one job each. Only the approved ones are ever sent, and only to that job.
#[component]
fn ForJobs(made: Vec<Made>) -> Element {
    let now = use_now().here();
    rsx! {
        h2 { "For one job" }
        p { class: "soft",
            if made.is_empty() {
                "Your AI can fit this resume to a job: other words and another order, and nothing you did not write. Open a \
                 job, and ask for it there."
            } else {
                "An approved one goes with your application to that job, and to no other."
            }
        }
        if !made.is_empty() {
            ul { class: "rows bleed",
                for one in made {
                    Row {
                        key: "{one.listing_id}",
                        to: Route::ResumeForJob {
                            listing: one.listing_id.to_string(),
                        },
                        title: one.job_title.clone().unwrap_or_else(|| "A job".into()),
                        company: one.company.clone().unwrap_or_else(|| "A company".into()),
                        says: match &one.company {
                            Some(company) => format!("{company}, {}", changes_words(one.changes)),
                            None => changes_words(one.changes),
                        },
                        when: age(&one.created_at, &now),
                        end: rsx! { State { mark: Yes::of(one.state).mark(), {Yes::of(one.state).words()} } },
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_says_what_goes_where_and_what_it_replaces() {
        let new = use_words("Ada-Rossi.pdf", "Modern", None);
        assert!(
            new.starts_with(
                "Ada-Rossi.pdf, in the Modern template, goes with every application you start from now on. "
            )
        );
        let other = use_words("Ada-Rossi.pdf", "Modern", Some("cv.pdf"));
        assert!(other.contains("from now on, in place of cv.pdf."));
        let same = use_words("Ada-Rossi.pdf", "Modern", Some("Ada-Rossi.pdf"));
        assert!(same.contains("in place of the one before."));
        assert_eq!(marked_words(1), "1 place is still marked for you to check.");
        assert_eq!(marked_words(3), "3 places are still marked for you to check.");
    }

    #[test]
    fn it_says_whether_what_is_there_is_saved() {
        assert_eq!(saved_words(&Saved::Untouched, true), "Saved");
        assert_eq!(saved_words(&Saved::Untouched, false), "Nothing saved yet");
        assert_eq!(saved_words(&Saved::NotSaved("Why.".into()), true), "Not saved");
    }

    #[test]
    fn every_look_a_resume_can_have_is_there_to_choose() {
        assert_eq!(TEMPLATES.map(|(one, ..)| one)[..], Template::ALL[..]);
        assert_eq!(PAPERS.map(|(one, _)| one)[..], PaperSize::ALL[..]);
        assert_eq!(LANGUAGES.map(|(one, _)| one)[..], Language::ALL[..]);
    }
}
