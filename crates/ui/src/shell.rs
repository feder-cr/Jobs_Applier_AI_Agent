//! What stands around every page of the app: the places at the side, or in a bar at the foot of a phone.
use crate::dark::use_dark;
use crate::device::{Keeping, use_device};
use crate::hawk::HearingHawk;
use crate::keys::show_keys;
use crate::link::Anchor;
use crate::over::Pop;
use crate::say::Trouble;
use crate::signs::{Count, Icon, Sign};
use dioxus::prelude::*;
use dioxus::router::NavigationTarget;

/// The places of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Jobs,
    Applications,
    Inbox,
    Resume,
    Profile,
    Ai,
    Packs,
    Account,
    Connect,
    /// On a phone: what does not fit in the bar.
    You,
}

/// The six at the side.
const SIDE: [Place; 6] = [
    Place::Jobs,
    Place::Applications,
    Place::Inbox,
    Place::Resume,
    Place::Profile,
    Place::Ai,
];
/// The five at the foot of a phone.
const TABS: [Place; 5] = [
    Place::Jobs,
    Place::Applications,
    Place::Inbox,
    Place::Resume,
    Place::You,
];

impl Place {
    pub const ALL: [Place; 10] = [
        Place::Jobs,
        Place::Applications,
        Place::Inbox,
        Place::Resume,
        Place::Profile,
        Place::Ai,
        Place::Packs,
        Place::Account,
        Place::Connect,
        Place::You,
    ];

    pub fn path(self) -> &'static str {
        match self {
            Place::Jobs => "/jobs",
            Place::Applications => "/applications",
            Place::Inbox => "/inbox",
            Place::Resume => "/resume",
            Place::Profile => "/profile",
            Place::Ai => "/ai",
            Place::Packs => "/packs",
            Place::Account => "/account",
            Place::Connect => "/connect",
            Place::You => "/you",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Place::Jobs => "Jobs",
            Place::Applications => "Applications",
            Place::Inbox => "Inbox",
            Place::Resume => "Resume",
            Place::Profile => "Profile",
            Place::Ai => "Your AI",
            Place::Packs => "Packs",
            Place::Account => "Account",
            Place::Connect => "Connect an app",
            Place::You => "You",
        }
    }

    pub fn sign(self) -> Sign {
        match self {
            Place::Jobs => Sign::Jobs,
            Place::Applications => Sign::Applications,
            Place::Inbox => Sign::Inbox,
            Place::Resume => Sign::Resume,
            Place::Profile => Sign::Profile,
            Place::Ai => Sign::Ai,
            Place::Packs => Sign::Left,
            Place::Connect => Sign::App,
            Place::Account | Place::You => Sign::Me,
        }
    }

    /// Where an address belongs: "/jobs/123" to the jobs.
    pub fn of(address: &str) -> Option<Place> {
        let first = address.trim_start_matches('/').split(['/', '?', '#']).next()?;
        Place::ALL.into_iter().find(|place| &place.path()[1..] == first)
    }

    /// Its place in the bar of a phone.
    fn tab(self) -> Place {
        if TABS.contains(&self) { self } else { Place::You }
    }
}

/// "12,045"
fn number(count: u32) -> String {
    match (count / 1000, count % 1000) {
        (0, rest) => rest.to_string(),
        (thousands, rest) => format!("{thousands},{rest:03}"),
    }
}

/// "15 applications left"
fn left_words(left: u32) -> String {
    format!("{} application{} left", number(left), if left == 1 { "" } else { "s" })
}

/// How the person wants the side. Without a choice the width of the window decides.
#[derive(Clone, Copy, PartialEq)]
enum Fold {
    Folded,
    Open,
}

impl Fold {
    const KEPT: &str = "aihawk-side";

    fn word(self) -> &'static str {
        match self {
            Fold::Folded => "folded",
            Fold::Open => "open",
        }
    }
}

/// The app around a page. The page brings its own `<main id="page">`.
#[component]
pub fn Shell(
    /// Where this page belongs. None on a page that is not there.
    here: Option<Place>,
    /// How many applications wait for the person.
    waiting: u32,
    /// How much mail does.
    mail: u32,
    /// How many applications can still be sent, where that is known.
    left: Option<u32>,
    /// What more of them cost, where they are on sale: "100 more for $6".
    more: Option<String>,
    /// The person.
    name: String,
    /// False while the foot of a phone belongs to a form.
    #[props(default = true)]
    tabs: bool,
    /// As a picture of itself on the page that says how it works, where it stands in something `inert`: folded, and no page
    /// of its own.
    #[props(default)]
    pictured: bool,
    children: Element,
) -> Element {
    let counts = move |place| match place {
        Place::Applications => waiting,
        Place::Inbox => mail,
        _ => 0,
    };
    let is_me = matches!(here, Some(Place::Account | Place::Connect));
    // What has no button of its own there is behind the last one.
    let tab = here.map_or(Place::You, Place::tab);
    let places = rsx! {
        for place in SIDE {
            li { key: "{place.path()}",
                NavLink { place, is_here: here == Some(place), count: counts(place) }
            }
        }
    };
    let is_packs = here == Some(Place::Packs);
    let packs = match (left, more) {
        (Some(left), Some(price)) => rsx! { More { left, price, is_here: is_packs } },
        _ => rsx! { NavLink { place: Place::Packs, is_here: is_packs, says: left.map(left_words) } },
    };
    let foot = rsx! {
        {packs}
        button {
            class: "nav",
            r#type: "button",
            popovertarget: ME,
            title: "{name}",
            "aria-current": is_me.then_some("page"),
            Icon { sign: Sign::Me }
            span { class: "nav-word", "{name}" }
        }
    };
    let bar = rsx! {
        for place in TABS {
            Tab { key: "{place.path()}", place, is_here: tab == place, count: counts(place) }
        }
    };
    rsx! {
        Around { places, foot, menu: rsx! { Me {} }, bar: tabs.then_some(bar), pictured, {children} }
    }
}

/// The same around a page that anyone may see, for who is not signed in: the jobs, what this is, and the way in.
#[component]
pub fn OpenShell(
    here: Option<Place>,
    /// The page that says how it works. It is no page of the program, so the browser loads it.
    how: &'static str,
    /// The way to sign in, and back to this page.
    sign_in: String,
    children: Element,
) -> Element {
    let is_here = here == Some(Place::Jobs);
    let how_words = "How it works";
    let sign_in_words = "Sign in";
    rsx! {
        Around {
            top: rsx! {
                // A phone shows no side, and whoever comes for the first time should see where they are.
                div { class: "brand phone-top",
                    HearingHawk {}
                    "AIHawk"
                }
            },
            places: rsx! {
                li {
                    NavLink { place: Place::Jobs, is_here }
                }
                li {
                    a { class: "nav", href: how, title: how_words,
                        Icon { sign: Sign::How }
                        span { class: "nav-word", "{how_words}" }
                    }
                }
            },
            foot: rsx! {
                Anchor { class: "nav", to: sign_in.clone(), current: None, title: sign_in_words,
                    Icon { sign: Sign::Me }
                    span { class: "nav-word", "{sign_in_words}" }
                }
            },
            bar: rsx! {
                Tab { place: Place::Jobs, is_here }
                a { class: "tab", href: how,
                    span { class: "tab-icon", Icon { sign: Sign::How } }
                    "{how_words}"
                }
                Anchor { class: "tab", to: sign_in, current: None,
                    span { class: "tab-icon", Icon { sign: Sign::Me } }
                    "{sign_in_words}"
                }
            },
            {children}
        }
    }
}

/// The side, the page, and the bar at the foot of a phone.
#[component]
fn Around(
    /// On a phone, over the page.
    top: Option<Element>,
    /// Each in a `li`.
    places: Element,
    foot: Element,
    /// What the foot opens.
    menu: Option<Element>,
    bar: Option<Element>,
    #[props(default)] pictured: bool,
    children: Element,
) -> Element {
    let device = use_device();
    let mut fold = use_signal(|| None::<Fold>);
    let mut is_wide = use_signal(|| true);
    let keeps = device.clone();
    use_effect(move || {
        let kept = keeps.kept(Fold::KEPT, Keeping::Always);
        fold.set(
            [Fold::Folded, Fold::Open]
                .into_iter()
                .find(|fold| kept.as_deref() == Some(fold.word())),
        );
    });
    let turn = move |_| {
        let now = if is_wide() { Fold::Folded } else { Fold::Open };
        fold.set(Some(now));
        device.keep(Fold::KEPT, Some(now.word()), Keeping::Always);
    };
    rsx! {
        if !pictured {
            a { class: "skip", href: "#page", "Skip to the page" }
        }
        div { class: "app", "data-side": if pictured { Some("folded") } else { fold().map(Fold::word) },
            nav {
                class: "side",
                "aria-label": "Places",
                onresize: move |event| {
                    if let Ok(size) = event.get_border_box_size() {
                        is_wide.set(size.width > 100.0);
                    }
                },
                div { class: "brand",
                    HearingHawk {}
                    span { class: "brand-word", "AIHawk" }
                    button {
                        class: "fold",
                        r#type: "button",
                        "aria-label": "Fold the sidebar",
                        "aria-expanded": "{is_wide}",
                        onclick: turn,
                        Icon { sign: Sign::Fold }
                    }
                }
                ul { {places} }
                div { class: "side-foot", {foot} }
                {menu}
            }
            {top}
            {children}
            if let Some(bar) = bar {
                nav { class: "tabs", "aria-label": "Places", {bar} }
            }
        }
    }
}

/// One place in the bar of a phone.
#[component]
fn Tab(place: Place, is_here: bool, #[props(default)] count: u32) -> Element {
    rsx! {
        Anchor { class: "tab", to: place.path(), current: is_here.then_some("page"),
            span { class: "tab-icon",
                Icon { sign: place.sign() }
                Count { n: count }
            }
            {place.name()}
        }
    }
}

#[component]
fn NavLink(
    place: Place,
    is_here: bool,
    #[props(default)] count: u32,
    /// In the place of its name: "15 applications left".
    says: Option<String>,
) -> Element {
    let says = says.unwrap_or_else(|| place.name().to_owned());
    rsx! {
        // Folded to the icons, only the title says where each one leads.
        Anchor { class: "nav", to: place.path(), current: is_here.then_some("page"), title: says.clone(),
            Icon { sign: place.sign() }
            span { class: "nav-word", "{says}" }
            Count { n: count }
        }
    }
}

/// How many applications are left, and the way to more. Its button is dark, because the yellow one is for what the page is
/// about. With none left, that is this.
#[component]
fn More(
    left: u32,
    /// "100 more for $6"
    price: String,
    is_here: bool,
) -> Element {
    let words = left_words(left);
    let class = if left == 0 { "to-packs is-none" } else { "to-packs" };
    rsx! {
        Anchor {
            class,
            to: Place::Packs.path(),
            current: is_here.then_some("page"),
            title: words.clone(),
            // Folded, the side has room for no more than the sign and the number.
            Icon { sign: Place::Packs.sign() }
            span { class: "to-packs-number", "aria-hidden": "true", {number(left)} }
            span { class: "to-packs-words",
                b { "{words}" }
                span { class: "soft", "{price}" }
                span { class: "btn", "Get more" }
            }
        }
    }
}

const ME: &str = "me";

/// The menu of the account.
#[component]
fn Me() -> Element {
    let device = use_device();
    let to_keys = {
        let device = device.clone();
        move |_| {
            device.close_menu(ME);
            show_keys();
        }
    };
    rsx! {
        Pop { id: ME, name: "Your account", class: "pop-up",
            for place in [Place::Account, Place::Connect] {
                Anchor {
                    key: "{place.path()}",
                    class: "nav",
                    to: place.path(),
                    // The page changes under it, and the menu is not a page.
                    go: {
                        let device = device.clone();
                        move |()| {
                            device.close_menu(ME);
                            navigator().push(place.path());
                        }
                    },
                    Icon { sign: place.sign() }
                    {place.name()}
                }
            }
            button { class: "nav", r#type: "button", onclick: to_keys,
                Icon { sign: Sign::Keys }
                "Keys"
            }
            DarkSwitch { class: "nav",
                Icon { sign: Sign::Moon }
                "Dark mode"
            }
            Trouble { words: use_dark().trouble() }
        }
    }
}

/// Light or dark, wherever one can choose it: in the menu of the account, on its page, and on the phone under You.
/// `children` stand before the switch. Put [`Trouble`] near it, with what [`Dark::trouble`](crate::Dark::trouble) says.
#[component]
pub fn DarkSwitch(
    class: &'static str,
    #[props(extends = GlobalAttributes)] attributes: Vec<Attribute>,
    children: Element,
) -> Element {
    let dark = use_dark();
    rsx! {
        button {
            class,
            r#type: "button",
            role: "switch",
            "aria-checked": "{dark.is_on()}",
            onclick: move |_| dark.flip(),
            ..attributes,
            {children}
            span { class: "switch" }
        }
    }
}

/// A way back over what is open on a phone, where it lies over the list. After a press in that list it is a step back, so
/// that the list is where it was. Otherwise it goes there.
#[component]
pub fn Back(#[props(into)] to: NavigationTarget, children: Element) -> Element {
    let list = to.clone();
    let back = move |()| {
        if crate::list::is_behind(&list) {
            navigator().go_back();
        } else {
            navigator().push(list.clone());
        }
    };
    rsx! {
        Anchor { class: "pane-back", to, current: None, go: back,
            Icon { sign: Sign::Back }
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;

    #[test]
    fn each_address_belongs_to_one_place() {
        assert_eq!(Place::of("/jobs"), Some(Place::Jobs));
        assert_eq!(Place::of("/jobs/3f0e?at=2"), Some(Place::Jobs));
        assert_eq!(Place::of("/applications/7/review"), Some(Place::Applications));
        assert_eq!(Place::of("/jobsearch"), None);
        assert_eq!(Place::of("/"), None);
        for place in Place::ALL {
            assert_eq!(Place::of(place.path()), Some(place));
            assert!(TABS.contains(&place.tab()));
        }
    }

    #[test]
    fn one_is_one() {
        assert_eq!(left_words(1), "1 application left");
        assert_eq!(left_words(15), "15 applications left");
        assert_eq!(left_words(0), "0 applications left");
        assert_eq!(left_words(1000), "1,000 applications left");
        assert_eq!(left_words(12045), "12,045 applications left");
    }

    #[derive(Routable, Clone, PartialEq)]
    enum Route {
        #[route("/")]
        Start {},
        #[route("/inbox")]
        Inbox {},
        #[route("/packs")]
        Packs {},
    }

    #[component]
    fn Start() -> Element {
        rsx! {
            Shell { here: None, waiting: 1, mail: 0, left: 1, more: "100 more for $6", name: "Ada Rossi", main { id: "page" } }
        }
    }

    #[component]
    fn Inbox() -> Element {
        rsx! {
            Shell { here: Place::Inbox, waiting: 1, mail: 0, more: "100 more for $6", name: "Ada Rossi", main { id: "page" } }
        }
    }

    #[component]
    fn Packs() -> Element {
        rsx! {
            Shell { here: Place::Packs, waiting: 1, mail: 0, left: 0, more: "100 more for $6", name: "Ada Rossi", main { id: "page" } }
        }
    }

    fn app() -> Element {
        let keep = use_callback(|_| Box::pin(async { Ok(()) }) as crate::device::Later<_>);
        crate::dark::use_dark_provider(false, keep);
        rsx! { Router::<Route> {} }
    }

    #[tokio::test(start_paused = true)]
    async fn the_place_one_is_in_is_marked_and_what_waits_is_read_out() {
        let mut page = Page::open(app).await;
        for name in ["Inbox", "Ada Rossi"] {
            assert_eq!(page.attribute(name, "title"), Some(name), "folded, it has no words");
        }
        assert_eq!(page.attribute("Inbox", "aria-current"), None);
        page.press("Inbox").await;
        assert_eq!(page.attribute("Inbox", "aria-current"), Some("page"));
        assert_eq!(page.attribute("Jobs", "aria-current"), None);
        assert!(page.has("Applications, 1 waits for you"));
        assert!(page.has("Packs"), "how many are left is not known");
    }

    #[tokio::test(start_paused = true)]
    async fn beside_how_many_are_left_is_the_way_to_more_and_its_price() {
        let mut page = Page::open(app).await;
        assert_eq!(page.attribute(".to-packs", "href"), Some("/packs"));
        assert_eq!(page.attribute(".to-packs", "title"), Some("1 application left"));
        assert_eq!(
            page.says_at(".to-packs-words"),
            "1 application left100 more for $6Get more"
        );
        page.press(".to-packs").await;
        assert_eq!(page.attribute(".to-packs", "aria-current"), Some("page"));
        assert_eq!(
            page.attribute(".to-packs", "class"),
            Some("to-packs is-none"),
            "none are left"
        );
        page.press("Inbox").await;
        assert_eq!(page.attribute("Packs", "href"), Some("/packs"));
        assert!(!page.has(".to-packs"), "how many are left is not known");
    }

    #[tokio::test(start_paused = true)]
    async fn whoever_is_not_signed_in_sees_the_jobs_what_this_is_and_the_way_in() {
        fn app() -> Element {
            rsx! { Router::<Open> {} }
        }
        #[derive(Routable, Clone, PartialEq)]
        enum Open {
            #[route("/")]
            Look {},
            #[route("/sign-in?:next")]
            Next { next: String },
        }
        #[component]
        fn Look() -> Element {
            rsx! {
                OpenShell { here: Place::Jobs, how: "/about", sign_in: "/sign-in?next=x", main { id: "page" } }
            }
        }
        #[component]
        fn Next(next: String) -> Element {
            rsx! { p { class: "in", "{next}" } }
        }
        let mut page = Page::open(app).await;
        assert_eq!(page.attribute("Jobs", "aria-current"), Some("page"));
        assert_eq!(page.attribute("How it works", "href"), Some("/about"));
        for link in ["Jobs", "How it works", "Sign in"] {
            assert_eq!(page.attribute(link, "title"), Some(link), "folded, it has no words");
        }
        for of_a_person in ["Applications", "Inbox", "Resume", "Packs", "Dark mode"] {
            assert!(!page.has(of_a_person), "{of_a_person}");
        }
        page.press("Sign in").await;
        assert_eq!(page.says_at(".in"), "x");
    }

    #[tokio::test(start_paused = true)]
    async fn the_side_stays_as_it_was_folded() {
        let mut page = Page::open(app).await;
        assert_eq!(page.attribute(".app", "data-side"), None, "the width decides");
        page.press("Fold the sidebar").await;
        assert_eq!(page.attribute(".app", "data-side"), Some("folded"));
        page.press("Inbox").await;
        assert_eq!(page.attribute(".app", "data-side"), Some("folded"));
    }
}
