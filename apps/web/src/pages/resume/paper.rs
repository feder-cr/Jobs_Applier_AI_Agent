//! The page that the words make, as the server draws it, a moment after the last key.
use super::words::place_of;
use crate::data::resume::{resume_pages, resume_pdf};
use contract::{ApiError, ResumeDocument, ResumeDraftInput, ResumeLook};
use dioxus::core::Task;
use dioxus::prelude::*;
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use resume::file_name_for;
use rules::answer::passes;
use rules::resume_form::places_of;
use rules::words::plural;
use std::time::Duration;
use ui::device::Download;
use ui::{Button, Look, Size, Trouble, use_act, use_device};

const PAUSE: Duration = Duration::from_millis(800);

/// What is drawn: a document in a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub document: ResumeDocument,
    pub look: ResumeLook,
}

impl Sheet {
    fn input(self) -> ResumeDraftInput {
        ResumeDraftInput {
            document: self.document,
            look: self.look,
            unsure: None,
            replaces: None,
        }
    }
}

/// An SVG as an address. A picture in an `img` runs nothing and fetches nothing, whatever is in it, and the content policy
/// needs no exception for it.
fn as_address(svg: &str) -> String {
    const PLAIN: &AsciiSet = &CONTROLS.add(b'"').add(b'#').add(b'%').add(b'<').add(b'>');
    format!("data:image/svg+xml,{}", utf8_percent_encode(svg, PLAIN))
}

/// When to ask again by itself. None when the words have to change first.
fn again_in(refusal: &ApiError) -> Option<Duration> {
    if refusal.code == "rate_limited" {
        let seconds = refusal.extra.retry_after_seconds;
        return Some(Duration::from_secs(
            seconds.and_then(|wait| wait.try_into().ok()).unwrap_or(20),
        ));
    }
    (refusal.status == 0 || passes(refusal)).then_some(Duration::from_secs(5))
}

#[derive(Default)]
struct Drawn {
    /// What the server was asked about last, and answered.
    of: Option<Sheet>,
    /// The last pages that could be drawn, as addresses.
    pages: Vec<String>,
    trouble: Option<ApiError>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Pages {
    drawn: Signal<Drawn>,
    wanted: Memo<Sheet>,
}

impl Pages {
    /// They show what is written now, or say why that cannot be drawn.
    fn is_current(self) -> bool {
        self.drawn.read().of.as_ref() == Some(&*self.wanted.read())
    }

    /// They show what is written now. Only that can be used and approved, because only that was seen.
    pub fn are_good(self) -> bool {
        self.is_current() && self.drawn.read().trouble.is_none()
    }

    pub fn trouble(self) -> Option<String> {
        self.drawn
            .read()
            .trouble
            .as_ref()
            .map(|refusal| refusal.message.clone())
    }
}

/// Draws at once when the page opens, and then with each pause in the writing. What was asked for before is given up, so
/// that no older page ever comes after a newer one.
pub fn use_pages(wanted: Memo<Sheet>) -> Pages {
    let mut drawn = use_signal(Drawn::default);
    let mut asking = use_signal(|| None::<Task>);
    let mut is_first = use_signal(|| true);
    use_effect(move || {
        let wanted = wanted();
        if let Some(older) = asking.write().take() {
            older.cancel();
        }
        // Back to the words before, which are there already.
        if drawn.peek().of.as_ref() == Some(&wanted) {
            return;
        }
        let wait = if is_first.replace(false) { Duration::ZERO } else { PAUSE };
        asking.set(Some(spawn(async move {
            dioxus_timers::sleep(wait).await;
            loop {
                let answer = resume_pages(wanted.clone().input()).await.map_err(ApiError::from);
                let mut now = drawn.write();
                now.of = Some(wanted.clone());
                let again = match answer {
                    Ok(pages) => {
                        now.pages = pages.iter().map(|page| as_address(page)).collect();
                        now.trouble = None;
                        None
                    }
                    Err(refusal) => {
                        let again = again_in(&refusal);
                        now.trouble = Some(refusal);
                        again
                    }
                };
                drop(now);
                let Some(wait) = again else { return };
                dioxus_timers::sleep(wait).await;
            }
        })));
    });
    Pages { drawn, wanted }
}

/// The paper itself, and in words what kept it from being drawn.
#[component]
pub fn Paper(
    pages: Pages,
    /// Goes to the place in the form where a letter stands that cannot be printed.
    onplace: Option<EventHandler<String>>,
) -> Element {
    let drawn = pages.drawn.read();
    let sheet = pages.wanted.read();
    let count = drawn.pages.len();
    let name = &sheet.document.basics.name;
    let characters = drawn
        .trouble
        .as_ref()
        .map(|refusal| &*refusal.extra.characters)
        .unwrap_or_default();
    let places = places_of(&sheet.document, characters);
    // The address of the account is there from the start.
    let is_empty = resume::texts(&sheet.document)
        .iter()
        .all(|(path, _)| path.ends_with("email"));
    let is_empty = is_empty && drawn.trouble.is_none();
    let whose = if name.is_empty() {
        "the resume".into()
    } else {
        format!("the resume of {name}")
    };
    rsx! {
        div { class: "paper-on",
            p { class: "sr", role: "status",
                if !pages.is_current() {
                    "Drawing"
                } else if drawn.trouble.is_none() {
                    {plural(i64::try_from(count).unwrap_or(0), "page")}
                }
            }
            Trouble { words: drawn.trouble.as_ref().map(|refusal| refusal.message.clone()) }
            if let Some(onplace) = onplace.filter(|_| !places.is_empty()) {
                p { class: "btns",
                    for path in places.into_iter().take(6) {
                        button {
                            key: "{path}",
                            class: "link",
                            r#type: "button",
                            onclick: {
                                let path = path.clone();
                                move |_| onplace.call(path.clone())
                            },
                            {place_of(&sheet.document, &path)}
                        }
                    }
                }
            }
            if count == 0 || is_empty {
                div { class: "paper",
                    if is_empty {
                        p { class: "paper-in", "What you write shows up here as the page a company reads." }
                    }
                }
            }
            for (at , page) in drawn.pages.iter().enumerate().filter(|_| !is_empty) {
                div { key: "{at}", class: if drawn.trouble.is_some() { "paper paper-old" } else { "paper" },
                    img { src: "{page}", alt: "Page {at + 1} of {count} of {whose}" }
                }
            }
            if count > 2 {
                p { class: "soft paper-says", "{count} pages. Most people who hire prefer one or two." }
            }
        }
    }
}

/// The same as a PDF, to keep.
#[component]
pub fn Keep(pages: Pages, #[props(default)] class: String) -> Element {
    let device = use_device();
    let act = use_act();
    let mut trouble = use_signal(|| None::<String>);
    let keep = move |_| {
        let device = device.clone();
        async move {
            if act.is_busy() {
                return;
            }
            let sheet = pages.wanted.peek().clone();
            let name = file_name_for(&sheet.document);
            let answer = act
                .run(async { resume_pdf(sheet.input()).await.map_err(ApiError::from) })
                .await;
            trouble.set(answer.as_ref().err().map(|refusal| refusal.message.clone()));
            if let Ok(bytes) = answer {
                device.save_file(Download {
                    name,
                    kind: "application/pdf".into(),
                    bytes,
                });
            }
        }
    };
    rsx! {
        if let Some(words) = trouble() {
            p { class: "wrong", role: "alert", "{words}" }
        }
        Button {
            look: Look::Bare,
            size: Size::Small,
            class,
            disabled: !pages.are_good(),
            busy: act.is_busy().then_some("Drawing it"),
            onclick: keep,
            "Download"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Extra;

    #[test]
    fn a_picture_is_one_address_that_nothing_in_it_can_leave() {
        let address = as_address("<svg viewBox=\"0 0 1 1\"><use href=\"#a\"/><!-- 100% é --></svg>");
        assert!(address.starts_with("data:image/svg+xml,%3Csvg viewBox=%220 0 1 1%22%3E"));
        assert!(!address.contains(['<', '>', '"', '#']));
        assert!(address.contains("100%25 %C3%A9"));
    }

    #[test]
    fn only_what_passes_by_itself_is_asked_for_again() {
        let refused = |status, code: &str, wait| {
            again_in(&ApiError::new(status, code, "").with(Extra {
                retry_after_seconds: wait,
                ..Extra::default()
            }))
        };
        assert_eq!(refused(0, "unreached", None), Some(Duration::from_secs(5)));
        assert_eq!(refused(503, "unavailable", None), Some(Duration::from_secs(5)));
        assert_eq!(refused(429, "rate_limited", Some(42)), Some(Duration::from_secs(42)));
        assert_eq!(refused(429, "rate_limited", None), Some(Duration::from_secs(20)));
        assert_eq!(refused(422, "cannot_print", None), None);
        assert_eq!(refused(422, "resume_too_long", None), None);
    }
}
