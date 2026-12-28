//! What stands around the pages of the app: the places at the side for who is signed in. Everyone else has the jobs with the
//! way in beside them, a page alone where anyone may see it, and else the page to sign in.
use crate::answer::{GoOn, sign_in_here};
use crate::data::{self, Me};
use crate::pages::Whole;
use crate::route::Route;
use contract::Pack;
use dioxus::prelude::*;
use rules::words::{dollars, number};
use ui::{OpenShell, Place, Shell};

/// Who is signed in, for the pages inside of the frame. They may change what it says: how many wait, how many are left.
#[derive(Clone, Copy, PartialEq)]
pub struct Person(pub Signal<Me>);

/// "100 more for $6"
pub fn more_words(pack: &Pack) -> String {
    format!("{} more for {}", number(pack.applications), dollars(pack.amount_cents))
}

#[component]
pub fn Frame() -> Element {
    let me = use_loader(data::me)?;
    let route = use_route::<Route>();
    match (me(), route) {
        (Some(me), _) => rsx! { Inside { me } },
        (None, route @ Route::Jobs { .. }) => rsx! {
            OpenShell { here: Place::of(&route.to_string()), how: "/about", sign_in: sign_in_here(), Whole {} }
        },
        (None, route) if route.is_for_anyone() => rsx! { Outlet::<Route> {} },
        (None, _) => rsx! { GoOn { to: sign_in_here() } },
    }
}

#[component]
fn Inside(me: Me) -> Element {
    let person = use_context_provider(|| Person(Signal::new(me)));
    let mail = use_resource(|| async { data::mail_waiting().await.unwrap_or(0) });
    let route = use_route::<Route>();
    let here = Place::of(&route.to_string());
    let Me {
        name,
        waiting,
        left,
        more,
    } = person.0();
    rsx! {
        Shell {
            here,
            waiting,
            mail: mail().unwrap_or(0),
            left,
            more: more.as_ref().map(more_words),
            name,
            // The foot of a phone belongs to the form there.
            tabs: !matches!(route, Route::Review { .. }),
            Whole {}
        }
    }
}
