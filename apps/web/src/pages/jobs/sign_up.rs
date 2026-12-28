//! For who is not signed in and wants to apply: the same question for an address and a code as on the page to sign in, over
//! the job it is about.
use super::asked::{Search, to_prepare};
use crate::data::jobs::noted;
use crate::data::signed_in;
use crate::pages::sign_in::{FOR_A_JOB, Steps, Where, is_code_sent};
use contract::{FromAJob, Job};
use dioxus::prelude::*;
use rules::next::{HOME, safe_next};
use std::cell::Cell;
use std::rc::Rc;
use ui::device::Keeping;
use ui::use_device;

#[component]
pub fn SignUp(
    /// None while nobody wants to apply.
    job: Signal<Option<Job>>,
    search: Search,
) -> Element {
    let device = use_device();
    let asked = job();
    let next = asked.as_ref().map(|job| to_prepare(&search, &job.listing_id));
    let is_new = use_hook(|| Rc::new(Cell::new(true)));
    // A phone may drop the tab while they look for the code, and then it opens again.
    use_effect(use_reactive!(|next| {
        if is_new.replace(false) && next.is_none() {
            let kept = device
                .kept(FOR_A_JOB, Keeping::Visit)
                .filter(|_| is_code_sent(&*device));
            if let Some(back) = kept.as_deref().and_then(safe_next) {
                navigator().replace(back);
                return;
            }
        }
        device.keep(FOR_A_JOB, next.as_deref(), Keeping::Visit);
        if let Some(next) = next {
            let device = device.clone();
            spawn(async move {
                // In another tab, since this page was drawn. It asks the person then, as after signing in here.
                if signed_in().await.unwrap_or(false) {
                    if job.peek().is_some() {
                        device.open(&next);
                    }
                } else {
                    _ = noted(FromAJob::SignUpAsked).await;
                }
            });
        }
    }));
    let onclose = use_callback(move |()| job.set(None));
    rsx! {
        Steps { next: next.unwrap_or_else(|| HOME.into()), at: Where::OverJob { job: asked.map(Box::new), onclose } }
    }
}
