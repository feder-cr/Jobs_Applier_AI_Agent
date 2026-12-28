//! The work and education in an uploaded PDF, for its owner to look over. Many forms have fields of their own for them.
use super::form::{Entries, Form, PutBack, Skills, use_form};
use crate::data::resume::{background, check_background};
use crate::route::Route;
use contract::{ApiError, Profile, ResumeDocument, Skill, Time};
use dioxus::prelude::*;
use rules::resume_form::{Editing, List, unfinished};
use ui::device::Keeping;
use ui::{Act, Button, Look, Size, Trouble, say, use_act, use_device};

/// Where what was typed and not saved is kept in the tab.
const TYPED: &str = "aihawk-background";

/// What the person makes of them. The page holds it, so that another step and back loses nothing.
#[derive(Clone, Copy, PartialEq)]
pub struct Checking {
    /// Since when the PDF is there that says it, and what is saved of it.
    saved: Signal<Option<(Time, ResumeDocument)>>,
    now: Signal<Editing>,
    form: Form,
    trouble: Signal<Option<String>>,
    act: Act,
}

pub fn use_checking() -> Checking {
    let saved = use_signal(|| None::<(Time, ResumeDocument)>);
    let mut now = use_signal(Editing::default);
    let mut trouble = use_signal(|| None);
    let edit = use_callback(move |to| {
        now.set(to);
        trouble.set(None);
    });
    let tab = use_device();
    use_effect(move || {
        let document = &now.read().document;
        if let Some((file, saved)) = &*saved.read() {
            let unsaved = (document != saved).then(|| serde_json::to_string(&(file, document)).ok());
            tab.keep(TYPED, unsaved.flatten().as_deref(), Keeping::Visit);
        }
    });
    Checking {
        saved,
        now,
        form: use_form(now.into(), edit),
        trouble,
        act: use_act(),
    }
}

/// What was left of this PDF in the tab.
fn left_over(kept: Option<&str>, of: &Time) -> Option<ResumeDocument> {
    let (file, document): (Time, ResumeDocument) = serde_json::from_str(kept?).ok()?;
    (file == *of).then_some(document)
}

/// Without entries that say nothing. The field for skills stays, also with none in it.
fn tidied(now: &Editing) -> Editing {
    let mut tidy = now.tidied();
    if tidy.document.skills.is_empty() {
        tidy.document.skills.push(Skill::default());
    }
    tidy
}

impl Checking {
    pub fn is_busy(self) -> bool {
        self.act.is_busy()
    }

    fn is_begun(self, file: &Time) -> bool {
        self.saved.read().as_ref().is_some_and(|(of, _)| of == file)
    }

    /// Whether something about the PDF in use was changed and is not saved.
    pub fn is_touched(self, file: Option<&Time>) -> bool {
        let saved = self.saved.read();
        let saved = saved.as_ref().filter(|(of, _)| Some(of) == file);
        let now = self.now.read();
        saved.is_some_and(|(_, saved)| now.document != *saved || !now.unread.is_empty())
    }

    fn begin(mut self, file: Time, document: ResumeDocument, kept: Option<&str>) {
        let left = left_over(kept, &file);
        self.now.set(Editing {
            document: left.unwrap_or_else(|| document.clone()),
            ..Editing::default()
        });
        self.saved.set(Some((file, document)));
    }

    /// The profile once it is saved. When it is not, the page says why, and the focus is at what is wrong.
    pub async fn save(mut self) -> Option<Profile> {
        if self.act.is_busy() {
            return None;
        }
        let unread = self.now.peek().unread.first().map(|(path, _)| path.clone());
        if let Some(path) = unread {
            self.form.go_to(&path);
            self.trouble
                .set(Some("There is a date that AIHawk cannot read.".into()));
            return None;
        }
        let (file, _) = self.saved.cloned()?;
        let tidy = tidied(&self.now.peek());
        if let Some((path, words)) = unfinished(&tidy.document) {
            self.now.set(tidy);
            self.form.go_to(&path);
            self.trouble.set(Some(words.into()));
            return None;
        }
        self.trouble.set(None);
        self.now.set(tidy.clone());
        let send = check_background(file.clone(), tidy.document.clone());
        match self.act.run(async { send.await.map_err(ApiError::from) }).await {
            Ok(profile) => {
                self.saved.set(Some((file, tidy.document)));
                Some(profile)
            }
            Err(refusal) => {
                self.trouble.set(Some(refusal.message));
                None
            }
        }
    }
}

#[component]
pub fn Background(
    checking: Checking,
    /// Since when their PDF is there.
    file: Time,
    /// Looking them over is a step of setting up, and its button leads on.
    #[props(default)]
    goes_on: bool,
    /// The person has not looked at them yet.
    is_new: bool,
    /// The profile once they have. None when there was nothing to look at.
    onchecked: EventHandler<Option<Profile>>,
) -> Element {
    let device = use_device();
    // Whether there is something to look over.
    let mut read = use_resource(move || {
        let (file, device) = (file.clone(), device.clone());
        async move {
            if !checking.is_begun(&file) {
                let Some(document) = background().await? else {
                    return Ok::<_, crate::data::Refusal>(false);
                };
                checking.begin(file, document, device.kept(TYPED, Keeping::Visit).as_deref());
            }
            Ok(true)
        }
    });
    rsx! {
        match &*read.read() {
            None => rsx! {
                p { class: "soft", role: "status", "Reading your resume" }
            },
            Some(Ok(true)) => rsx! {
                Check { checking, goes_on, is_new, onchecked }
            },
            Some(Ok(false)) => rsx! {
                p { class: "soft",
                    "They are in the resume you wrote here. "
                    Link { class: "link", to: Route::Resume {}, "Change them there" }
                }
                if goes_on {
                    div { class: "btns",
                        Button { look: Look::Main, size: Size::Big, onclick: move |_| onchecked.call(None), "Go on" }
                    }
                }
            },
            Some(Err(refusal)) => rsx! {
                Trouble { words: ApiError::from(refusal.clone()).message }
                div { class: "btns",
                    Button { onclick: move |_| read.restart(), "Try again" }
                }
            },
        }
    }
}

/// Dates that say no month. Forms ask for it, and nobody but the person knows it.
fn lacks_a_month(document: &ResumeDocument) -> bool {
    let jobs = document.work.iter().flat_map(|job| [&job.start_date, &job.end_date]);
    jobs.flatten().any(|date| date.len() == "2022".len())
}

#[component]
fn Check(checking: Checking, goes_on: bool, is_new: bool, onchecked: EventHandler<Option<Profile>>) -> Element {
    let Checking { saved, now, form, .. } = checking;
    let save = move |_| async move {
        if let Some(profile) = checking.save().await {
            if !goes_on {
                say("Saved");
            }
            onchecked.call(Some(profile));
        }
    };
    let saved = saved.read();
    let is_touched = checking.is_touched(saved.as_ref().map(|(file, _)| file));
    let has_none = saved
        .as_ref()
        .is_some_and(|(_, saved)| saved.work.is_empty() && saved.education.is_empty());
    let (look, size) = if goes_on {
        (Look::Main, Size::Big)
    } else {
        (Look::Plain, Size::Medium)
    };
    rsx! {
        p { class: "soft",
            if has_none {
                "Many companies ask for these in fields of their own. Your resume did not say, so add them here."
            } else if is_new {
                "Read from your resume. Many companies ask for these in fields of their own, so check them and change what is wrong."
            } else {
                "Companies that ask for these in fields of their own get them from here."
            }
            if lacks_a_month(&now.read().document) {
                " Add the month where there is only a year."
            }
        }
        div { class: "worked",
            h3 { "Work" }
            Entries { form, list: List::Work }
            h3 { "Education" }
            Entries { form, list: List::Education }
            Skills { form, path: "skills.0.keywords" }
            PutBack { form }
            Trouble { words: checking.trouble.cloned() }
            if goes_on || is_new || is_touched {
                div { class: "btns",
                    Button { look, size, busy: checking.is_busy().then_some("Saving"), onclick: save,
                        if goes_on {
                            "Save and go on"
                        } else if is_new && !is_touched {
                            "These are right"
                        } else {
                            "Save work and education"
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Work;
    use resume::background_of;

    fn from(date: &str) -> ResumeDocument {
        ResumeDocument {
            work: vec![Work {
                start_date: Some(date.into()),
                ..Work::default()
            }],
            ..ResumeDocument::default()
        }
    }

    #[test]
    fn a_month_is_asked_for_where_a_job_has_a_year_alone() {
        assert!(lacks_a_month(&from("2021")));
        assert!(!lacks_a_month(&from("2021-03")));
        assert!(!lacks_a_month(&ResumeDocument::default()));
    }

    #[test]
    fn skills_can_still_be_written_once_it_was_saved_without() {
        let document = background_of(from("2021-03"));
        let mut now = tidied(&Editing {
            document: document.clone(),
            ..Editing::default()
        });
        assert_eq!(now.document, document, "nothing was changed");
        now.write("skills.0.keywords", &["Rust"]);
        assert_eq!(now.document.skills[0].keywords, ["Rust"]);
    }

    #[test]
    fn what_was_left_in_the_tab_is_of_one_pdf() {
        let [this, other] = ["2026-12-28T10:00:00.000Z", "2026-12-28T11:00:00.000Z"].map(Time::new);
        let kept = serde_json::to_string(&(&this, from("2021-03"))).unwrap();
        assert_eq!(left_over(Some(&kept), &this), Some(from("2021-03")));
        for (kept, of) in [(Some(&kept[..]), &other), (Some("{"), &this), (None, &this)] {
            assert_eq!(left_over(kept, of), None);
        }
    }
}
