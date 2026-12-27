//! The other pages, as far as they show the parts together.
use crate::Page;
use crate::desk::logo;
use dioxus::prelude::*;
use std::time::Duration;
use ui::*;

#[component]
pub fn Other(name: String) -> Element {
    match name.as_str() {
        "applications" => rsx! { Review { ready: false, open: false } },
        "review" => rsx! { Review { ready: false, open: true } },
        "review-ready" => rsx! { Review { ready: true, open: true } },
        "sent" => rsx! { Sent {} },
        "applications-none" => rsx! { NoApplications {} },
        "inbox" => rsx! { Inbox { open: false } },
        "inbox-mail" => rsx! { Inbox { open: true } },
        "profile" => rsx! { Profile {} },
        "ai" => rsx! { Ai {} },
        "ai-connected" => rsx! { AiConnected {} },
        "account" => rsx! { Account { asks: false } },
        "account-delete" => rsx! { Account { asks: true } },
        "you" => rsx! { You {} },
        "setup" => rsx! { Setup { now: 1 } },
        "setup-details" => rsx! { Setup { now: 2 } },
        "setup-search" => rsx! { Setup { now: 3 } },
        "sign-in" => rsx! { SignIn {} },
        "sign-in-code" => rsx! { SignInCode {} },
        _ => rsx! { NotFound {} },
    }
}

/// A page of one column. The way back is for a phone.
#[component]
fn One(#[props(default = true)] back: bool, children: Element) -> Element {
    rsx! {
        main { class: "one", id: "page",
            div { class: "one-in",
                if back {
                    Back { to: Place::You.path(), "You" }
                }
                {children}
            }
        }
    }
}

type Line = (
    &'static str,
    &'static str,
    &'static str,
    Mark,
    &'static str,
    &'static str,
);
#[rustfmt::skip]
const PARTS: [(&str, &[Line]); 4] = [
    ("Your turn", &[
        ("Senior Backend Engineer", "Halcyon Labs", "2 days left", Mark::Turn, "2 questions left", "/review"),
        ("Platform Engineer", "Brightwater", "4 days left", Mark::Turn, "Ready to review", "/review-ready"),
        ("Software Engineer, Backend", "Tessera", "6 days left", Mark::Turn, "Ready to review", "/review-ready"),
        ("Backend Engineer, Search", "Larkfield", "7 days left", Mark::Turn, "3 questions left", "/review"),
    ]),
    ("Under way", &[
        ("Senior Platform Engineer", "Saltmarsh", "1 min", Mark::Work, "Filling in the form", "/applications"),
        ("Backend Engineer", "Oakline", "2 min", Mark::Work, "Sending", "/applications"),
    ]),
    ("Sent", &[
        ("Python Engineer", "Juniper9", "Yesterday", Mark::Sure, "Confirmed", "/applications"),
        ("Backend Engineer, Maps", "Saltmarsh", "2 days", Mark::Maybe, "May have arrived", "/applications"),
        ("Backend Engineer, Data Products", "Vireo", "3 days", Mark::Sent, "Sent", "/applications"),
        ("Go Engineer", "Kestrel", "5 days", Mark::Sure, "Confirmed", "/applications"),
    ]),
    ("Not sent, not charged", &[
        ("Backend Engineer", "Harrow", "6 days", Mark::Not, "Job closed", "/applications"),
        ("Senior Engineer, Core", "Plumb", "8 days", Mark::Not, "You said no", "/applications"),
    ]),
];

#[component]
fn Applications(state: Option<(Mark, &'static str)>) -> Element {
    let is_sent = state.is_some_and(|(mark, _)| mark == Mark::Work);
    let first = PARTS[0].1[0];
    let line = move |(title, company, when, mark, words, to): Line, open: bool| {
        let (mark, words) = state.filter(|_| open).unwrap_or((mark, words));
        rsx! {
            Row {
                key: "{title} {company}",
                to,
                title,
                company,
                logo: logo(company),
                when: if open && is_sent { "now" } else { when },
                end: rsx! { State { mark, "{words}" } },
                open,
            }
        }
    };
    rsx! {
        section { class: "list", "aria-label": "Applications",
            header { class: "list-head",
                h1 { "Applications" }
            }
            div { class: "list-body",
                for (part , (name , lines)) in PARTS.iter().enumerate() {
                    Group { key: "{name}", name: *name,
                        if part == 1 && is_sent {
                            {line(first, true)}
                        }
                        for one in lines.iter().filter(|one| !is_sent || **one != first) {
                            {line(*one, *one == first)}
                        }
                    }
                }
            }
        }
    }
}

const WHY: &str = "Your team keeps lab bookings running for people who cannot wait. I did the same for freight at Marlin, through three peak seasons, and I would like to do it where it helps research.";
#[rustfmt::skip]
const FILLED: [(&str, &str, &str); 10] = [
    ("First name", "Ada", ""),
    ("Last name", "Rossi", ""),
    ("Email", "ada.rossi@inbox.example.com", "Your AIHawk address"),
    ("Phone", "+49 30 23125 014", ""),
    ("Resume", "Ada-Rossi.pdf", ""),
    ("LinkedIn profile", "linkedin.com/in/ada-rossi-example", ""),
    ("Are you allowed to work in Germany?", "Yes", ""),
    ("Will you need sponsorship for a work permit?", "No", ""),
    ("Years of experience with Python", "6", "Counted from your resume"),
    ("How did you hear about this job?", "Company website", "As you said last time"),
];
/// A press that lands so soon after the last answer was meant for the answer.
const GUARD: Duration = Duration::from_millis(700);

/// The form to read. Its foot has one yellow button: to the next open question, and then to send.
#[component]
fn Review(ready: bool, open: bool) -> Element {
    let mut notice = use_signal(|| if ready { "1 month" } else { "" });
    let mut why = use_signal(|| if ready { WHY.to_owned() } else { String::new() });
    let left = use_memo(move || usize::from(notice().is_empty()) + usize::from(why.read().trim().is_empty()));
    let mut does = use_signal(|| if ready { Does::Sit } else { Does::LookUp });
    let mut is_guarded = use_signal(|| false);
    let mut was = use_signal(move || *left.peek());
    use_effect(move || {
        let had = was.replace(left());
        if left() == 0 && had > 0 {
            does.set(Does::Hop);
            is_guarded.set(true);
            spawn(async move {
                dioxus_timers::sleep(GUARD).await;
                is_guarded.set(false);
            });
        } else if left() > 0 {
            does.set(Does::LookUp);
        }
    });
    let flight = use_flight();
    let device = use_device();
    let submit = move |event: FormEvent| {
        event.prevent_default();
        let next = if notice.peek().is_empty() {
            "input[name=notice]"
        } else {
            "#why"
        };
        if *left.peek() > 0 {
            return device.focus(next);
        }
        if *is_guarded.peek() || flight.is_away() {
            return;
        }
        spawn(async move {
            flight.carry_off(64).await;
            navigator().push(Page::Other { name: "sent".into() });
        });
    };
    let count = why.read().chars().count();
    let state = match left() {
        0 => (Mark::Turn, "Ready to send"),
        1 => (Mark::Turn, "1 question left"),
        _ => (Mark::Turn, "2 questions left"),
    };
    rsx! {
        main { class: "two", id: "page",
            Applications { state }
            form {
                class: if open { "pane is-open" } else { "pane" },
                class: if flight.is_away() { "is-leaving" },
                "aria-labelledby": "form-title",
                onsubmit: submit,
                Back { to: Place::Applications.path(), "Applications" }
                div { class: "pane-in",
                    PaneHead {
                        id: "form-title",
                        title: "Senior Backend Engineer",
                        company: "Halcyon Labs",
                        logo: logo("Halcyon Labs"),
                        go: rsx! { Go { to: "/jobs", "Read the job" } },
                        facts: vec![(Sign::File, "Goes with Ada-Rossi.pdf".to_owned()), (Sign::When, "Waits for you until December 29".to_owned())],
                    }
                    section { class: "asks", "aria-label": "Questions for you",
                        fieldset { class: "ask",
                            legend {
                                if notice().is_empty() { Dot {} }
                                "What is your notice period?"
                            }
                            div { class: "choices",
                                for one in ["None", "1 month", "2 months", "3 months"] {
                                    Choice { key: "{one}", name: "notice", value: one, checked: notice() == one, onchange: move |_| notice.set(one), "{one}" }
                                }
                            }
                        }
                        div { class: "ask",
                            label { class: "q", r#for: "why",
                                if why.read().trim().is_empty() { Dot {} }
                                "Why do you want to work at Halcyon Labs?"
                            }
                            Lines {
                                id: "why",
                                rows: "4",
                                maxlength: "1000",
                                placeholder: "Two or three sentences are enough",
                                value: why(),
                                oninput: move |text| why.set(text),
                            }
                            div { class: "ask-foot",
                                Button { onclick: move |_| why.set(WHY.into()), "Draft it with Claude" }
                                span { if count == 0 { "1,000 characters left" } else { "{1000 - count} characters left" } }
                            }
                        }
                    }
                    section { class: "filled", "aria-labelledby": "filled-title",
                        h3 { class: "part-title", id: "filled-title", "Filled in for you" }
                        p { class: "soft", "From your resume and profile. Press a line to change it." }
                        dl { class: "facts",
                            for (asks , says , from) in FILLED {
                                div { key: "{asks}",
                                    dt { "{asks}" }
                                    dd {
                                        button { class: "change", r#type: "button",
                                            "{says}"
                                            Icon { sign: Sign::Pen }
                                            span { class: "sr", ". Change" }
                                        }
                                    }
                                    if !from.is_empty() {
                                        dd { class: "from", "{from}" }
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "act",
                    div { class: "act-in",
                        Button { look: Look::Main, size: Size::Big, submit: true, if left() == 0 { "Send application" } else { "Next question" } }
                        Perch { flight, does: does() }
                        p { class: "act-say", role: "status",
                            b { match left() { 0 => "All answered", 1 => "1 question left", _ => "2 questions left" } }
                            span { if left() == 0 { "This is the yes. It uses 1 of your 15." } else { "Nothing is sent before your yes." } }
                        }
                        Button { look: Look::Bare, "Don’t send" }
                    }
                }
            }
        }
    }
}

#[component]
fn Sent() -> Element {
    let device = use_device();
    use_effect(move || device.focus(".sent h2"));
    rsx! {
        main { class: "two", id: "page",
            Applications { state: (Mark::Work, "Sending") }
            section { class: "pane is-open", "aria-label": "Senior Backend Engineer at Halcyon Labs",
                Back { to: Place::Applications.path(), "Applications" }
                div { class: "pane-in sent",
                    Hawk { size: 72, does: Does::Land }
                    h2 { tabindex: "-1", "On its way to Halcyon Labs" }
                    p { class: "lead", "You see here what becomes of it. If it does not arrive, it is not charged." }
                    div { class: "btns",
                        ButtonLink { to: "/review-ready", look: Look::Main, size: Size::Big, "Next form: Brightwater" }
                        ButtonLink { to: "/jobs", size: Size::Big, "Back to jobs" }
                    }
                    section { class: "then",
                        h3 { class: "part-title", "What happens" }
                        ol { class: "story",
                            for (mark , words , when) in [(Mark::Sent, "The form was filled in", "Today, 8:51 AM"), (Mark::Sent, "You answered 2 questions and said yes", "Today, 9:12 AM"), (Mark::Work, "It is being sent to Halcyon Labs", "now")] {
                                li { key: "{words}",
                                    State { mark, "" }
                                    span { "{words}" }
                                    span { class: "soft", "{when}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn NoApplications() -> Element {
    rsx! {
        main { class: "one-empty", id: "page",
            Empty { title: "No applications yet", name: "Applications",
                p { "Pick the jobs you want. Their forms come here, filled in, and wait for you to read them before anything is sent." }
                div { class: "btns", ButtonLink { to: "/jobs", look: Look::Main, size: Size::Big, "Find jobs" } }
            }
        }
    }
}

#[component]
fn NotFound() -> Element {
    rsx! {
        main { class: "one-empty", id: "page",
            Empty { title: "There is no page here", does: Does::LookAround,
                p { "The address may be mistyped, or what was here is gone." }
                div { class: "btns", ButtonLink { to: "/jobs", look: Look::Main, size: Size::Big, "Find jobs" } }
            }
        }
    }
}

/// Who wrote, the company, its age, what it is about, and what it waits for.
type Mail = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<(Mark, &'static str)>,
);
#[rustfmt::skip]
const MAIL: [Mail; 5] = [
    ("Kestrel", "Kestrel", "1 h", "A first call about Go Engineer", Some((Mark::Turn, "Waits for you"))),
    ("Oakline Careers", "Oakline", "5 h", "Your code is 402 118", Some((Mark::Sent, "Used"))),
    ("Juniper9", "Juniper9", "Yesterday", "We have your application", None),
    ("Vireo", "Vireo", "3 days", "Backend Engineer, Data Products", None),
    ("jobs@careers.kestrel.example", "Kestrel", "5 days", "Your application has been received", None),
];

#[component]
fn Inbox(open: bool) -> Element {
    rsx! {
        main { class: "two", id: "page",
            section { class: "list", "aria-label": "Messages",
                header { class: "list-head",
                    h1 { "Inbox" }
                }
                p { class: "list-note",
                    span {
                        "Companies write to"
                        br {}
                        b { "ada.rossi@inbox.example.com" }
                    }
                    CopyButton { words: "ada.rossi@inbox.example.com", look: Look::Bare, size: Size::Small }
                }
                div { class: "list-body",
                    ul { class: "rows",
                        for (at , (from , company , when , subject , state)) in MAIL.into_iter().enumerate() {
                            Row {
                                key: "{at}",
                                to: "/inbox-mail",
                                title: from,
                                company,
                                logo: logo(company),
                                when,
                                says: subject.to_owned(),
                                end: state.map(|(mark, words)| rsx! { State { mark, "{words}" } }),
                                open: at == 0,
                            }
                        }
                    }
                }
            }
            article { class: if open { "pane is-open" } else { "pane" }, "aria-labelledby": "mail-title",
                Back { to: Place::Inbox.path(), "Inbox" }
                div { class: "pane-in",
                    PaneHead {
                        id: "mail-title",
                        title: "A first call about Go Engineer",
                        company: "Kestrel",
                        logo: logo("Kestrel"),
                        go: rsx! { Go { to: "/applications", "Your application" } },
                        facts: vec![(Sign::Inbox, "talent@careers.kestrel.example".to_owned()), (Sign::When, "Today, 8:45 AM".to_owned())],
                    }
                    div { class: "mail-do",
                        ButtonLink { to: "https://example.com", new_tab: true, look: Look::Main, size: Size::Big,
                            "Pick a time"
                            Icon { sign: Sign::Out, small: true }
                        }
                        p { class: "soft", "Opens careers.kestrel.example" }
                    }
                    div { class: "prose mail",
                        p { "Hello Ada," }
                        p { "Thank you for applying. We would like to talk for 30 minutes about what you built at Marlin Freight, and about what the job is like day to day." }
                        p {
                            "Pick a time that suits you: "
                            a { class: "link", href: "https://example.com", "careers.kestrel.example/book/ada-rossi" }
                        }
                        p { "If none of them works, answer with two that do." }
                        p {
                            "Ines Okafor"
                            br {}
                            "Engineering, Kestrel"
                        }
                    }
                }
            }
        }
    }
}

const LANDS: [&str; 6] = [
    "Germany",
    "Italy",
    "Netherlands",
    "Portugal",
    "United Kingdom",
    "United States",
];

fn options(words: &[&str]) -> Vec<(String, String)> {
    words
        .iter()
        .map(|word| ((*word).to_owned(), (*word).to_owned()))
        .collect()
}

#[component]
fn Details(short: bool) -> Element {
    let mut land = use_signal(|| "Germany".to_owned());
    let own = "Forms get your AIHawk address instead, so that you read the answers here.";
    let typed = |_| {};
    rsx! {
        div { class: "form",
            Field { id: "first-name", label: "First name", value: "Ada", oninput: typed, autocomplete: "given-name" }
            Field { id: "last-name", label: "Last name", value: "Rossi", oninput: typed, autocomplete: "family-name" }
            Field { id: "email", label: "Email", value: "ada.rossi@example.com", oninput: typed, kind: "email", hint: own, whole: true, autocomplete: "email" }
            Field { id: "phone", label: "Phone, with country code", value: "+49 30 23125 014", oninput: typed, kind: "tel", autocomplete: "tel" }
            Select { id: "country", label: "Country you live in", options: options(&LANDS), value: land(), onchange: move |to| land.set(to) }
            Field { id: "city", label: "City", value: "Berlin", oninput: typed, autocomplete: "address-level2" }
            Field { id: "zip", label: "ZIP or postal code", value: "10999", oninput: typed, autocomplete: "postal-code" }
            if !short {
                Field { id: "linkedin", label: "LinkedIn", soft: "optional", value: "linkedin.com/in/ada-rossi-example", oninput: typed, kind: "url" }
                Field { id: "github", label: "GitHub", soft: "optional", value: "github.com/ada-rossi-example", oninput: typed, kind: "url" }
            }
        }
        fieldset { class: "work-in",
            legend { class: "label", "Where you may work" }
            p { class: "soft", "Almost every form asks this. AIHawk answers it with what you say here, and asks you about any other country." }
            div { class: "where",
                Select { id: "w-1", label: "Country", unnamed: true, options: options(&LANDS), value: "Germany", onchange: typed }
                div { class: "grow",
                    Select { id: "w-2", label: "Your permission to work there", unnamed: true, options: options(&["I may work there", "I need sponsorship"]), value: "I may work there", onchange: typed }
                }
                button { class: "x", r#type: "button", "aria-label": "Take out Germany", Cross {} }
            }
            Button { "Add a country" }
        }
    }
}

#[component]
fn Profile() -> Element {
    rsx! {
        One {
            h1 { "Profile" }
            p { class: "lead", "What goes into every application. Change it whenever you like." }
            section {
                h2 { "Resume" }
                div { class: "file",
                    Icon { sign: Sign::File }
                    span {
                        b { "Ada-Rossi.pdf" }
                        span { class: "soft", "79 KB, added 9 days ago" }
                    }
                    ButtonLink { to: "/resume", look: Look::Bare, "Edit" }
                    Button { "Replace" }
                }
            }
            section {
                h2 { "Your details" }
                Details { short: false }
            }
            section {
                h2 { "Mail" }
                p { class: "soft", "Companies write to you at this address, and you read it in your Inbox." }
                div { class: "file mail-at",
                    Icon { sign: Sign::Inbox }
                    span {
                        b { "ada.rossi@inbox.example.com" }
                    }
                    CopyButton { words: "ada.rossi@inbox.example.com" }
                }
            }
            div { class: "save",
                Button { look: Look::Main, size: Size::Big, "Save" }
                p { class: "soft", "What was sent before stays as it was." }
            }
        }
    }
}

#[component]
fn Gets() -> Element {
    rsx! {
        section {
            h2 { "What it gets, and when" }
            p { class: "soft", "Nothing goes to your AI until you press the button for it." }
            table { class: "gets",
                thead {
                    tr {
                        th { scope: "col", "You press" }
                        th { scope: "col", "It reads" }
                        th { scope: "col", "You get" }
                    }
                }
                tbody {
                    for (press , reads , get) in [("Score jobs", "Your resume, and the jobs", "How well each fits, and why"), ("Tailor resume", "Your resume without your name and contact, and the job", "A version for that job, to approve or not"), ("Draft answers", "Your resume, your details and the open questions", "Answers, and where each comes from")] {
                        tr { key: "{press}",
                            th { scope: "row", "{press}" }
                            td { "data-is": "It reads", "{reads}" }
                            td { "data-is": "You get", "{get}" }
                        }
                    }
                }
            }
            p { "Questions about pay, your health or who you are stay with you." }
        }
    }
}

#[component]
fn Ai() -> Element {
    rsx! {
        One {
            h1 { "Bring your own AI" }
            p { class: "lead", "It scores jobs, fits your resume to one and drafts answers, on the plan you already pay for. AIHawk takes nothing for it." }
            ul { class: "things plans",
                Thing {
                    mark: rsx! { Logo { brand: Brand::Claude } },
                    name: rsx! { h2 { "Claude" } },
                    says: "Your Claude plan does the work, in Claude Code on your computer.",
                    end: rsx! { ButtonLink { to: "/ai-connected", size: Size::Big, "Connect Claude" } },
                }
                Thing {
                    mark: rsx! { Logo { brand: Brand::ChatGpt } },
                    name: rsx! { h2 { "ChatGPT" } },
                    says: "Your ChatGPT plan does the work, on your computer.",
                    end: rsx! { Button { size: Size::Big, "Connect ChatGPT" } },
                }
            }
            p { class: "soft", "It works without one too. AIHawk never sees your sign-in." }
            Gets {}
            p { class: "aside",
                "AIHawk also works inside Claude, ChatGPT, Codex and Cursor. "
                Link { class: "link", to: "/connect", "Connect an app" }
            }
        }
    }
}

#[component]
fn AiConnected() -> Element {
    rsx! {
        One {
            h1 { "Your AI is Claude" }
            p { class: "lead", "It scores jobs, fits your resume to one and drafts answers when you press the button for it." }
            section {
                h2 { "Connected now" }
                ul { class: "things",
                    Thing {
                        mark: rsx! { Logo { brand: Brand::Claude } },
                        name: rsx! { b { "ada-laptop" } },
                        says: "On, and using your Claude plan",
                        end: rsx! { Button { "Forget" } },
                    }
                    Thing {
                        mark: rsx! { Logo { brand: Brand::Claude } },
                        name: rsx! { b { "Claude, the app" } },
                        says: "Works in its own app, used 2 days ago",
                        end: rsx! { Button { "Disconnect" } },
                    }
                }
                p { class: "soft",
                    "Claude shows "
                    a { class: "link", href: "https://example.com", "what your plan used" }
                    " and lets you limit it."
                }
            }
            section {
                h2 { "Waits for you to press" }
                ul { class: "things",
                    Thing {
                        mark: rsx! { Icon { sign: Sign::Jobs } },
                        name: rsx! { b { "7 jobs are not scored yet" } },
                        says: "Your resume and the 7 jobs go to Claude",
                        end: rsx! { ButtonLink { to: "/jobs", "Score them" } },
                    }
                    Thing {
                        mark: rsx! { Icon { sign: Sign::Resume } },
                        name: rsx! { b { "1 resume waits for your yes" } },
                        says: "Software Engineer, Backend at Tessera",
                        end: rsx! { ButtonLink { to: "/tailored", "Read it" } },
                    }
                }
            }
            Gets {}
            p { class: "aside",
                "Rather use ChatGPT? "
                Link { class: "link", to: "/ai", "Connect another plan" }
            }
        }
    }
}

#[component]
fn Account(asks: bool) -> Element {
    let mut open = use_signal(|| false);
    use_effect(move || open.set(asks));
    let mut typed = use_signal(String::new);
    rsx! {
        One {
            h1 { "Account" }
            p { class: "lead", "You are signed in as ada.rossi@example.com." }
            section {
                h2 { "How it looks" }
                div { class: "line-switch plain",
                    span { "Dark mode" }
                    DarkSwitch { class: "switch-btn", aria_label: "Dark mode" }
                }
                Trouble { words: use_dark().trouble() }
            }
            section {
                h2 { "Signed in as you" }
                p { class: "soft", "Everything that can use AIHawk as you. Sign out what you do not know." }
                ul { class: "things",
                    for (sign , name , says) in [(Sign::Laptop, "This browser", "Used now, added 9 days ago"), (Sign::Terminal, "AIHawk terminal on ada-laptop", "Used 5 hours ago, added 6 days ago"), (Sign::App, "Claude", "Not used yet, added 2 days ago")] {
                        Thing {
                            key: "{name}",
                            mark: rsx! { Icon { sign } },
                            name: rsx! { b { "{name}" } },
                            says,
                            end: rsx! { Button { "Sign out" } },
                        }
                    }
                }
            }
            section {
                h2 { "Your data" }
                p {
                    "AIHawk keeps your resume, your details, your inbox and your applications. The "
                    Link { class: "link", to: "/terms", "privacy policy" }
                    " says why, and who gets what."
                }
                p { class: "gap", "Deleting erases all of it. Your account stays, with the applications you bought. Companies keep what they already received." }
                Button { look: Look::Bad, onclick: move |_| open.set(true), "Delete my data" }
            }
        }
        Dialog {
            id: "delete",
            open: open(),
            title: "Delete everything about you?",
            onclose: move |()| open.set(false),
            onsubmit: move |()| open.set(false),
            foot: rsx! {
                Button { look: Look::Bad, size: Size::Big, submit: true, disabled: typed() != "delete my data", "Delete my data" }
                Button { size: Size::Big, onclick: move |_| open.set(false), "Keep it" }
            },
            p { "This cannot be undone. Applications that have not been sent yet are stopped, and stay used. One that is being sent right now may still reach the company. Your AIHawk address goes too, so companies can no longer write to you there." }
            Field { id: "typed", label: "Type “delete my data” to go on", value: typed(), oninput: move |to| typed.set(to), autocomplete: "off", autocapitalize: "none", "data-start": "true" }
        }
    }
}

#[component]
fn You() -> Element {
    let device = use_device();
    let places = [
        (Place::Packs, "15 applications left", "Buy a pack"),
        (Place::Profile, "Profile", ""),
        (Place::Ai, "Your AI", "Claude"),
        (Place::Connect, "Connect an app", ""),
        (Place::Account, "Account", ""),
    ];
    rsx! {
        One { back: false,
            h1 { "Ada Rossi" }
            p { class: "lead", "ada.rossi@example.com" }
            ul { class: "places",
                for (place , name , says) in places {
                    li { key: "{name}",
                        Link { class: "part-row", to: place.path(),
                            Icon { sign: place.sign() }
                            b { "{name}" }
                            span { class: "soft", "{says}" }
                            Icon { sign: Sign::Next, small: true }
                        }
                    }
                }
                li {
                    DarkSwitch { class: "part-row",
                        Icon { sign: Sign::Moon }
                        b { "Dark mode" }
                    }
                }
                li {
                    button { class: "part-row", r#type: "button", onclick: move |_| device.open("/sign-in"),
                        Icon { sign: Sign::Exit }
                        b { "Sign out" }
                    }
                }
            }
        }
    }
}

#[component]
fn Setup(now: usize) -> Element {
    let mut titles = use_signal(|| vec!["Backend Engineer".to_owned()]);
    let mut places = use_signal(|| vec!["Berlin".to_owned()]);
    let mut file = use_signal(String::new);
    use_effect(move || {
        if now > 1 {
            tell_hawk(News::Done)
        }
    });
    let how = |step: usize| match step.cmp(&now) {
        std::cmp::Ordering::Less => Progress::Done,
        std::cmp::Ordering::Equal => Progress::Now,
        std::cmp::Ordering::Greater => Progress::Later,
    };
    let again = |to: &'static str| move |()| _ = navigator().push(to);
    rsx! {
        One { back: false,
            h1 { "Set this up once" }
            p { class: "lead", "Every application needs your resume and your details. They are kept as you go, so you can leave and come back." }
            ol { class: "steps",
                Step { number: 1_usize, title: "Your resume", progress: how(1), says: "Ada-Rossi.pdf", onchange: again("/setup"),
                    Drop { name: "Your resume, as a PDF", kinds: "application/pdf", onfile: move |chosen: dioxus::html::FileData| file.set(chosen.name()),
                        b {
                            if file.read().is_empty() {
                                span { class: "by-mouse", "Drop your resume here" }
                                span { class: "by-touch", "Add your resume" }
                            } else {
                                "{file}"
                            }
                        }
                        span { class: "soft", "A PDF of up to 4 MB. Your details are read from it." }
                        span { class: "btn btn-main btn-big", "Choose a file" }
                    }
                    p { class: "soft gap",
                        "No PDF you are proud of? "
                        Link { class: "link", to: "/resume", "Write your resume here" }
                    }
                }
                Step { number: 2_usize, title: "Your details", progress: how(2), says: "Berlin, Germany", onchange: again("/setup-details"),
                    p { class: "soft", "Read from your resume. Check them, and change what is wrong." }
                    Details { short: true }
                    div { class: "btns", Button { look: Look::Main, size: Size::Big, submit: true, "Save and go on" } }
                }
                Step { number: 3_usize, title: "What you look for", progress: how(3), onchange: again("/setup-search"),
                    div { class: "form one-col",
                        div {
                            span { class: "label", "Job titles" }
                            Tags { label: "Job titles", add: "Add a title", sign: Sign::Search, words: titles(), onchange: move |all| titles.set(all) }
                            p { class: "hint", "Press Enter after each. Two or three close ones find the most." }
                        }
                        div {
                            span { class: "label", "Places" }
                            Tags { label: "Places", add: "Add a place", sign: Sign::Place, comma_belongs: true, words: places(), onchange: move |all| places.set(all) }
                            p { class: "hint", "A city, a state or a country. Without one, jobs from everywhere." }
                        }
                    }
                    div { class: "btns", ButtonLink { to: "/jobs", look: Look::Main, size: Size::Big, "Show jobs" } }
                }
            }
            p { class: "aside",
                Link { class: "link", to: "/jobs", "Look at jobs first" }
                ". Looking costs nothing and needs none of this."
            }
        }
    }
}

#[component]
fn SignIn() -> Element {
    let mut email = use_signal(String::new);
    let mut wrong = use_signal(|| None::<String>);
    let device = use_device();
    let submit = move |event: FormEvent| {
        event.prevent_default();
        if email.peek().contains('@') {
            navigator().push("/sign-in-code");
            return;
        }
        wrong.set(Some("That is not an email address.".into()));
        device.focus("#email");
    };
    rsx! {
        Alone {
            h1 { "Sign in with your email" }
            p { class: "lead", "New here or coming back, it is the same: we send you a code." }
            form { novalidate: true, onsubmit: submit,
                Field { id: "email", label: "Email", value: email(), wrong: wrong(), oninput: move |to| email.set(to), kind: "email", autocomplete: "email", placeholder: "you@example.com", required: true, "autofocus": true }
                Button { look: Look::Main, size: Size::Big, submit: true, "Email me a code" }
            }
            p { class: "fine",
                "By going on you accept the "
                Link { class: "link", to: "/terms", "terms" }
                " and the "
                Link { class: "link", to: "/terms", "privacy policy" }
                "."
            }
        }
    }
}

#[component]
fn SignInCode() -> Element {
    let mut code = use_signal(|| "4021".to_owned());
    rsx! {
        Alone { does: Does::LookDown,
            h1 { "Enter the code" }
            p { class: "lead",
                "We sent it to "
                b { "ada.rossi@example.com" }
                ". It works for 10 minutes."
            }
            form { onsubmit: move |event| event.prevent_default(),
                label { class: "label", r#for: "code", "Code" }
                input { class: "field code", id: "code", name: "code", inputmode: "numeric", autocomplete: "one-time-code", maxlength: "8", value: "{code}", autofocus: true, oninput: move |event| code.set(event.value()) }
                Button { look: Look::Main, size: Size::Big, submit: true, "Sign in" }
            }
            div { class: "under",
                Link { class: "link", to: "/sign-in", "Use another email" }
                span { "Send it again in 32 s" }
            }
        }
    }
}
