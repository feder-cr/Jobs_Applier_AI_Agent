//! How it works: what AIHawk does, what it costs and what it does not do, for whoever wants to know before they begin.
use super::frame::{Around, use_signed_in};
use super::window::{Try, Window, logo};
use crate::answer::PublicHead;
use dioxus::prelude::*;
use rules::offer::{FREE_APPLICATIONS, PRICE_CENTS, packs};
use rules::words::{dollars, number};
use ui::{Brand, CompanyLogo, Hawk, Icon, Logo, Mark, Sign, State};

/// Into the app, which opens on the jobs for everyone.
#[component]
fn Begin() -> Element {
    let says = if use_signed_in()? {
        "Open AIHawk"
    } else {
        "Look at the jobs"
    };
    rsx! {
        div { class: "btns",
            a { class: "btn btn-main btn-big", href: "/", {says} }
        }
    }
}

#[component]
pub fn About() -> Element {
    rsx! {
        PublicHead {
            title: "How it works · AIHawk",
            path: "/about",
            about: "AIHawk finds jobs that fit your resume, fills in each company’s own form, shows it to you, and sends it \
                    when you say so. What it does, what it costs, and what goes where.",
        }
        Around {
            main { id: "page",
                div { class: "wrap",
                    section { class: "hero",
                        div { class: "hero-words",
                            h1 { "The hawk does the forms. You press send." }
                            p {
                                "AIHawk finds jobs that fit your resume and fills in each company’s own form. You read it, change \
                                 what you like, and only then does it go."
                            }
                            Begin {}
                            p { class: "fine", "Looking needs no account. Your first {FREE_APPLICATIONS} applications are free." }
                        }
                        Try {}
                    }
                    section { id: "how",
                        Says { title: "Add your resume. See what fits.",
                            "Titles, places, pay, how fresh. Plain rules compare each job with your resume and say why it fits, or \
                             why not. Your own AI can judge them too."
                        }
                        Window {}
                    }
                    Fitted {}
                    Outcomes {}
                    Price {}
                    Talk {}
                    Asked {}
                    section { class: "last",
                        Hawk { size: 64 }
                        h2 { "Have a look first. It is free." }
                        Begin {}
                    }
                }
            }
        }
    }
}

#[component]
fn Says(title: &'static str, children: Element) -> Element {
    rsx! {
        div { class: "say-line",
            h2 { {title} }
            p { {children} }
        }
    }
}

/// One change to a resume, which can be left out.
#[component]
fn Edit(at: &'static str, was: Element, now: Element) -> Element {
    rsx! {
        li { class: "edit",
            label { class: "edit-top",
                input { class: "box", r#type: "checkbox", initial_checked: true }
                b { {at} }
                span { class: "soft edit-says", "Stays as it was" }
            }
            p { class: "was", {was} }
            p { class: "now", {now} }
        }
    }
}

#[component]
fn Fitted() -> Element {
    rsx! {
        section { class: "fitted",
            div {
                Says { title: "Your resume, fitted to one job",
                    "You see every change. Untick what should stay as it was."
                }
                ol { class: "edits",
                    Edit {
                        at: "What you do",
                        was: rsx! { "Backend Engineer" },
                        now: rsx! {
                            mark { "Software Engineer," }
                            " Backend"
                        },
                    }
                    Edit {
                        at: "Marlin Freight, first point",
                        was: rsx! {
                            del { "Worked on" }
                            " the booking system in Python and PostgreSQL, used by 340 shippers."
                        },
                        now: rsx! {
                            mark { "Built and ran parts of" }
                            " the booking system in Python and PostgreSQL, used by 340 shippers."
                        },
                    }
                    Edit {
                        at: "Marlin Freight, third point",
                        was: rsx! {
                            "Moved nightly price imports "
                            del { "from cron scripts to a queue" }
                            ", which cut late prices from 9 a week to 1."
                        },
                        now: rsx! {
                            "Moved nightly price imports "
                            mark { "to a RabbitMQ queue" }
                            ", which cut late prices from 9 a week to 1."
                        },
                    }
                }
            }
            div { class: "fitted-page", FittedPage {} }
        }
    }
}

/// The page of a resume as it goes out.
#[component]
fn FittedPage() -> Element {
    rsx! {
        div { class: "paper", role: "img", "aria-label": "Page 1 of the resume of Ada Rossi",
            div { class: "paper-in",
                header {
                    p { class: "p-name", "Ada Rossi" }
                    p {
                        mark { "Software Engineer, Backend" }
                    }
                    p { "Berlin, Germany | +49 30 23125 014 | ada.rossi@example.com" }
                    p { "linkedin.com/in/ada-rossi-example | github.com/ada-rossi-example" }
                }
                h4 { "Summary" }
                p {
                    "Backend engineer with six years in freight and port software. I like systems that people depend on at bad \
                     hours, and I write things down so that others can run them too."
                }
                h4 { "Experience" }
                p { class: "p-line",
                    b { "Backend Engineer" }
                    span { "Mar 2023 to Present" }
                }
                p {
                    i { "Marlin Freight, Berlin, Germany" }
                }
                ul {
                    li {
                        mark { "Built and ran parts of" }
                        " the booking system in Python and PostgreSQL, used by 340 shippers."
                    }
                    li { "Kept the rates service up through three peak seasons, with one incident in December 2024." }
                    li {
                        "Moved nightly price imports "
                        mark { "to a RabbitMQ queue" }
                        ", which cut late prices from 9 a week to 1."
                    }
                    li { "Wrote the on-call handbook that the team still uses." }
                }
                p { class: "p-line",
                    b { "Software Engineer" }
                    span { "Jun 2020 to Feb 2023" }
                }
                p {
                    i { "Tidepool Software, Genoa, Italy" }
                }
                ul {
                    li { "Built the scheduling service for small ports in Go, now running in 14 harbors." }
                    li { "Replaced a shared spreadsheet with an API that harbor masters use from their phones." }
                    li {
                        "Added tests to a legacy tide model before changing it, and found two errors from 2011."
                    }
                }
                h4 { "Education" }
                p { class: "p-line",
                    b { "MSc Computer Science" }
                    span { "Sep 2018 to May 2020" }
                }
                p {
                    i { "Example University of Genoa" }
                }
                p { "Grade: 108 / 110" }
                h4 { "Projects" }
                p { class: "p-line",
                    b { "tidetable" }
                    span { "2022" }
                }
                p { "Tide predictions as a small Go library, used by two sailing clubs." }
                h4 { "Skills" }
                p {
                    b { "Languages:" }
                    " Python, Go, SQL, TypeScript"
                }
                p {
                    b { "Systems:" }
                    " PostgreSQL, RabbitMQ, Docker, Terraform"
                }
                h4 { "Languages" }
                p { "Italian (Native), English (Fluent), German (B2)" }
            }
        }
    }
}

#[component]
fn Outcomes() -> Element {
    rsx! {
        section { class: "outcomes",
            div {
                h2 { "You say yes. It arrives, or it costs nothing." }
                p { "Each application tells you what became of it, in words." }
            }
            ul {
                for (mark , words , more) in [
                    (Mark::Turn, "Ready to review", "It waits a week for you. Then it is closed, not sent."),
                    (
                        Mark::Sure,
                        "Sent and confirmed",
                        "The company’s site said it has it. What was sent stays here to read.",
                    ),
                    (
                        Mark::Not,
                        "Not sent, not charged",
                        "The company closed this job before the application went out.",
                    ),
                    (
                        Mark::Maybe,
                        "May have arrived",
                        "Their site stopped answering at the last step. AIHawk says so, and does not send it twice.",
                    ),
                ] {
                    li {
                        h3 {
                            State { mark, {words} }
                        }
                        p { {more} }
                    }
                }
            }
        }
    }
}

/// "$6 for 100, $15 for 250 or $60 for 1,000"
fn prices() -> String {
    let prices: Vec<String> = packs()
        .iter()
        .map(|pack| format!("{} for {}", dollars(pack.amount_cents), number(pack.applications)))
        .collect();
    super::either(&prices)
}

#[component]
fn Price() -> Element {
    rsx! {
        section { class: "price", id: "price",
            h2 { class: "sr", "Price" }
            p { class: "big",
                "Looking costs nothing. Your first {FREE_APPLICATIONS} applications cost nothing. After that, each one is \
                 {PRICE_CENTS} cents."
            }
            p {
                "In packs: {prices()}. No subscription. One that fails is not charged, and neither is one you decide not to send."
            }
        }
    }
}

#[component]
fn Talk() -> Element {
    rsx! {
        section { class: "talk",
            div { class: "talk-in",
                h2 { "Or ask the app you already use" }
                p { "It finds, compares and prepares. Sending stays with you, on the form." }
                ul { class: "withs",
                    for (brand , name) in [
                        (Brand::Claude, "Claude"),
                        (Brand::ChatGpt, "ChatGPT"),
                        (Brand::Codex, "Codex"),
                        (Brand::Cursor, "Cursor"),
                    ] {
                        li {
                            Logo { brand }
                            {name}
                        }
                    }
                }
                p { class: "fine",
                    a { class: "link", href: "/connect", "Connect an app" }
                }
            }
            div { class: "said", role: "group", "aria-label": "An example",
                p { class: "you-say", "Find backend jobs in Berlin and prepare the two that fit best." }
                div { class: "it-says",
                    p { "18 jobs are open. These two fit best, and both forms are filled in:" }
                    ul { class: "takes",
                        for (company , title , more) in [
                            ("Northwind", "Backend Engineer", "Nothing left to answer"),
                            ("Halcyon Labs", "Senior Backend Engineer", "2 questions for you"),
                        ] {
                            li {
                                CompanyLogo { name: company, logo: logo(company) }
                                span {
                                    b { {title} }
                                    span { class: "soft", "{company}, Berlin. {more}" }
                                }
                            }
                        }
                    }
                    p { "Read them on aihawk.app and send them from there. I cannot send them for you." }
                }
            }
        }
    }
}

#[component]
fn Question(asks: &'static str, children: Element) -> Element {
    rsx! {
        details {
            summary {
                {asks}
                Icon { sign: Sign::Down }
            }
            {children}
        }
    }
}

#[component]
fn Asked() -> Element {
    rsx! {
        section { class: "asked", id: "questions",
            div {
                h2 { "Before you give it your resume" }
            }
            div { class: "asks-list",
                Question { asks: "What if I only want to look?",
                    p {
                        "Then you need no account. Add your resume and it is read to compare it with the jobs, and not kept. You \
                         sign up when you want to apply."
                    }
                }
                Question { asks: "What goes where?",
                    p {
                        "With an account, your resume, your details and your applications are kept by AIHawk, which fills in the companies’ forms for \
                         you. The company gets its own form, as you read it, with the resume you chose. Your own AI gets your resume \
                         and the job only when you ask it for something."
                    }
                    p { "You can erase all of it yourself, under Account. Companies keep what they already received." }
                }
                Question { asks: "Does a company see anything before I say yes?",
                    p {
                        "Nothing is submitted until you approve. To fill in the form, AIHawk has to open it, and some companies’ \
                         sites save a draft while you review it. If you decide not to send, that draft stays there, not submitted."
                    }
                }
                Question { asks: "Do I have to read every form?",
                    p {
                        "No. You can switch the review off for the jobs on a list and say yes once, to that list. A few companies’ \
                         forms cannot be shown beforehand. AIHawk tells you which, and you choose."
                    }
                }
                Question { asks: "Where do companies write to me?",
                    p {
                        "To an address that AIHawk makes for you with your first application. You read their mail here, and AIHawk \
                         emails you when a company writes."
                    }
                }
                Question { asks: "What if an application fails?",
                    p {
                        "You see why, and it is not charged. Now and then a company’s site goes quiet at the last step. Then AIHawk \
                         says it may have arrived, and does not send it again."
                    }
                }
                Question { asks: "Can it apply to every job?",
                    p {
                        "No. The search shows the ones it can apply to. Some companies ask for an account, a test or a document that \
                         only you can give. If that comes up, the application stops, says so, and is not charged."
                    }
                }
                Question { asks: "How does it know what fits?",
                    p {
                        "By plain rules, with no AI in it: the title, the skills a job names, the years, and the place. You see what \
                         counted. The rules are open source like the rest, so anyone can read them and make them better."
                    }
                }
                Question { asks: "Do I need an AI of my own?",
                    p {
                        "No. Finding and applying work without any. If you bring one, it scores jobs as well, proposes answers and rewrites \
                         your resume for one job, on the ChatGPT or Claude plan you already pay for."
                    }
                }
                Question { asks: "Is it open source?",
                    p {
                        "AIHawk is an open source project, started by Federico Elia. This website and the terminal app are on GitHub, \
                         under the MIT license. The service behind them is not."
                    }
                }
            }
        }
    }
}
