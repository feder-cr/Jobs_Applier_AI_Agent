//! The search that Jobs opens with.
use super::forms::{Mistakes, as_asked};
use contract::{Search, Workplace};
use dioxus::prelude::*;
use rules::search::{DAYS, EXCLUDED, PLACES, TITLES};
use rules::words::workplace_name;
use ui::{Choice, Select, Sign, Tags, Trouble};

/// The fields, without a button. Setting up is short: titles and places are enough to begin with.
#[component]
pub fn SearchFields(search: Signal<Search>, wrong: Mistakes, #[props(default)] short: bool) -> Element {
    let is = search.read();
    let wrong = |field: &str| wrong.get(field).cloned();
    rsx! {
        div { class: if short { "form one-col" } else { "form" },
            div { "data-wrong": wrong("titles").map(|_| "true"),
                span { class: "label", "Job titles" }
                Tags { label: "Job titles", add: "Add a title", sign: Sign::Search, words: is.titles.clone(), most: TITLES.words, longest: TITLES.longest, onchange: move |to| search.write().titles = to }
                p { class: "hint", "Press Enter after each. Two or three close ones find the most." }
                Trouble { words: wrong("titles") }
            }
            div { "data-wrong": wrong("places").map(|_| "true"),
                span { class: "label", "Places " span { class: "soft", "optional" } }
                Tags { label: "Places", add: "Add a place", sign: Sign::Place, comma_belongs: true, words: is.places.clone(), most: PLACES.words, longest: PLACES.longest, onchange: move |to| search.write().places = to }
                p { class: "hint", "A city, a state or a country. Without one, jobs from everywhere." }
                Trouble { words: wrong("places") }
            }
            if !short {
                div { "data-wrong": wrong("exclude").map(|_| "true"),
                    span { class: "label", "Leave out titles with " span { class: "soft", "optional" } }
                    Tags { label: "Leave out titles with", add: "Add a word", words: is.exclude.clone(), most: EXCLUDED.words, longest: EXCLUDED.longest, onchange: move |to| search.write().exclude = to }
                    Trouble { words: wrong("exclude") }
                }
                Select {
                    id: "posted",
                    label: "Posted",
                    options: posted(is.posted_within_days),
                    value: "{is.posted_within_days}",
                    wrong: wrong("postedWithinDays"),
                    onchange: move |to: String| {
                        if let Ok(days) = to.parse() {
                            search.write().posted_within_days = days;
                        }
                    },
                }
                fieldset { class: "whole",
                    legend { class: "label", "Workplace " span { class: "soft", "optional" } }
                    div { class: "choices",
                        for &way in Workplace::ALL {
                            Choice {
                                key: "{workplace_name(way)}",
                                name: "workplace",
                                value: workplace_name(way),
                                checked: is.workplace.contains(&way),
                                many: true,
                                onchange: move |on| {
                                    let now = search.peek().clone();
                                    search.set(with_way(now, way, on));
                                },
                                {workplace_name(way)}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// How old a job may be, with what is saved now, which the terminal lets one type.
fn posted(saved: i64) -> Vec<(String, String)> {
    let words = |days| {
        if days == 1 {
            "Last 24 hours".to_owned()
        } else {
            format!("Last {days} days")
        }
    };
    let mut days = DAYS.to_vec();
    if !days.contains(&saved) {
        days.push(saved);
        days.sort_unstable();
    }
    days.into_iter().map(|days| (days.to_string(), words(days))).collect()
}

fn with_way(mut search: Search, way: Workplace, on: bool) -> Search {
    search.workplace.retain(|one| *one != way);
    if on {
        search.workplace.push(way);
    }
    // It says the same once more for the terminal, and would bring the last way back.
    search.remote = false;
    as_asked(&search)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rules::search::empty_search;

    #[test]
    fn the_last_way_to_work_can_be_taken_out() {
        let remote = with_way(as_asked(&empty_search()), Workplace::Remote, true);
        assert_eq!(
            (remote.workplace.as_slice(), remote.remote),
            (&[Workplace::Remote][..], true)
        );
        let none = with_way(remote, Workplace::Remote, false);
        assert_eq!((none.workplace.as_slice(), none.remote), (&[][..], false));
    }

    #[test]
    fn a_number_of_days_from_the_terminal_is_there_to_choose() {
        let kept = |saved| posted(saved).into_iter().map(|(days, _)| days).collect::<Vec<_>>();
        assert_eq!(kept(14), ["1", "3", "7", "14", "30"]);
        assert_eq!(kept(5), ["1", "3", "5", "7", "14", "30"]);
    }
}
