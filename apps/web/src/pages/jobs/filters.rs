//! What someone looks for: the titles and places, and a menu for each thing that leaves jobs out. A change counts at once,
//! and on a phone all of it is a sheet over the list.
use super::words::{InUse, all_cleared, days_words, employment_name, field_name, level_name};
use contract::{Currency, Employment, Field, Level, Sort, Workplace};
use dioxus::prelude::*;
use rules::search::{
    COMPANIES, DAYS, EXCLUDED, EXCLUDED_COMPANIES, Filters as Narrowed, Limits, PLACES, TITLES, Wanted, pay_in,
};
use rules::words::{number, workplace_name};
use ui::{Among, Button, Filter, Filters, Icon, Look, Opt, Sign, Size, Tags};

/// A change to the search as it is when it is made: two can come before the page is drawn again, and the second one keeps
/// the first.
pub type Change = Callback<Box<dyn FnOnce(&mut Wanted)>>;

pub fn change(to: Change, part: impl FnOnce(&mut Wanted) + 'static) {
    to.call(Box::new(part));
}

fn tick<T: PartialEq>(all: &mut Vec<T>, one: T, on: bool) {
    all.retain(|had| *had != one);
    if on {
        all.push(one);
    }
}

struct Words {
    name: &'static str,
    add: &'static str,
    of: fn(&mut Narrowed) -> &mut Vec<String>,
    limits: Limits,
    /// "Example, Inc." has a comma of its own.
    comma_belongs: bool,
}

const LISTS: [Words; 3] = [
    Words {
        name: "Only these companies",
        add: "Any company",
        of: |filters| &mut filters.company,
        limits: COMPANIES,
        comma_belongs: true,
    },
    Words {
        name: "Without these companies",
        add: "Add a company",
        of: |filters| &mut filters.exclude_company,
        limits: EXCLUDED_COMPANIES,
        comma_belongs: true,
    },
    Words {
        name: "Without these words in the title",
        add: "Add a word",
        of: |filters| &mut filters.exclude,
        limits: EXCLUDED,
        comma_belongs: false,
    },
];

#[component]
pub fn JobFilters(
    wanted: Wanted,
    /// The sheet of a phone.
    open: bool,
    onclose: EventHandler<()>,
    onchange: Change,
    /// "Show 18 jobs"
    show: String,
    /// None when this is the search that is kept.
    onkeep: Option<EventHandler<()>>,
    #[props(default)] keeping: bool,
) -> Element {
    let in_use = InUse::of(&wanted);
    let is_any = in_use.is_any();
    let clear_all = move |_| change(onchange, |wanted| *wanted = all_cleared(wanted));
    let filters = &wanted.filters;
    let add_field = if filters.field.is_empty() {
        "Any field"
    } else {
        "Add a field"
    };
    rsx! {
        Filters {
            open,
            onclose,
            foot: rsx! {
                if is_any {
                    Button { look: Look::Bare, size: Size::Big, onclick: clear_all, "Clear all" }
                }
                Button { look: Look::Main, size: Size::Big, onclick: move |_| onclose.call(()), "{show}" }
            },
            div { class: "looks-for",
                div {
                    h3 { class: "pop-title", "Job titles" }
                    Tags { label: "Job titles", add: "Add a title", sign: Sign::Search, words: wanted.title.clone(), most: TITLES.words, longest: TITLES.longest, onchange: move |all| change(onchange, |wanted| wanted.title = all) }
                }
                div {
                    h3 { class: "pop-title", "Places" }
                    Tags { label: "Places", add: "Add a place", sign: Sign::Place, comma_belongs: true, words: wanted.place.clone(), most: PLACES.words, longest: PLACES.longest, onchange: move |all| change(onchange, |wanted| wanted.place = all) }
                }
            }
            if let Some(onkeep) = onkeep {
                Button { look: Look::Bare, class: "keep", busy: keeping.then_some("Keeping it"), onclick: move |_| onkeep.call(()),
                    Icon { sign: Sign::Keep }
                    span { class: "keep-word", "Keep this search" }
                }
            }
            div { class: "filter-row",
                div { class: "filter order-in",
                    h3 { class: "pop-title", "Order" }
                    Order { name: "order-phone", sort: wanted.sort, onchange }
                }
                Filter { id: "f-posted", name: "Posted", chosen: in_use.posted, onclear: move |()| change(onchange, |wanted| wanted.posted_within_days = super::words::ALL_DAYS),
                    div { class: "opts",
                        for days in DAYS {
                            Opt { key: "{days}", name: "posted", value: "{days}", many: false, checked: wanted.posted_within_days == days, onchange: move |_| change(onchange, move |wanted| wanted.posted_within_days = days), {days_words(days)} }
                        }
                    }
                }
                Filter { id: "f-workplace", name: "Workplace", chosen: in_use.workplace, onclear: move |()| change(onchange, |wanted| wanted.filters.workplace.clear()),
                    div { class: "opts",
                        for &one in Workplace::ALL {
                            Opt { key: "{one.as_str()}", name: "workplace", value: one.as_str(), checked: filters.workplace.contains(&one), onchange: move |on| change(onchange, move |wanted| tick(&mut wanted.filters.workplace, one, on)), {workplace_name(one)} }
                        }
                    }
                }
                Filter { id: "f-level", name: "Level", chosen: in_use.level, onclear: move |()| change(onchange, |wanted| wanted.filters.level.clear()),
                    div { class: "opts",
                        for &one in Level::ALL {
                            Opt { key: "{one.as_str()}", name: "level", value: one.as_str(), checked: filters.level.contains(&one), onchange: move |on| change(onchange, move |wanted| tick(&mut wanted.filters.level, one, on)), {level_name(one)} }
                        }
                    }
                }
                Filter { id: "f-type", name: "Type", chosen: in_use.employment, onclear: move |()| change(onchange, |wanted| wanted.filters.employment.clear()),
                    div { class: "opts",
                        for &one in Employment::ALL {
                            Opt { key: "{one.as_str()}", name: "type", value: one.as_str(), checked: filters.employment.contains(&one), onchange: move |on| change(onchange, move |wanted| tick(&mut wanted.filters.employment, one, on)), {employment_name(one)} }
                        }
                    }
                }
                Filter { id: "f-pay", name: "Pay", class: "pop-pay", chosen: in_use.pay, onclear: move |()| change(onchange, |wanted| wanted.filters.pay_from = 0),
                    Pay { from: filters.pay_from, currency: filters.pay_currency, onchange }
                }
                Filter {
                    id: "f-more",
                    name: "More",
                    class: "pop-more",
                    chosen: in_use.more,
                    onclear: move |()| change(onchange, |wanted| {
                        wanted.filters.field.clear();
                        wanted.filters.company.clear();
                        wanted.filters.exclude_company.clear();
                        wanted.filters.exclude.clear();
                        wanted.filters.visa = false;
                        wanted.filters.no_clearance = false;
                    }),
                    div { class: "more",
                        div {
                            span { class: "label", "Field of work" }
                            Among {
                                label: "Field of work",
                                add: add_field,
                                offers: Field::ALL.iter().map(|one| field_name(*one)).collect::<Vec<_>>(),
                                chosen: Field::ALL.iter().map(|one| filters.field.contains(one)).collect::<Vec<_>>(),
                                onchange: move |(at, on): (usize, bool)| change(onchange, move |wanted| {
                                    if let Some(one) = Field::ALL.get(at) {
                                        tick(&mut wanted.filters.field, *one, on);
                                    }
                                }),
                            }
                        }
                        for Words { name , add , of , limits , comma_belongs } in LISTS {
                            div { key: "{name}",
                                span { class: "label", "{name}" }
                                Tags { label: name, add, comma_belongs, words: of(&mut filters.clone()).clone(), most: limits.words, longest: limits.longest, onchange: move |all| change(onchange, move |wanted| *of(&mut wanted.filters) = all) }
                            }
                        }
                        div { class: "more-ticks",
                            Opt { name: "visa", checked: filters.visa, onchange: move |on| change(onchange, move |wanted| wanted.filters.visa = on),
                                "I need visa sponsorship"
                            }
                            Opt { name: "clearance", checked: filters.no_clearance, onchange: move |on| change(onchange, move |wanted| wanted.filters.no_clearance = on),
                                "No security clearance or US citizenship needed"
                            }
                        }
                        p { class: "hint", "Sponsors are employers in the United States with an H-1B before." }
                    }
                }
                if is_any {
                    Button { look: Look::Bare, size: Size::Small, class: "filter-end", onclick: clear_all, "Clear all" }
                }
            }
        }
    }
}

pub fn order_name(sort: Sort) -> &'static str {
    match sort {
        Sort::Relevance => "Best match",
        Sort::Newest => "Newest",
    }
}

#[component]
pub fn Order(name: &'static str, sort: Sort, onchange: Change) -> Element {
    rsx! {
        div { class: "opts",
            for &one in Sort::ALL {
                Opt { key: "{one.as_str()}", name, value: one.as_str(), many: false, checked: one == sort, onchange: move |_| change(onchange, move |wanted| wanted.sort = one), {order_name(one)} }
            }
        }
    }
}

/// It counts when one is done with typing: after Enter, or when the field is left.
#[component]
fn Pay(from: i64, currency: Currency, onchange: Change) -> Element {
    // An address keeps no currency without a pay, so until there is one it is kept here.
    let mut chosen = use_signal(|| None::<Currency>);
    let currency = chosen().filter(|_| from == 0).unwrap_or(currency);
    let mut typed = use_signal(|| None::<String>);
    let said = typed().unwrap_or_else(|| if from > 0 { number(from) } else { String::new() });
    rsx! {
        div { class: "pay",
            label { class: "label", r#for: "pay", "At least, a year" }
            div { class: "pay-in",
                input {
                    class: "field",
                    id: "pay",
                    name: "pay",
                    inputmode: "numeric",
                    autocomplete: "off",
                    placeholder: "80,000",
                    enterkeyhint: "done",
                    value: "{said}",
                    oninput: move |event| typed.set(Some(event.value())),
                    onchange: move |event| {
                        typed.set(None);
                        let from = pay_in(&event.value());
                        change(onchange, move |wanted| {
                            wanted.filters.pay_from = from;
                            wanted.filters.pay_currency = currency;
                        });
                    },
                }
                select {
                    class: "field",
                    name: "currency",
                    "aria-label": "Currency",
                    onchange: move |event| {
                        let Some(currency) = Currency::named(&event.value()) else { return };
                        chosen.set(Some(currency));
                        change(onchange, move |wanted| wanted.filters.pay_currency = currency);
                    },
                    for &one in Currency::ALL {
                        option { key: "{one.as_str()}", value: one.as_str(), selected: one == currency, {one.as_str()} }
                    }
                }
            }
            p { class: "hint", "Leaves out jobs that do not say what they pay." }
        }
    }
}
