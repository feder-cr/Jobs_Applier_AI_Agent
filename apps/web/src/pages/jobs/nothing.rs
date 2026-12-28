//! A search that found nothing, with its ways out, and one that did not work.
use super::asked::Search;
use super::filters::{Change, change};
use super::words::{ALL_DAYS, InUse, advice, all_cleared, unknown_words, way_words, without};
use crate::data::jobs::ways_out;
use contract::Workplace;
use dioxus::prelude::*;
use rules::search::Wanted;
use rules::words::plural;
use ui::{Button, ButtonLink, Empty, Icon, Look, Sign, Size};

/// The sheet of filters, which only a phone needs a button for.
#[component]
pub fn ToFilters(count: usize, #[props(default)] size: Size, onopen: EventHandler<()>) -> Element {
    rsx! {
        Button { class: "to-filters", size, onclick: move |_| onopen.call(()),
            Icon { sign: Sign::Filters, small: true }
            "Filters "
            if count > 0 {
                span { "{count}" }
            }
        }
    }
}

/// Nothing to compare. It says what leaves out the most, or else what to try.
#[component]
pub fn Nothing(
    search: Search,
    wanted: Wanted,
    unknown: Vec<String>,
    /// Their resume says which titles to look for, and there is none.
    no_resume: bool,
    onchange: Change,
    onfilters: EventHandler<()>,
    /// The search is not at its end: what it read so far had nothing that fits.
    more: Option<Element>,
    /// What was picked in another search and can still be prepared.
    picked: Option<Element>,
    /// The resume that was compared with, which can be taken out here too.
    given: Option<Element>,
) -> Element {
    let is_known = unknown.is_empty();
    // Each way costs a search of its own, so they are asked for once, and not for a place that nobody knows.
    let ways = use_resource(move || {
        let search = search.clone();
        async move {
            if is_known {
                ways_out(search).await.unwrap_or_default()
            } else {
                vec![]
            }
        }
    });
    let filters = InUse::of(&wanted).count;
    let to_filters = rsx! { ToFilters { count: filters, size: Size::Big, onopen: onfilters } };
    let let_go = move |way| change(onchange, move |wanted| *wanted = without(way, wanted));
    let unsaid = no_resume && wanted.title.is_empty();

    let (says, buttons, others) = match ways() {
        None => (
            rsx! { p { role: "status", "Looking at what leaves out the most" } },
            to_filters,
            rsx! {},
        ),
        Some(ways) if !ways.is_empty() && !unsaid => {
            let said: Vec<_> = ways.iter().map(|way| (way.without, way_words(way, &wanted))).collect();
            let mut said = said.into_iter();
            let best = said.next();
            (
                rsx! {
                    if let Some((_, best)) = &best {
                        p { role: "status", "{best.best}" }
                    }
                },
                rsx! {
                    if let Some((way, best)) = best.clone() {
                        Button { look: Look::Main, size: Size::Big, onclick: move |_| let_go(way), "{best.button}" }
                    }
                    {to_filters}
                    {more}
                },
                rsx! {
                    ul { class: "or",
                        for (way , words) in said {
                            li { key: "{words.button}",
                                {words.line[0].as_str()}
                                button { class: "link", r#type: "button", onclick: move |_| let_go(way), {words.line[1].as_str()} }
                                {words.line[2].as_str()}
                            }
                        }
                    }
                },
            )
        }
        Some(_) => {
            let remote_too = !wanted.place.is_empty() && wanted.filters.workplace.is_empty();
            (
                rsx! { p { role: "status", {unknown_words(&unknown).unwrap_or_else(|| advice(filters).into())} } },
                rsx! {
                    if unsaid {
                        ButtonLink { to: "/start", look: Look::Main, size: Size::Big, "Add your resume" }
                    }
                    {more}
                    if filters > 0 {
                        Button { size: Size::Big, onclick: move |_| change(onchange, |wanted| *wanted = all_cleared(wanted)),
                            "Clear the {plural(filters as i64, \"filter\")}"
                        }
                    }
                    if wanted.posted_within_days < ALL_DAYS {
                        Button { size: Size::Big, onclick: move |_| change(onchange, |wanted| wanted.posted_within_days = ALL_DAYS),
                            "Look back {ALL_DAYS} days"
                        }
                    }
                    if remote_too {
                        Button { size: Size::Big, onclick: move |_| change(onchange, |wanted| wanted.filters.workplace = Workplace::ALL.to_vec()),
                            "Add remote jobs"
                        }
                    }
                    {to_filters}
                },
                rsx! {},
            )
        }
    };
    rsx! {
        Empty { title: "No job has all of this", name: "Jobs",
            {says}
            div { class: "btns", {buttons} }
            {others}
            {picked}
            {given}
        }
    }
}

/// The search was refused, in the words of the server: too many of them, or it is not there right now.
#[component]
pub fn NotSearched(
    /// For who is not signed in, or not any more. Who is may look for more.
    sign_in: Option<String>,
    /// They were signed in when this page was drawn, and trying again would say the same.
    is_over: bool,
    words: String,
    filters: usize,
    onfilters: EventHandler<()>,
    onagain: EventHandler<()>,
    given: Option<Element>,
) -> Element {
    rsx! {
        section { class: "empty", "aria-label": "Jobs",
            div { role: "alert",
                h1 { "This search did not work" }
                p { "{words}" }
            }
            div { class: "btns",
                if !is_over {
                    Button { look: Look::Main, size: Size::Big, onclick: move |_| onagain.call(()), "Try again" }
                }
                if let Some(sign_in) = sign_in {
                    ButtonLink { to: sign_in, look: if is_over { Look::Main } else { Look::Plain }, size: Size::Big, "Sign in" }
                }
                ToFilters { count: filters, size: Size::Big, onopen: onfilters }
            }
            {given}
        }
    }
}
