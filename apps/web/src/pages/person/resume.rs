//! The resume that goes with applications: dropped here, read again, replaced or taken away.
use crate::data::person::{Pdf, delete_resume, upload_resume};
use crate::pages::given::{Given, forget};
use crate::when::use_now;
use contract::{ApiError, Profile, ResumeFile};
use dioxus::html::{FileData, HasFileData};
use dioxus::prelude::*;
use rules::words::file_size;
use ui::device::Later;
use ui::{Button, ButtonLink, Dialog, Drop, Icon, Look, Sign, Size, Trouble, say, use_act, use_device};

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
    let tab = device.clone();
    // With the name of the file when nobody chose it here.
    let send = use_callback(move |(pdf, kept): (Later<Result<Pdf, ApiError>>, Option<String>)| {
        let tab = tab.clone();
        spawn(async move {
            if sending.is_busy() {
                return;
            }
            trouble.set(None);
            let sent = sending.run(async { upload_resume(pdf.await?).await.map_err(Into::into) });
            match sent.await {
                Ok(profile) => {
                    forget(&*tab);
                    match is_new {
                        true if goes_on => {}
                        true => say("Resume read. What it says is filled in for you."),
                        false => say("Resume replaced."),
                    }
                    onprofile.call(profile);
                }
                Err(refusal) => {
                    let which = kept.map(|name| format!("{name} is not in your account yet. "));
                    trouble.set(Some(which.unwrap_or_default() + &refusal.message));
                }
            }
        });
    });
    let take = use_callback(move |file: FileData| send.call((Box::pin(Pdf::from_file(file)), None)));
    let tab = device.clone();
    use_effect(move || {
        // They compared jobs with it before they signed in, and it did not get into the account then.
        let left = Given::kept(&*tab).filter(|_| is_new && goes_on);
        if let Some(pdf) = left.and_then(|given| given.file(&*tab)) {
            let name = pdf.name.clone();
            send.call((Box::pin(async { Ok(pdf) }), Some(name)));
        }
    });
    let choose = move |_| {
        let chosen = device.choose_file(Pdf::KINDS);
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
            Drop { name: "Your resume, as a PDF", kinds: Pdf::KINDS, onfile: take,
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
