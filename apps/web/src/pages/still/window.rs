//! The app as it stands in the start page: its own parts with an invented search in them. It is `inert`, so nothing in it
//! can be pressed, and a search for "main" or a screen reader does not find it.
use crate::pages::files::TRY;
use dioxus::prelude::*;
use rules::links::encoded;
use ui::{
    Back, Button, Choice, Filter, Filters, Fit, FitMark, Go, Group, Icon, Look, Mark, Menu, PaneHead, Place, Row,
    Shell, Sign, Size, State, Tags, Tick,
};

/// The title, the company, the place, the way of working, its age and the pay, and what became of it.
struct Job(
    &'static str,
    &'static str,
    &'static str,
    Sign,
    &'static str,
    &'static str,
    Option<(Mark, &'static str)>,
);

/// The invented companies that have a logo.
const LOGOS: [(&str, &str); 5] = [
    ("Northwind", include_str!("../../../assets/logos/northwind.svg")),
    ("Halcyon Labs", include_str!("../../../assets/logos/halcyon.svg")),
    ("Meridian", include_str!("../../../assets/logos/meridian.svg")),
    ("Tessera", include_str!("../../../assets/logos/tessera.svg")),
    ("Kestrel", include_str!("../../../assets/logos/kestrel.svg")),
];

/// The logo in the page itself: they are too small to be worth asking for one by one.
pub fn logo(company: &str) -> Option<String> {
    let (_, picture) = LOGOS.iter().find(|(one, _)| *one == company)?;
    Some(format!("data:image/svg+xml,{}", encoded(picture.trim())))
}

const HYBRID: Sign = Sign::Hybrid;
const REMOTE: Sign = Sign::Remote;
const ON_SITE: Sign = Sign::Onsite;

/// Those that can be seen in the window.
#[rustfmt::skip]
const JOBS: [(Fit, &[Job]); 3] = [
    (Fit::VeryWell, &[
        Job("Backend Engineer", "Northwind", "Berlin", HYBRID, "3 h", "€75k to €95k", None),
        Job("Senior Backend Engineer", "Halcyon Labs", "Berlin", HYBRID, "7 h", "€85k to €105k", Some((Mark::Turn, "2 questions left"))),
    ]),
    (Fit::Well, &[
        Job("Platform Engineer", "Meridian", "Amsterdam", HYBRID, "9 h", "€80k to €100k", None),
        Job("Backend Engineer, Payments", "Meridian", "Europe", REMOTE, "12 h", "€78k to €98k", None),
        Job("Software Engineer, Backend", "Tessera", "Berlin", ON_SITE, "19 h", "€68k to €84k", Some((Mark::Turn, "Ready to review"))),
        Job("Go Engineer", "Kestrel", "Berlin", HYBRID, "Yesterday", "€76k to €92k", Some((Mark::Sure, "Confirmed"))),
    ]),
    (Fit::InPart, &[
        Job("Platform Engineer", "Brightwater", "Germany", REMOTE, "Yesterday", "€76k to €92k", Some((Mark::Turn, "Ready to review"))),
        Job("Backend Engineer, Search", "Larkfield", "Amsterdam", HYBRID, "Yesterday", "€72k to €88k", None),
    ]),
];

fn way(sign: Sign) -> &'static str {
    match sign {
        Sign::Remote => "Remote",
        Sign::Onsite => "On site",
        _ => "Hybrid",
    }
}

#[component]
pub fn Window() -> Element {
    rsx! {
        div { class: "window", inert: true,
            Shell { here: Place::Jobs, waiting: 4, mail: 1, left: 15, name: "Ada Rossi", pictured: true,
                div { class: "two jobs",
                    Search {}
                    section { class: "list", "aria-label": "Jobs",
                        header { class: "list-head",
                            h3 { class: "list-title", "18 jobs" }
                            Menu { id: "order", name: "Order", says: "Best match", class: "order" }
                            Button { look: Look::Bare, size: Size::Small, "Pick" }
                            Button { class: "to-filters", size: Size::Small,
                                Icon { sign: Sign::Filters, small: true }
                                "Filters "
                                span { "2" }
                            }
                        }
                        div { class: "list-body",
                            for (fit , jobs) in JOBS {
                                Group { name: fit.words(), fit,
                                    for (at , job) in jobs.iter().enumerate() {
                                        {row(job, at == 0 && fit == Fit::VeryWell)}
                                    }
                                }
                            }
                        }
                    }
                    Open {}
                }
            }
        }
    }
}

fn row(job: &Job, open: bool) -> Element {
    let Job(title, company, place, sign, when, pay, state) = *job;
    rsx! {
        Row {
            to: "/jobs",
            title,
            company,
            logo: logo(company),
            when,
            end: state.map(|(mark, words)| rsx! { State { mark, {words} } }),
            facts: vec![(Sign::Place, place.to_owned()), (sign, way(sign).to_owned())],
            pay: pay.to_owned(),
            open,
        }
    }
}

#[component]
fn Search() -> Element {
    let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
    rsx! {
        Filters { open: false, onclose: |()| {}, foot: rsx! {},
            div { class: "looks-for",
                Tags {
                    label: "Job titles",
                    add: "Add a title",
                    sign: Sign::Search,
                    words: words(&["Backend Engineer", "Platform Engineer"]),
                    onchange: |_| {},
                }
                Tags {
                    label: "Places",
                    add: "Add a place",
                    sign: Sign::Place,
                    words: words(&["Berlin", "Amsterdam"]),
                    onchange: |_| {},
                }
            }
            Button { look: Look::Bare, class: "keep",
                Icon { sign: Sign::Keep }
                span { class: "keep-word", "Keep this search" }
            }
            div { class: "filter-row",
                for (id , name , chosen) in [
                    ("f-posted", "Posted", words(&["Last 14 days"])),
                    ("f-workplace", "Workplace", vec![]),
                    ("f-level", "Level", words(&["Mid", "Senior"])),
                    ("f-type", "Type", vec![]),
                    ("f-pay", "Pay", vec![]),
                    ("f-more", "More", vec![]),
                ] {
                    Filter { id, name, chosen, onclear: |()| {} }
                }
                Button { look: Look::Bare, size: Size::Small, class: "filter-end", "Clear all" }
            }
        }
    }
}

#[component]
fn Open() -> Element {
    rsx! {
        article { class: "pane", "aria-labelledby": "job-title",
            Back { to: "/jobs", "Jobs" }
            div { class: "pane-in",
                PaneHead {
                    id: "job-title",
                    title: "Backend Engineer",
                    company: "Northwind",
                    logo: logo("Northwind"),
                    go: rsx! { Go { to: "/jobs", out: true, "Company’s page" } },
                    facts: vec![
                        (Sign::Place, "Berlin".to_owned()),
                        (HYBRID, "Hybrid".to_owned()),
                        (Sign::Jobs, "Full-time".to_owned()),
                        (Sign::Pay, "€75k to €95k a year".to_owned()),
                        (Sign::When, "3 hours ago".to_owned()),
                    ],
                }
                div { class: "do",
                    Button { look: Look::Main, size: Size::Big, "Prepare application" }
                    Button { size: Size::Big, "Tailor resume" }
                    p { class: "do-note", "Nothing is sent before your yes." }
                }
                section { class: "why",
                    h3 {
                        FitMark { fit: Fit::VeryWell }
                        "Fits very well"
                    }
                    ul {
                        for has in ["Python and PostgreSQL, six years", "Software for freight, at Marlin Freight", "On call, with a handbook you wrote"] {
                            li {
                                Tick {}
                                {has}
                            }
                        }
                        li { class: "soft",
                            Tick { lacks: true }
                            "Kubernetes, which your resume does not mention"
                        }
                    }
                    p { class: "by", "Judged by Claude, from your resume." }
                }
                div { class: "prose",
                    p {
                        "Northwind plans the last kilometre for grocers in Germany and the Netherlands. You would join the team of \
                         six that runs the booking system their drivers and shops use all day."
                    }
                    h3 { "The work" }
                    ul {
                        li { "Run the services that take a booking from a shop’s order to a driver’s phone." }
                        li { "Move the nightly price import from scripts to a queue that can be watched." }
                        li { "Share one week of on-call in six, with a handbook that is kept up to date." }
                    }
                }
            }
        }
    }
}

/// One application to try. Its own fields remember what was pressed, and `assets/try.css` shows what follows from it.
#[component]
pub fn Try() -> Element {
    rsx! {
        document::Link { rel: "stylesheet", href: TRY }
        div { class: "try",
            div { class: "try-hawk",
                ui::Hawk { size: 80, does: ui::Does::LookDown }
            }
            // Outside of a dialog this method sends nothing anywhere. The browser still says when the answer is missing.
            form { class: "try-in", method: "dialog", "aria-label": "An application to try",
                input { class: "sr", id: "try-sent", r#type: "checkbox", "aria-label": "Send application" }
                div { class: "try-open",
                    PaneHead { id: "try-title", title: "Backend Engineer", company: "Northwind, Berlin", logo: logo("Northwind") }
                    dl { class: "facts",
                        for (asks , says) in [
                            ("Name", "Ada Rossi"),
                            ("Resume", "Ada-Rossi.pdf"),
                            ("Latest job", "Backend Engineer at Marlin Freight"),
                        ] {
                            div {
                                dt { {asks} }
                                dd { {says} }
                            }
                        }
                    }
                    fieldset { class: "ask",
                        legend {
                            span { class: "dot" }
                            "What is your notice period?"
                        }
                        div { class: "choices",
                            for word in ["None", "1 month", "3 months"] {
                                Choice { name: "notice", value: word, checked: false, onchange: |_| {}, {word} }
                            }
                        }
                    }
                    div { class: "try-foot",
                        p { class: "act-say is-asked",
                            b { "1 question left" }
                            span { "Nothing is sent before your yes." }
                        }
                        p { class: "act-say is-answered",
                            b { "All answered" }
                            span { "This is the yes." }
                        }
                        button { class: "btn btn-big is-asked", r#type: "submit", "Send application" }
                        label { class: "btn btn-big btn-main is-answered", r#for: "try-sent", "Send application" }
                    }
                }
                div { class: "gone",
                    h2 { "On its way to Northwind" }
                    p { class: "soft",
                        "In the app you see here what becomes of it: sent, confirmed, or not sent and not charged."
                    }
                    button { class: "btn", r#type: "reset", "Try it again" }
                }
            }
            p { class: "fine", "Try it. Ada and the companies are invented, and nothing leaves this page." }
        }
    }
}
