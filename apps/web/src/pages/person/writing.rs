//! What someone is writing about themselves, beside what the server has of it.
use super::forms::{About, Mistakes, as_asked, found_wrong, kept, to_send};
use crate::data::full_name;
use crate::data::person::save_profile;
use crate::frame::Person;
use contract::{Details, Profile, ProfilePatch, Search};
use dioxus::prelude::*;
use rules::details::tidy;
use std::rc::Rc;
use ui::{Act, Device, use_act, use_device};

#[derive(Clone, PartialEq)]
pub struct Writing {
    pub saved: Signal<Profile>,
    pub details: Signal<Details>,
    pub search: Signal<Search>,
    pub wrong: Signal<Mistakes>,
    pub trouble: Signal<Option<String>>,
    act: Act,
    person: Person,
    device: Hands,
}

/// The device, which is the same one for as long as the page is there.
#[derive(Clone)]
struct Hands(Rc<dyn Device>);

impl PartialEq for Hands {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

pub fn use_writing(first: Profile) -> Writing {
    let details = use_signal(|| first.details.clone());
    let search = use_signal(|| as_asked(&first.search));
    Writing {
        saved: use_signal(|| first),
        details,
        search,
        wrong: use_signal(Mistakes::new),
        trouble: use_signal(|| None),
        act: use_act(),
        person: use_context(),
        device: Hands(use_device()),
    }
}

impl Writing {
    pub fn is_busy(&self) -> bool {
        self.act.is_busy()
    }

    /// Whether something was changed and is not saved.
    pub fn is_touched(&self) -> bool {
        let saved = self.saved.read();
        tidy(self.details.cloned()) != tidy(saved.details.clone()) || *self.search.read() != as_asked(&saved.search)
    }

    /// The server knows something new: a resume was read, or is gone. What is being written stays.
    pub fn learn(&mut self, now: Profile) {
        let before = self.saved.peek().clone();
        self.take_in(now, &before.details, &as_asked(&before.search));
    }

    /// `details` and `search` are what the server had of each before it knew `now`.
    fn take_in(&mut self, now: Profile, details: &Details, search: &Search) {
        let written = self.details.peek().clone();
        self.details.set(kept(&written, details, &now.details));
        let written = self.search.peek().clone();
        self.search.set(kept(&written, search, &as_asked(&now.search)));
        if let Some(name) = full_name(&now.details) {
            self.person.0.write().name = name;
        }
        self.saved.set(now);
    }

    /// Whether it is saved now. When not, the page says why, and the focus is at the first field that is wrong.
    pub async fn save(&mut self, about: About) -> bool {
        if self.act.is_busy() {
            return false;
        }
        self.trouble.set(None);
        let (before, details, search) = (self.saved.cloned(), self.details.cloned(), self.search.cloned());
        let patch = match to_send(&before, &details, &search, about) {
            Ok(patch) => patch,
            Err(wrong) => {
                self.show(wrong);
                return false;
            }
        };
        self.wrong.set(Mistakes::new());
        if patch == ProfilePatch::default() {
            return true;
        }
        let answer = self.act.run(async { save_profile(patch).await.map_err(Into::into) });
        match answer.await {
            Ok(now) => {
                // Only what was sent is what the server had. The rest is still being written.
                let search_before = as_asked(&before.search);
                let details = if about == About::Search {
                    &before.details
                } else {
                    &details
                };
                let search = if about == About::Details {
                    &search_before
                } else {
                    &search
                };
                self.take_in(now, details, search);
                true
            }
            Err(refusal) => {
                self.show(found_wrong(&refusal.extra));
                self.trouble.set(Some(refusal.message));
                false
            }
        }
    }

    fn show(&mut self, wrong: Mistakes) {
        let is_known = !wrong.is_empty();
        self.wrong.set(wrong);
        if is_known {
            let device = self.device.0.clone();
            // Once the fields say so.
            spawn(async move {
                dioxus_timers::sleep(std::time::Duration::ZERO).await;
                device.focus("[aria-invalid], .tags:has(~ .wrong) input");
            });
        }
    }
}
