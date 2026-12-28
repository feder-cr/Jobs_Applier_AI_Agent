//! What was found: in groups by how well it fits, or the newest first, and the picking of several.
use super::asked::{Search, at};
use super::filters::{Change, Order, order_name};
use super::more::{More, MoreJobs};
use super::nothing::ToFilters;
use super::open::{mark, place_facts};
use super::words::{fit, state_words};
use crate::pages::applications::is_going;
use crate::when::Now;
use contract::{Job, JobApplication, ListingId, Sort};
use dioxus::prelude::*;
use rules::words::{age, pay_words};
use ui::{Button, Fit, Group, Look, Menu, Pick, PickBar, Row, RowBones, Size, State, use_device};

/// The jobs someone picked, which stay picked while they look for others.
#[derive(Clone, Copy, PartialEq)]
pub struct Picks {
    pub is_on: Signal<bool>,
    pub jobs: Signal<Vec<Job>>,
}

impl Picks {
    pub fn pick(mut self, job: &Job, on: bool) {
        let mut jobs = self.jobs.write();
        jobs.retain(|had| had.listing_id != job.listing_id);
        if on && job.application.is_none() {
            jobs.push(job.clone());
        }
    }

    pub fn has(self, id: &ListingId) -> bool {
        self.jobs.read().iter().any(|job| job.listing_id == *id)
    }

    /// Picking ends, or it begins with none.
    pub fn turn(mut self) {
        self.is_on.toggle();
        self.jobs.set(vec![]);
    }
}

#[component]
pub fn List(
    /// "18 jobs"
    title: String,
    search: Search,
    /// None while they are looked for.
    groups: Option<Vec<(Option<Fit>, Vec<Job>)>>,
    sort: Sort,
    /// Nobody said yet what to look for, so there is no order to choose.
    is_opening: bool,
    onchange: Change,
    /// Beside the list, or over it.
    open: Option<ListingId>,
    now: Now,
    /// None for a visitor, who can prepare one job at a time.
    picks: Option<Picks>,
    /// It is asked about the picked ones, so the yellow button is there.
    is_asking: bool,
    onprepare: EventHandler<()>,
    /// How many are in use, for the button of a phone.
    filters: usize,
    onfilters: EventHandler<()>,
    /// Over the first job: the resume, a place nobody knows, what went wrong, and who judged how they fit.
    note: Element,
    more: More,
) -> Element {
    let device = use_device();
    let choose = use_callback(move |part| {
        onchange.call(part);
        device.close_menu("order");
    });
    let picking = picks.filter(|picks| (picks.is_on)());
    let is_on = picking.is_some();
    // Nothing was compared, or they are in the order of their age.
    let is_flat = matches!(groups.as_deref(), Some([(None, _)]));
    let count = groups.iter().flatten().map(|(_, jobs)| jobs.len()).sum::<usize>();
    let row = |job: &Job| {
        let application = job.application.as_ref();
        let state = application
            .map(|JobApplication { application_id, status }| state_words(*status, is_going(application_id, *status)));
        let picked = job.clone();
        rsx! {
            Row {
                key: "{job.listing_id}",
                to: at(&search, Some(&job.listing_id)),
                title: job.title.clone(),
                company: job.company.clone(),
                logo: job.logo.clone(),
                when: job.posted_at.as_ref().map(|at| age(at, &now.here())).unwrap_or_default(),
                end: state.map(|(words, tone)| rsx! { State { mark: mark(tone), "{words}" } }),
                facts: place_facts(job),
                pay: job.salary.as_deref().map(pay_words),
                fit: fit(job).filter(|_| is_flat),
                open: open.as_ref() == Some(&job.listing_id) && !is_on,
                pick: picks.filter(|_| application.is_none()).map(|picks| Pick {
                    is_on: picks.has(&job.listing_id),
                    onpick: EventHandler::new(move |on| picks.pick(&picked, on)),
                }),
            }
        }
    };
    rsx! {
        section { class: "list", "aria-label": "Jobs", "data-picking": is_on.then_some(""),
            header { class: "list-head",
                h1 { "{title}" }
                if groups.is_some() {
                    if !is_opening {
                        Menu { id: "order", name: "Order", says: order_name(sort), class: "order",
                            Order { name: "order", sort, onchange: choose }
                        }
                    }
                    if let Some(picks) = picks {
                        Button { look: Look::Bare, size: Size::Small, aria_pressed: "{is_on}", onclick: move |_| picks.turn(),
                            if is_on { "Done" } else { "Pick" }
                        }
                    }
                }
                ToFilters { count: filters, size: Size::Small, onopen: onfilters }
            }
            div { class: "list-body",
                {note}
                match &groups {
                    None => rsx! { RowBones {} },
                    Some(groups) if is_flat => rsx! {
                        ul { class: "rows",
                            for job in groups.iter().flat_map(|(_, jobs)| jobs) {
                                {row(job)}
                            }
                        }
                    },
                    Some(groups) => rsx! {
                        for (fit , jobs) in groups {
                            Group {
                                key: "{fit:?}",
                                name: fit.map_or("Not scored yet", Fit::words),
                                fit: *fit,
                                for job in jobs {
                                    {row(job)}
                                }
                            }
                        }
                    },
                }
                if groups.is_some() && more.is_there {
                    MoreJobs { more, shown: count }
                }
            }
            if let Some(picks) = picking {
                PickBar { count: picks.jobs.read().len(), asked: is_asking, onprepare }
            }
        }
    }
}
