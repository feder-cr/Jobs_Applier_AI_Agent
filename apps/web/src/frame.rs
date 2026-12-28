//! What stands around the pages of the app: the places at the side for who is signed in, and for everyone else the way to
//! sign in, or the page alone where anyone may see it.
use crate::answer::{GoOn, sign_in_here};
use crate::data::{self, Me};
use crate::pages::Whole;
use crate::route::Route;
use dioxus::prelude::*;
use ui::{Place, Shell};

/// Who is signed in, for the pages inside of the frame. They may change what it says: how many wait, how many are left.
#[derive(Clone, Copy, PartialEq)]
pub struct Person(pub Signal<Me>);

#[component]
pub fn Frame() -> Element {
    let me = use_loader(data::me)?;
    match me() {
        Some(me) => rsx! { Inside { me } },
        None if use_route::<Route>().is_for_anyone() => rsx! { Outlet::<Route> {} },
        None => rsx! { GoOn { to: sign_in_here() } },
    }
}

#[component]
fn Inside(me: Me) -> Element {
    let person = use_context_provider(|| Person(Signal::new(me)));
    let mail = use_resource(|| async { data::mail_waiting().await.unwrap_or(0) });
    let route = use_route::<Route>();
    let here = Place::of(&route.to_string());
    let Me { name, waiting, left } = person.0();
    rsx! {
        Shell {
            here,
            waiting,
            mail: mail().unwrap_or(0),
            left,
            name,
            // The foot of a phone belongs to the form there.
            tabs: !matches!(route, Route::Review { .. }),
            Whole {}
        }
    }
}
