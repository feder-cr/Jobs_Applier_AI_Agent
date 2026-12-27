//! The jobs: filters, a list in groups or by date, picking, and what is open. J and K go through it.
use crate::Page;
use crate::desk::logo;
use dioxus::prelude::*;
use ui::*;

/// How well it fits from one to five, the title, the company, the place, its age, the pay, the way of working, and what
/// became of it.
struct Offer(
    u8,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<(Mark, &'static str)>,
);

const TURN: Mark = Mark::Turn;
#[rustfmt::skip]
const OFFERS: [Offer; 18] = [
    Offer(5, "Backend Engineer", "Northwind", "Berlin", "3 h", "€75k to €95k", "Hybrid", None),
    Offer(5, "Senior Backend Engineer", "Halcyon Labs", "Berlin", "7 h", "€85k to €105k", "Hybrid", Some((TURN, "2 questions left"))),
    Offer(4, "Platform Engineer", "Meridian", "Amsterdam", "9 h", "€80k to €100k", "Hybrid", None),
    Offer(4, "Backend Engineer, Payments", "Meridian", "Europe", "12 h", "€78k to €98k", "Remote", None),
    Offer(4, "Software Engineer, Backend", "Tessera", "Berlin", "19 h", "€68k to €84k", "On site", Some((TURN, "Ready to review"))),
    Offer(4, "Go Engineer", "Kestrel", "Berlin", "Yesterday", "€76k to €92k", "Hybrid", Some((Mark::Sure, "Confirmed"))),
    Offer(3, "Platform Engineer", "Brightwater", "Germany", "Yesterday", "€76k to €92k", "Remote", Some((TURN, "Ready to review"))),
    Offer(3, "Backend Engineer, Search", "Larkfield", "Amsterdam", "Yesterday", "€72k to €88k", "Hybrid", Some((TURN, "3 questions left"))),
    Offer(3, "Backend Engineer", "Fennel", "Berlin", "Yesterday", "€70k to €86k", "Hybrid", None),
    Offer(3, "Backend Engineer, Maps", "Saltmarsh", "Europe", "2 days", "€72k to €88k", "Remote", None),
    Offer(3, "Python Engineer", "Juniper9", "Berlin", "2 days", "€68k to €84k", "On site", Some((Mark::Sure, "Confirmed"))),
    Offer(0, "Senior Platform Engineer", "Saltmarsh", "Europe", "3 days", "€88k to €110k", "Remote", Some((Mark::Work, "Filling in the form"))),
    Offer(0, "Backend Engineer, Data Products", "Vireo", "Germany", "3 days", "€74k to €90k", "Remote", Some((Mark::Sent, "Sent"))),
    Offer(0, "Senior Backend Engineer", "Quill and Post", "Berlin", "4 days", "€84k to €99k", "Hybrid", None),
    Offer(0, "Backend Engineer, Integrations", "Northwind", "Berlin", "4 days", "€72k to €90k", "Hybrid", None),
    Offer(0, "Backend Engineer", "Pineway", "Amsterdam", "5 days", "€71k to €89k", "On site", None),
    Offer(0, "Platform Engineer, Tools", "Tidewater", "Berlin", "6 days", "€76k to €92k", "Hybrid", None),
    Offer(0, "Backend Engineer", "Copperline", "Germany", "6 days", "€70k to €90k", "Remote", None),
];

fn way_sign(way: &str) -> Sign {
    match way {
        "Remote" => Sign::Remote,
        "On site" => Sign::Onsite,
        _ => Sign::Hybrid,
    }
}

#[component]
pub fn Jobs(show: String) -> Element {
    rsx! { Desk { show } }
}

#[component]
pub fn Job(id: usize, show: String) -> Element {
    rsx! { Desk { show, id } }
}

#[component]
fn Desk(show: String, id: Option<usize>) -> Element {
    match show.as_str() {
        "loading" => return rsx! { Loading {} },
        "none" => return rsx! { Nothing {} },
        _ => {}
    }
    let mut picked = use_signal(|| {
        if show == "picked" || show == "prepare" {
            vec![2, 3]
        } else {
            vec![]
        }
    });
    let mut picking = use_signal(|| !picked.peek().is_empty());
    let mut newest = use_signal(|| show == "newest");
    let mut asks = use_signal(|| false);
    let mut filtering = use_signal(|| false);
    let opens = show == "prepare";
    use_effect(move || asks.set(opens));
    // On a phone nothing is open until it is pressed. Beside the list it is the first one.
    let shown = id.unwrap_or(0).min(OFFERS.len() - 1);
    let mut pick = move |id: usize, on: bool| {
        picked.with_mut(|all| if on { all.push(id) } else { all.retain(|one| *one != id) });
    };
    let to_other = show.clone();
    let hints: &[Hint] = &[
        ("J K", "The next job, and the one before"),
        ("P", "Pick it"),
        ("/", "Go to the titles"),
    ];
    let device = use_device();
    use_keys(hints, move |key| {
        let go = |at| {
            open_row(Page::Job {
                id: at,
                show: to_other.clone(),
            })
        };
        match key {
            "j" if shown + 1 < OFFERS.len() => go(shown + 1),
            "k" if shown > 0 => go(shown - 1),
            "p" if OFFERS[shown].7.is_none() => {
                picking.set(true);
                let is_picked = picked.peek().contains(&shown);
                pick(shown, !is_picked);
            }
            "/" => device.focus("#filters input"),
            _ => return false,
        }
        true
    });
    let count = picked.read().len();
    let row = |at: usize, offer: &Offer| {
        let Offer(score, title, company, place, when, pay, way, state) = *offer;
        rsx! {
            Row {
                key: "{at}",
                to: Page::Job { id: at, show: show.clone() },
                title,
                company,
                logo: logo(company),
                when,
                end: state.map(|(mark, words)| rsx! { State { mark, "{words}" } }),
                facts: vec![(Sign::Place, place.to_owned()), (way_sign(way), way.to_owned())],
                pay: pay.to_owned(),
                fit: (newest() && score > 0).then(|| Fit::of(score)),
                open: at == shown && !picking(),
                pick: state.is_none().then(|| Pick {
                    is_on: picked.read().contains(&at),
                    onpick: EventHandler::new(move |on| pick(at, on)),
                }),
            }
        }
    };
    rsx! {
        main { class: "two jobs", id: "page",
            JobFilters { open: filtering(), onclose: move |()| filtering.set(false), found: OFFERS.len() }
            section { class: "list", "aria-label": "Jobs", "data-picking": picking().then_some(""),
                header { class: "list-head",
                    h1 { "18 jobs" }
                    Menu { id: "order", name: "Order", says: if newest() { "Newest" } else { "Best match" }, class: "order",
                        div { class: "opts",
                            for (name , is_new) in [("Best match", false), ("Newest", true)] {
                                Opt { name: "order", many: false, checked: newest() == is_new, onchange: move |_| newest.set(is_new), "{name}" }
                            }
                        }
                    }
                    Button {
                        look: Look::Bare,
                        size: Size::Small,
                        aria_pressed: "{picking}",
                        onclick: move |_| {
                            picking.toggle();
                            picked.set(vec![]);
                        },
                        if picking() { "Done" } else { "Pick" }
                    }
                    Button { class: "to-filters", size: Size::Small, onclick: move |_| filtering.set(true),
                        Icon { sign: Sign::Filters, small: true }
                        "Filters "
                        span { "2" }
                    }
                }
                div { class: "list-body",
                    if newest() {
                        ul { class: "rows",
                            for (at , offer) in OFFERS.iter().enumerate() {
                                {row(at, offer)}
                            }
                        }
                    } else {
                        for score in [5, 4, 3, 0] {
                            Group {
                                key: "{score}",
                                name: if score == 0 { "Not scored yet" } else { Fit::of(score).words() },
                                fit: (score > 0).then(|| Fit::of(score)),
                                end: (score == 0).then(|| rsx! { Button { look: Look::Bare, size: Size::Small, "Score 7 with Claude" } }),
                                for (at , offer) in OFFERS.iter().enumerate().filter(|(_, offer)| offer.0 == score) {
                                    {row(at, offer)}
                                }
                            }
                        }
                    }
                }
                if picking() {
                    PickBar { count, asked: asks(), onprepare: move |()| asks.set(true) }
                }
            }
            OpenJob { at: shown, is_open: id.is_some(), show: show.clone(), main: !picking() }
        }
        Prepare { open: asks(), onclose: move |()| asks.set(false) }
    }
}

const POSTED: [&str; 6] = [
    "Any time",
    "Last 24 hours",
    "Last 3 days",
    "Last 7 days",
    "Last 14 days",
    "Last 30 days",
];

/// A menu of boxes to tick.
#[component]
fn Several(id: &'static str, name: &'static str, words: Vec<&'static str>, chosen: Signal<Vec<String>>) -> Element {
    rsx! {
        Filter { id, name, chosen: chosen(), onclear: move |()| chosen.set(vec![]),
            div { class: "opts",
                for word in words {
                    Opt {
                        key: "{word}",
                        name: id,
                        value: word,
                        checked: chosen.read().iter().any(|one| one == word),
                        onchange: move |on| chosen.with_mut(|all| if on { all.push(word.into()) } else { all.retain(|one| one != word) }),
                        "{word}"
                    }
                }
            }
        }
    }
}

#[component]
fn JobFilters(
    open: bool,
    onclose: EventHandler<()>,
    found: usize,
    /// So much is asked that no job has all of it.
    #[props(default)]
    strict: bool,
) -> Element {
    let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
    let mut titles = use_signal(|| words(&["Backend Engineer", "Platform Engineer"]));
    let mut places = use_signal(|| words(&["Berlin", "Amsterdam"]));
    let mut posted = use_signal(|| if strict { "Last 7 days" } else { "Last 14 days" });
    let workplace = use_signal(|| words(if strict { &["Hybrid"] } else { &[] }));
    let level = use_signal(|| words(&["Mid", "Senior"]));
    let kind = use_signal(Vec::<String>::new);
    let mut pay = use_signal(|| if strict { "110,000" } else { "" }.to_owned());
    let mut silent = use_signal(|| true);
    let mut without = use_signal(Vec::<String>::new);
    let mut fields = use_signal(Vec::<String>::new);
    let mut visa = use_signal(|| false);
    let mut clear_all = move || {
        posted.set("Any time");
        pay.set(String::new());
        visa.set(false);
        for mut one in [workplace, level, kind, without, fields] {
            one.set(vec![]);
        }
    };
    let mut more = vec![];
    if visa() {
        more.push("Visa".to_owned());
    }
    if !without.read().is_empty() {
        more.push(format!("Without {}", without.read().join(", ")));
    }
    let from = pay.read().trim_end_matches(",000").to_owned();
    rsx! {
        Filters {
            open,
            onclose,
            foot: rsx! {
                Button { look: Look::Bare, size: Size::Big, onclick: move |_| clear_all(), "Clear all" }
                Button { look: Look::Main, size: Size::Big, onclick: move |_| onclose.call(()), "Show {found} jobs" }
            },
            div { class: "looks-for",
                div {
                    h3 { class: "pop-title", "Job titles" }
                    Tags { label: "Job titles", add: "Add a title", sign: Sign::Search, words: titles(), onchange: move |all| titles.set(all) }
                }
                div {
                    h3 { class: "pop-title", "Places" }
                    Tags { label: "Places", add: "Add a place", sign: Sign::Place, comma_belongs: true, words: places(), onchange: move |all| places.set(all) }
                }
            }
            Button { look: Look::Bare, class: "keep", onclick: move |_| say("Saved"),
                Icon { sign: Sign::Keep }
                span { class: "keep-word", "Keep this search" }
            }
            div { class: "filter-row",
                div { class: "filter order-in",
                    h3 { class: "pop-title", "Order" }
                    div { class: "opts",
                        Opt { name: "order-phone", many: false, checked: true, onchange: |_| {}, "Best match" }
                        Opt { name: "order-phone", many: false, checked: false, onchange: |_| {}, "Newest" }
                    }
                }
                Filter {
                    id: "f-posted",
                    name: "Posted",
                    chosen: if posted() == "Any time" { vec![] } else { vec![posted().to_owned()] },
                    onclear: move |()| posted.set("Any time"),
                    div { class: "opts",
                        for word in POSTED {
                            Opt { key: "{word}", name: "posted", value: word, many: false, checked: posted() == word, onchange: move |_| posted.set(word), "{word}" }
                        }
                    }
                }
                Several { id: "f-workplace", name: "Workplace", words: vec!["Remote", "Hybrid", "On site"], chosen: workplace }
                Several { id: "f-level", name: "Level", words: vec!["Internship", "Entry", "Mid", "Senior"], chosen: level }
                Several { id: "f-type", name: "Type", words: vec!["Full-time", "Part-time", "Contract"], chosen: kind }
                Filter {
                    id: "f-pay",
                    name: "Pay",
                    class: "pop-pay",
                    chosen: if from.is_empty() { vec![] } else { vec![format!("From €{from}k")] },
                    onclear: move |()| pay.set(String::new()),
                    div { class: "pay",
                        label { class: "label", r#for: "pay", "At least, a year" }
                        div { class: "pay-in",
                            input { class: "field", id: "pay", name: "pay", inputmode: "numeric", placeholder: "70,000", value: "{pay}", oninput: move |event| pay.set(event.value()) }
                            select { class: "field", name: "currency", "aria-label": "Currency",
                                for one in ["EUR", "USD", "GBP", "CHF"] {
                                    option { "{one}" }
                                }
                            }
                        }
                        Opt { checked: silent(), onchange: move |on| silent.set(on), "Also jobs that do not say" }
                    }
                }
                Filter {
                    id: "f-more",
                    name: "More",
                    class: "pop-more",
                    chosen: more,
                    onclear: move |()| {
                        visa.set(false);
                        without.set(vec![]);
                    },
                    div { class: "more",
                        div {
                            span { class: "label", "Field of work" }
                            Tags { label: "Field of work", add: "Any field", words: fields(), onchange: move |all| fields.set(all) }
                        }
                        div {
                            span { class: "label", "Only these companies" }
                            Tags { label: "Only these companies", add: "Any company", words: vec![], onchange: |_| {} }
                        }
                        div {
                            span { class: "label", "Without these companies" }
                            Tags { label: "Without these companies", add: "Add a company", words: vec![], onchange: |_| {} }
                        }
                        div {
                            span { class: "label", "Without these words in the title" }
                            Tags { label: "Without these words", add: "Add a word", words: without(), onchange: move |all| without.set(all) }
                        }
                        div { class: "more-ticks",
                            Opt { checked: visa(), onchange: move |on| visa.set(on), "I need visa sponsorship" }
                            Opt { checked: false, onchange: |_| {}, "No security clearance or US citizenship needed" }
                        }
                    }
                }
                Button { look: Look::Bare, size: Size::Small, class: "filter-end", onclick: move |_| clear_all(), "Clear all" }
            }
        }
    }
}

#[component]
fn OpenJob(at: usize, is_open: bool, show: String, main: bool) -> Element {
    let Offer(_, title, company, place, _, pay, way, _) = OFFERS[at];
    let mut busy = use_signal(|| false);
    let prepare = move |_| async move {
        busy.set(true);
        dioxus_timers::sleep(std::time::Duration::from_secs(2)).await;
        busy.set(false);
        tell_hawk(News::Done);
        say("Saved");
    };
    rsx! {
        article { class: if is_open { "pane is-open" } else { "pane" }, "aria-labelledby": "job-title",
            Back { to: Page::Jobs { show }, "Jobs" }
            div { class: "pane-in",
                PaneHead {
                    id: "job-title",
                    title,
                    company,
                    logo: logo(company),
                    go: rsx! { Go { to: "https://example.com", out: true, "Company’s page" } },
                    facts: vec![
                        (Sign::Place, place.to_owned()),
                        (way_sign(way), way.to_owned()),
                        (Sign::Jobs, "Full-time".to_owned()),
                        (Sign::Pay, format!("{pay} a year")),
                        (Sign::When, "3 hours ago".to_owned()),
                    ],
                }
                div { class: "do",
                    Button { look: if main { Look::Main } else { Look::Plain }, size: Size::Big, busy: busy().then_some("Preparing"), onclick: prepare, "Prepare application" }
                    ButtonLink { to: "/tailored", size: Size::Big, "Tailor resume" }
                    p { class: "do-note", "Nothing is sent before your yes." }
                }
                section { class: "why",
                    h3 {
                        FitMark { fit: Fit::VeryWell }
                        "Fits very well"
                    }
                    ul {
                        for has in ["Python and PostgreSQL, six years", "Software for freight, at Marlin Freight", "On call, with a handbook you wrote"] {
                            li { Tick {} "{has}" }
                        }
                        li { class: "soft", Tick { lacks: true } "Kubernetes, which your resume does not mention" }
                    }
                    p { class: "by", "Judged by Claude, from your resume." }
                }
                div { class: "prose",
                    p { "Northwind plans the last kilometre for grocers in Germany and the Netherlands. You would join the team of six that runs the booking system their drivers and shops use all day." }
                    h3 { "The work" }
                    ul {
                        li { "Run the services that take a booking from a shop’s order to a driver’s phone." }
                        li { "Move the nightly price import from scripts to a queue that can be watched." }
                        li { "Share one week of on-call in six, with a handbook that is kept up to date." }
                    }
                    h3 { "What they look for" }
                    ul {
                        li { "Several years with Python, and a database you know well. Theirs is PostgreSQL." }
                        li { "You have kept something running that people depend on at bad hours." }
                        li { "Some Kubernetes. English at work. German helps, and is not required." }
                    }
                    h3 { "What you get" }
                    ul {
                        li { "30 days of vacation, and two days a week in the office at Moritzplatz." }
                        li { "A four-day week if you want one, for four days of pay." }
                    }
                }
            }
        }
    }
}

#[component]
fn Prepare(open: bool, onclose: EventHandler<()>) -> Element {
    let mut shows = use_signal(|| true);
    rsx! {
        Dialog {
            id: "prepare",
            open,
            title: "Prepare 2 applications",
            onclose,
            onsubmit: onclose,
            foot: rsx! {
                Button { look: Look::Main, size: Size::Big, submit: true, "data-start": "true", "Prepare 2 applications" }
                Button { look: Look::Bare, size: Size::Big, onclick: move |_| onclose.call(()), "Not now" }
                p { class: "soft", "Uses 2 of your 15" }
            },
            ul { class: "takes",
                for (title , place) in [("Platform Engineer", "Amsterdam, hybrid"), ("Backend Engineer, Payments", "Remote in Europe")] {
                    li {
                        CompanyLogo { name: "Meridian", logo: logo("Meridian") }
                        span {
                            b { "{title}" }
                            span { class: "soft", "Meridian, {place}" }
                        }
                        button { class: "x", r#type: "button", "aria-label": "Take out {title} at Meridian", Cross {} }
                    }
                }
            }
            Switch {
                id: "prepare-shows",
                checked: shows(),
                onchange: move |on| shows.set(on),
                says: "AIHawk fills in both forms and waits. You read them, change what you like, and send them. One that fails is not charged.",
                "Show me every form before it goes"
            }
        }
    }
}

#[component]
fn Loading() -> Element {
    use_effect(|| tell_hawk(News::Looking));
    use_drop(|| tell_hawk(News::Found));
    rsx! {
        main { class: "two jobs", id: "page", "aria-busy": "true",
            JobFilters { open: false, onclose: |()| {}, found: 18_usize }
            section { class: "list", "aria-label": "Jobs",
                header { class: "list-head",
                    h1 { role: "status", "Looking for jobs" }
                }
                div { class: "list-body", RowBones {} }
            }
            PaneBones {}
        }
    }
}

#[component]
fn Nothing() -> Element {
    rsx! {
        main { class: "two jobs none", id: "page",
            JobFilters { open: false, onclose: |()| {}, found: 0_usize, strict: true }
            Empty { title: "No job has all of this", name: "Jobs",
                p { "Pay from €110k leaves out the most. Without it there are 9 jobs." }
                div { class: "btns",
                    Button { look: Look::Main, size: Size::Big, "Let go of the pay" }
                    Button { class: "to-filters", size: Size::Big,
                        Icon { sign: Sign::Filters, small: true }
                        "Filters "
                        span { "4" }
                    }
                }
                ul { class: "or",
                    li {
                        "Without "
                        button { class: "link", r#type: "button", "Hybrid" }
                        " there is 1 job."
                    }
                    li {
                        "With jobs from "
                        button { class: "link", r#type: "button", "the last 30 days" }
                        " there are 2."
                    }
                }
            }
        }
    }
}
