//! What the jobs are compared with: the resume in the account, or for a visitor the one in this tab. Who has none sees the
//! place to add it over the list.
use super::asked::{Search, at, query_now};
use crate::data::Refusal;
use crate::data::jobs::{Facts, find, find_compared, job, job_compared, read_resume};
use crate::data::person::{Pdf, upload_resume};
use crate::pages::given::{Given, forget};
use contract::{ApiError, JobDetail, JobPage, ListingId, Profile};
use dioxus::html::FileData;
use dioxus::prelude::*;
use rules::links::REPOSITORY_URL;
use ui::{Act, Button, Drop, Icon, Look, News, Sign, Size, Trouble, say, tell_hawk, use_act, use_device};

/// How this page asks for jobs, so that each comes with how it fits.
#[derive(Clone, Copy, PartialEq)]
pub struct Compare {
    /// What a visitor gave this tab. Always None for who is signed in: the server knows theirs.
    pub given: Signal<Option<Given>>,
    /// The page is somebody's own, so it is never answered as a visitor's.
    pub mine: Option<bool>,
    reading: Act,
    trouble: Signal<Option<String>>,
    take: Callback<FileData>,
    remove: Callback<()>,
}

/// What came of a file.
enum Added {
    Given(Given),
    InAccount(Box<Profile>),
}

/// `onsearch` when the jobs are to be compared anew: with the search that the resume makes, or None for the one that is there.
/// `onprofile` when the resume is in the account of who is signed in.
pub fn use_compare(is_visitor: bool, onsearch: Callback<Search>, onprofile: Callback<Profile>) -> Compare {
    let device = use_device();
    let mut given = use_signal(|| None::<Given>);
    let mut trouble = use_signal(|| None);
    let reading = use_act();

    let tab = device.clone();
    use_effect(move || {
        // Only the browser knows of it, so the page is drawn without it first.
        if let Some(kept) = Given::kept(&*tab).filter(|_| is_visitor) {
            given.set(Some(kept));
            onsearch.call(None);
        }
    });
    let tab = device.clone();
    let take = use_callback(move |file: FileData| {
        let tab = tab.clone();
        spawn(async move {
            if reading.is_busy() {
                return;
            }
            trouble.set(None);
            tell_hawk(News::Looking);
            let read = reading.run(async {
                let pdf = Pdf::from_file(file).await?;
                if !is_visitor {
                    let profile = upload_resume(pdf).await.map_err(ApiError::from)?;
                    forget(&*tab);
                    return Ok(Added::InAccount(profile.into()));
                }
                let (file_name, bytes) = (pdf.name.clone(), pdf.bytes.clone());
                let read = read_resume(pdf).await.map_err(ApiError::from)?;
                let given = Given { file_name, read };
                given.keep(&*tab, &bytes);
                Ok(Added::Given(given))
            });
            match read.await {
                Ok(Added::Given(now)) => {
                    // Without a title in it the search they look at stays, and the box asks for one.
                    let search = now.search();
                    given.set(Some(now));
                    onsearch.call(search);
                }
                Ok(Added::InAccount(profile)) => {
                    say("Resume read. What it says is filled in for you.");
                    onprofile.call(*profile);
                }
                Err(refusal) => {
                    tell_hawk(News::Nothing);
                    trouble.set(Some(refusal.message));
                }
            }
        });
    });
    let tab = device.clone();
    let remove = use_callback(move |()| {
        let removed = given.take();
        forget(&*tab);
        trouble.set(None);
        onsearch.call(None);
        // The search that it made goes with it. One that was changed since then is their own.
        if removed.is_some_and(|given| query_now().is_some_and(|now| given.made(&now))) {
            navigator().replace(at(&None, None));
        }
    });
    Compare {
        given,
        mine: (!is_visitor).then_some(true),
        reading,
        trouble,
        take,
        remove,
    }
}

impl Compare {
    fn facts(self) -> Option<Facts> {
        self.given.peek().as_ref().map(|given| given.read.facts.clone())
    }

    pub async fn find(self, search: Search, cursor: Option<String>) -> Result<JobPage, Refusal> {
        match self.facts() {
            Some(resume) => find_compared(search, cursor, resume).await,
            None => find(search, cursor, self.mine).await,
        }
    }

    pub async fn job(self, id: ListingId) -> Result<JobDetail, Refusal> {
        match self.facts() {
            Some(resume) => job_compared(id, resume).await,
            None => job(id, self.mine).await,
        }
    }
}

/// Over the first job, for who has no resume in an account.
#[component]
pub fn ResumeBox(
    compare: Compare,
    is_visitor: bool,
    /// Titles are looked for, from the resume or from the person.
    has_titles: bool,
    /// To the titles that are looked for.
    ontitles: EventHandler<()>,
) -> Element {
    if let Some(given) = (compare.given)() {
        return rsx! {
            div { class: "given",
                Icon { sign: Sign::File, small: true }
                if has_titles || given.search().is_some() {
                    p { class: "cut", "Compared with {given.file_name}" }
                } else {
                    p { "Your resume names no job title." }
                    Button { look: Look::Bare, size: Size::Small, onclick: move |_| ontitles.call(()), "Add a title" }
                }
                Button { look: Look::Bare, size: Size::Small, onclick: move |_| compare.remove.call(()),
                    "Remove"
                    span { class: "sr", " your resume" }
                }
            }
        };
    }
    let is_busy = compare.reading.is_busy();
    rsx! {
        div { class: "add-resume", "aria-busy": is_busy.then_some("true"),
            Drop { name: "Your resume, as a PDF", kinds: Pdf::KINDS, onfile: compare.take,
                span {
                    b { role: "status", if is_busy { "Reading your resume" } else { "See which jobs fit you" } }
                    span { class: "soft",
                        if is_visitor {
                            "Your resume is read to compare, and not kept. No account needed."
                        } else {
                            "Your resume is kept in your account, and goes with your applications."
                        }
                    }
                }
                span { class: "btn", "Add resume" }
            }
            Trouble { words: (compare.trouble)() }
            if is_visitor {
                p { class: "fine",
                    a { class: "link", href: "/privacy", "Privacy" }
                    a { class: "link", href: "/terms", "Terms" }
                    a { class: "link", href: REPOSITORY_URL, "GitHub" }
                }
            }
        }
    }
}
