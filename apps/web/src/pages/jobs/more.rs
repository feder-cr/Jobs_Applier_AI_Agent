//! The jobs after the first fifty.
use super::asked::{Asked, at};
use super::compare::Compare;
use super::known::Later;
use contract::{ApiError, Job, JobPage};
use dioxus::core::Task;
use dioxus::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use ui::{Button, Trouble, use_act, use_device};

/// A list that is shorter than this ends in sight, and goes on when someone says so.
const LONG: usize = 20;

#[derive(Clone, PartialEq)]
pub struct More {
    pub jobs: Vec<Job>,
    /// Whether there is more to look through.
    pub is_there: bool,
    /// Whether that was tried already.
    pub was_tried: bool,
    busy: bool,
    trouble: Option<String>,
    /// Reads the next page. True after a press: then the focus goes on with the first of the new ones.
    load: Callback<bool>,
}

/// `first` is the page the search began with.
pub fn use_more(asked: Memo<Asked>, compare: Compare, first: Option<&JobPage>) -> More {
    let device = use_device();
    let act = use_act();
    let mut later = use_signal(Later::default);
    let mut trouble = use_signal(|| None::<(Asked, String)>);
    let now = asked();
    let next = first.and_then(|first| later.read().next(&now, first.next_cursor.clone()));
    let is_there = next.is_some();

    let last = use_hook(|| Rc::new(Cell::new(None::<Task>)));
    let before = last.clone();
    use_effect(move || {
        // What was still to come belongs to the search before this one.
        _ = asked();
        if let Some(task) = before.take() {
            task.cancel();
        }
    });
    let load = use_callback(move |was_pressed: bool| {
        let Some(cursor) = next.clone().filter(|_| !act.is_busy()) else {
            return;
        };
        let (of, device) = (asked(), device.clone());
        let load = spawn(async move {
            let page = compare.find(of.search.clone(), Some(cursor));
            let page = act.run(async { page.await.map_err(ApiError::from) }).await;
            match page {
                Ok(page) => {
                    let new = page.jobs.first().map(|job| at(&of.search, Some(&job.listing_id)));
                    trouble.set(None);
                    later.write().take_in(&of, page);
                    if let Some(new) = new.filter(|_| was_pressed) {
                        // Once it is drawn.
                        dioxus_timers::sleep(Duration::from_millis(30)).await;
                        device.focus(&format!(".row[href=\"{new}\"]"));
                    }
                }
                Err(refusal) => trouble.set(Some((of, refusal.message))),
            }
        });
        last.set(Some(load));
    });
    More {
        jobs: later.read().jobs(&now).to_vec(),
        is_there,
        was_tried: later.read().is_read(&now),
        busy: act.is_busy(),
        trouble: trouble().filter(|(of, _)| *of == now).map(|(_, words)| words),
        load,
    }
}

/// At the end of the list. In a long one the next page is asked for as soon as someone gets here.
#[component]
pub fn MoreJobs(more: More, shown: usize) -> Element {
    let More {
        load, busy, trouble, ..
    } = more;
    let goes_on = shown >= LONG && trouble.is_none();
    rsx! {
        div {
            class: "list-more",
            onvisible: move |event| {
                if goes_on && event.is_intersecting().unwrap_or(false) {
                    load.call(false);
                }
            },
            Button { busy: busy.then_some("Looking"), onclick: move |_| load.call(true), "Show more jobs" }
            Trouble { words: trouble }
        }
    }
}

/// The same where nothing was found yet: a search that is not at its end.
#[component]
pub fn LookFurther(more: More) -> Element {
    let More {
        load,
        busy,
        trouble,
        was_tried,
        ..
    } = more;
    rsx! {
        Button { size: ui::Size::Big, busy: busy.then_some("Looking"), onclick: move |_| load.call(true), "Look further" }
        div { role: "status",
            if let Some(words) = trouble {
                p { class: "wrong", "{words}" }
            } else if was_tried && !busy {
                p { "Nothing there either. There is more to look through." }
            }
        }
    }
}
