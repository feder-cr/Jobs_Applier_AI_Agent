//! The resume that goes with applications: dropped here, read again, replaced or taken away.
use crate::data::person::{Pdf, delete_resume, refuses, upload_resume};
use crate::when::use_now;
use contract::{ApiError, Profile, ResumeFile};
use dioxus::html::{FileData, HasFileData};
use dioxus::prelude::*;
use rules::words::file_size;
use ui::{Button, ButtonLink, Dialog, Drop, Icon, Look, Sign, Size, Trouble, say, use_act, use_device};

const KINDS: &str = "application/pdf,.pdf";

#[component]
pub fn ResumeCard(
    resume: Option<ResumeFile>,
    /// Choosing one is the next step of this page.
    #[props(default = true)]
    first: bool,
    /// The page goes on with what was read, and says so itself.
    #[props(default)]
    goes_on: bool,
    /// The profile, with what was read from the new one.
    onprofile: EventHandler<Profile>,
) -> Element {
    let device = use_device();
    let now = use_now();
    let sending = use_act();
    let deleting = use_act();
    let mut trouble = use_signal(|| None::<String>);
    let mut asks = use_signal(|| false);
    let is_new = resume.is_none();
    let take = use_callback(move |file: FileData| {
        spawn(async move {
            if sending.is_busy() {
                return;
            }
            let name = file.name();
            if let Some(why) = refuses(&name, file.size()) {
                return trouble.set(Some(why.to_owned()));
            }
            trouble.set(None);
            let sent = sending.run(async {
                let unread = |_| ApiError::new(0, "unread", "This file could not be opened. Choose it once more.");
                let bytes = file.read_bytes().await.map_err(unread)?.into();
                upload_resume(Pdf { name, bytes }).await.map_err(Into::into)
            });
            match sent.await {
                Ok(profile) => {
                    match is_new {
                        true if goes_on => {}
                        true => say("Resume read. What it says is filled in for you."),
                        false => say("Resume replaced."),
                    }
                    onprofile.call(profile);
                }
                Err(refusal) => trouble.set(Some(refusal.message)),
            }
        });
    });
    let choose = move |_| {
        let chosen = device.choose_file(KINDS);
        async move {
            if let Some(file) = chosen.await {
                take.call(file);
            }
        }
    };
    let delete = move |()| {
        spawn(async move {
            if deleting.is_busy() {
                return;
            }
            let answer = deleting.run(async { delete_resume().await.map_err(Into::into) }).await;
            asks.set(false);
            trouble.set(answer.as_ref().err().map(|refusal| refusal.message.clone()));
            if let Ok(profile) = answer {
                onprofile.call(profile);
            }
        });
    };
    let Some(ResumeFile {
        file_name,
        bytes,
        uploaded_at,
    }) = resume
    else {
        return rsx! {
            Drop { name: "Your resume, as a PDF", kinds: KINDS, onfile: take,
                b {
                    if sending.is_busy() {
                        span { role: "status", "Reading your resume" }
                    } else {
                        span { class: "by-mouse", "Drop your resume here" }
                        span { class: "by-touch", "Add your resume" }
                    }
                }
                span { class: "soft", "A PDF of up to 4 MB. Your details are read from it." }
                span { class: if first { "btn btn-main btn-big" } else { "btn btn-big" }, "Choose a file" }
            }
            Trouble { words: trouble() }
            p { class: "soft gap",
                "No PDF you are proud of? "
                Link { class: "link", to: "/resume", "Write your resume here" }
            }
        };
    };
    rsx! {
        div {
            class: "file",
            ondragover: move |event| event.prevent_default(),
            ondrop: move |event| {
                event.prevent_default();
                if let Some(file) = event.files().into_iter().next() {
                    take.call(file);
                }
            },
            Icon { sign: Sign::File }
            span {
                b {
                    a { class: "link", href: "/profile/resume.pdf", target: "_blank", rel: "noopener", "{file_name}" }
                }
                span { class: "soft", "{file_size(bytes)}, added {now.ago(&uploaded_at)}" }
            }
            ButtonLink { to: "/resume", look: Look::Bare, "Edit" }
            Button { look: Look::Bare, onclick: move |_| asks.set(true), "Delete" }
            Button { busy: sending.is_busy().then_some("Reading it"), onclick: choose, "Replace" }
        }
        Trouble { words: trouble() }
        Dialog {
            id: "delete-resume",
            open: asks(),
            title: "Delete your resume?",
            onclose: move |()| asks.set(false),
            onsubmit: delete,
            foot: rsx! {
                Button { look: Look::Bad, size: Size::Big, submit: true, busy: deleting.is_busy().then_some("Deleting it"), "Delete it" }
                Button { size: Size::Big, onclick: move |_| asks.set(false), "Keep it" }
            },
            p { "AIHawk cannot apply for you until you upload another. Versions made from it are deleted too. What companies already received stays with them." }
        }
    }
}
