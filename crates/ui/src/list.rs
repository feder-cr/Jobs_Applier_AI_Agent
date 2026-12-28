//! Rows, which are one kind for jobs, applications and mail, and what is open beside them.
use crate::company::{CompanyLogo, Square};
use crate::device::use_device;
use crate::link::Anchor;
use crate::press::{Button, Look};
use crate::signs::{Fit, FitMark, Icon, Sign};
use dioxus::html::{ScrollBehavior, ScrollLogicalPosition, ScrollToOptions};
use dioxus::prelude::*;
use dioxus::router::{NavigationTarget, router};
use std::rc::Rc;

/// What a person opened last from a list.
#[derive(Clone, PartialEq)]
struct Opened {
    list: String,
    at: String,
    /// Its title gets the focus once, when it is there.
    is_new: bool,
}

static OPENED: GlobalSignal<Option<Opened>> = Signal::global(|| None);

fn address(to: &NavigationTarget) -> &str {
    let (NavigationTarget::Internal(address) | NavigationTarget::External(address)) = to;
    address
}

/// Opens something out of a list by its key, as a press on its row does. From one to the next on the same page, the list
/// stays one step back.
pub fn open_row(to: impl Into<NavigationTarget>) {
    let to = to.into();
    let here = router().full_route_string();
    let is_next = |last: &Opened| last.at == here && path(&here) == path(address(&to));
    let list = OPENED.peek().clone().filter(is_next).map(|last| last.list);
    let is_first = list.is_none();
    let opened = Opened {
        list: list.unwrap_or(here),
        at: address(&to).to_owned(),
        is_new: true,
    };
    *OPENED.write() = Some(opened);
    _ = if is_first {
        navigator().push(to)
    } else {
        navigator().replace(to)
    };
}

/// An address without what is asked in it.
fn path(address: &str) -> &str {
    address.split(['?', '#']).next().unwrap_or_default()
}

/// Scrolls until it is seen, at once.
fn bring(at: Option<Rc<MountedData>>, vertical: ScrollLogicalPosition) {
    let how = ScrollToOptions {
        behavior: ScrollBehavior::Instant,
        vertical,
        horizontal: ScrollLogicalPosition::Nearest,
    };
    if let Some(at) = at {
        spawn(async move { _ = at.scroll_to_with_options(how).await });
    }
}

/// Whether one step back leads to `list`.
pub(crate) fn is_behind(list: &NavigationTarget) -> bool {
    let here = router().full_route_string();
    OPENED
        .peek()
        .as_ref()
        .is_some_and(|opened| opened.at == here && path(&opened.list) == path(address(list)))
}

/// A fact and its icon: the pin and "Berlin".
pub type Fact = (Sign, String);

/// The box over a row while jobs are picked.
#[derive(Clone, PartialEq)]
pub struct Pick {
    pub is_on: bool,
    pub onpick: EventHandler<bool>,
}

/// One row. First the title and an age, then the company and a state, then the facts and the pay. What an application or
/// a mail has no word for stays empty: "not specified" is never written.
#[component]
pub fn Row(
    #[props(into)] to: NavigationTarget,
    title: String,
    company: String,
    logo: Option<String>,
    /// "3 h", "Yesterday", "2 days"
    #[props(default)]
    when: String,
    /// In the place of the company: what a mail is about.
    says: Option<String>,
    /// A [`State`](crate::State) at the right.
    end: Option<Element>,
    #[props(default)] facts: Vec<Fact>,
    pay: Option<String>,
    /// Where the rows are not in groups by it.
    fit: Option<Fit>,
    /// It is what stands beside the list.
    #[props(default)]
    open: bool,
    pick: Option<Pick>,
) -> Element {
    let mut row = use_signal(|| None::<Rc<MountedData>>);
    // With J and K one can open what cannot be seen yet.
    use_effect(use_reactive!(|open| {
        let row = row();
        if open {
            bring(row, ScrollLogicalPosition::Nearest);
        }
    }));
    let target = to.clone();
    rsx! {
        li { onmounted: move |at| row.set(Some(at.data())),
            if let Some(Pick { is_on, onpick }) = pick {
                input {
                    class: "pick",
                    r#type: "checkbox",
                    "aria-label": "Pick {title} at {company}",
                    checked: is_on,
                    onchange: move |event| onpick.call(event.checked()),
                }
            }
            Anchor {
                class: "row",
                to,
                current: open.then_some("true"),
                go: move |()| open_row(target.clone()),
                CompanyLogo { name: "{company}", logo }
                span { class: "row-in",
                    span { class: "row-1",
                        span { class: "row-title", "{title}" }
                        if let Some(fit) = fit {
                            FitMark { fit, says: true }
                        }
                        if !when.is_empty() {
                            span { class: "row-when", "{when}" }
                        }
                    }
                    span { class: "row-2",
                        span { class: "row-co", {says.unwrap_or(company)} }
                        {end}
                    }
                    if !facts.is_empty() || pay.is_some() {
                        span { class: "row-3",
                            span { class: "row-facts",
                                for (sign , words) in facts {
                                    span { key: "{words}",
                                        Icon { sign }
                                        span { "{words}" }
                                    }
                                }
                            }
                            if let Some(pay) = pay {
                                span { class: "row-pay", "{pay}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Rows that belong together, under a title that stays while they pass. Without rows, leave it out.
#[component]
pub fn Group(
    name: String,
    fit: Option<Fit>,
    /// A small button at the right of the title.
    end: Option<Element>,
    children: Element,
) -> Element {
    rsx! {
        section { "aria-label": "{name}",
            h2 { class: "group",
                if let Some(fit) = fit {
                    FitMark { fit }
                }
                span { "{name}" }
                {end}
            }
            ul { class: "rows", {children} }
        }
    }
}

/// At the foot of the list from the first moment of picking. The yellow button of the page is this one then.
#[component]
pub fn PickBar(
    count: usize,
    busy: Option<&'static str>,
    /// While it is asked about the picked ones: the yellow button is in the question then.
    #[props(default)]
    asked: bool,
    onprepare: EventHandler<()>,
) -> Element {
    let button = match count {
        0 => "Prepare applications".to_owned(),
        1 => "Prepare 1 application".to_owned(),
        _ => format!("Prepare {count} applications"),
    };
    rsx! {
        div { class: "picked-bar",
            span { role: "status", if count == 0 { "None picked yet" } else { "{count} picked" } }
            Button { look: if asked { Look::Plain } else { Look::Main }, disabled: count == 0, busy, onclick: move |_| onprepare.call(()), "{button}" }
        }
    }
}

/// Gray lines where the rows will be. They show after a moment, so that nothing flickers when the answer is quick. The
/// title of the list says what is waited for, as a `role="status"`.
#[component]
pub fn RowBones(#[props(default = 11)] count: usize) -> Element {
    rsx! {
        ul { class: "rows bones", "aria-hidden": "true",
            for _ in 0..count {
                li { class: "bone-row",
                    span { class: "bone bone-co" }
                    span { class: "bone" }
                    span { class: "bone" }
                }
            }
        }
    }
}

/// The same for what is open.
#[component]
pub fn PaneBones() -> Element {
    rsx! {
        div { class: "pane pane-bones bones", "aria-hidden": "true",
            div { class: "pane-in",
                div { class: "pane-head",
                    span { class: "bone bone-co-big" }
                    div { class: "bone-two",
                        span { class: "bone" }
                        span { class: "bone bone-title" }
                    }
                }
                span { class: "bone" }
                span { class: "bone bone-btn" }
                for lines in [4, 3] {
                    span { class: "bone bone-title bone-text" }
                    for _ in 0..lines {
                        span { class: "bone" }
                    }
                }
            }
        }
    }
}

/// The head of what is open: the square, the company, the title, then a line of facts. After a press on a row its title
/// gets the focus.
#[component]
pub fn PaneHead(
    /// Of the title. What is open is named by it: `aria-labelledby`.
    id: &'static str,
    title: String,
    company: String,
    logo: Option<String>,
    /// At the right of the company: a [`Go`] to its page.
    go: Option<Element>,
    #[props(default)] facts: Vec<Fact>,
) -> Element {
    let device = use_device();
    let mut head = use_signal(|| None::<Rc<MountedData>>);
    let address = router().full_route_string();
    // Drawn again with other words, or for another address, it is something else that is open, and starts at its top.
    let shown = (title.clone(), company.clone(), path(&address).to_owned());
    let mut was = use_signal(|| shown.clone());
    use_effect(use_reactive!(|shown| {
        if was.replace(shown.clone()) != shown {
            bring(head.peek().clone(), ScrollLogicalPosition::Start);
        }
    }));
    use_effect(use_reactive!(|address| {
        if OPENED().is_some_and(|opened| opened.is_new && opened.at == address) {
            device.focus(&format!("#{id}"));
            if let Some(opened) = OPENED.write().as_mut() {
                opened.is_new = false;
            }
        }
    }));
    rsx! {
        header { class: "pane-head", onmounted: move |at| head.set(Some(at.data())),
            CompanyLogo { name: "{company}", logo, size: Square::Big }
            div {
                p { class: "pane-over",
                    span { "{company}" }
                    {go}
                }
                h2 { id, tabindex: "-1", "{title}" }
            }
            if !facts.is_empty() {
                ul { class: "meta",
                    for (sign , words) in facts {
                        li { key: "{words}",
                            Icon { sign }
                            "{words}"
                        }
                    }
                }
            }
        }
    }
}

/// A soft link beside the company: "Company's page", which leads out of here, or "Read the job".
#[component]
pub fn Go(#[props(into)] to: NavigationTarget, #[props(default)] out: bool, children: Element) -> Element {
    rsx! {
        Link { class: "go", to, new_tab: out,
            {children}
            Icon { sign: if out { Sign::Out } else { Sign::Next } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Back;
    use crate::testing::Page;
    use dioxus::history::{History, MemoryHistory};

    #[derive(Routable, Clone, PartialEq)]
    enum Route {
        #[route("/jobs?:seen")]
        Jobs { seen: String },
        #[route("/jobs/:id")]
        Job { id: u8 },
        #[route("/mail?:open")]
        Mail { open: String },
    }

    /// What is open stands in the query, beside the list.
    #[component]
    fn Mail(open: String) -> Element {
        rsx! {
            for id in 1..4 {
                Row { key: "{id}", to: Route::Mail { open: id.to_string() }, title: "Mail {id}", company: "Northwind" }
            }
            if !open.is_empty() {
                Back { to: "/mail", "Inbox" }
                PaneHead { id: "title", title: "Mail {open}", company: "Northwind" }
            }
        }
    }

    #[component]
    fn Jobs(seen: String) -> Element {
        rsx! {
            for id in 1..4 {
                Row { key: "{id}", to: Route::Job { id }, title: "Job {id}", company: "Northwind" }
            }
        }
    }

    #[component]
    fn Job(id: u8) -> Element {
        rsx! {
            Back { to: "/jobs", "Jobs" }
            Link { to: Route::Job { id: id + 1 }, "One like it" }
            PaneHead { id: "title", title: "Job {id}", company: "Northwind" }
        }
    }

    async fn open(at: &str) -> (Page, Rc<MemoryHistory>) {
        fn app() -> Element {
            use_hook(|| dioxus::history::provide_history_context(consume_context::<Rc<MemoryHistory>>()));
            rsx! { Router::<Route> {} }
        }
        let history = Rc::new(MemoryHistory::with_initial_path(at));
        (Page::open_with(app, history.clone()).await, history)
    }

    #[tokio::test(start_paused = true)]
    async fn after_a_press_in_the_list_its_title_has_the_focus_and_the_way_back_is_a_step_back() {
        let (mut page, history) = open("/jobs?seen=2").await;
        page.press("NJob 2Northwind").await;
        assert_eq!(history.current_route(), "/jobs/2");
        assert_eq!(*page.hands.focused.borrow(), "#title");
        page.press("Jobs").await;
        assert_eq!(history.current_route(), "/jobs?seen=2", "the list as it was");
        assert!(history.can_go_forward());
    }

    #[tokio::test(start_paused = true)]
    async fn from_a_page_further_on_the_way_back_is_the_list_and_not_one_step() {
        let (mut page, history) = open("/jobs").await;
        page.press("NJob 1Northwind").await;
        page.press("One like it").await;
        page.press("Jobs").await;
        assert_eq!(path(&history.current_route()), "/jobs");
    }

    #[tokio::test(start_paused = true)]
    async fn beside_the_list_it_stays_one_step_back_however_many_were_opened() {
        let (mut page, history) = open("/mail?open=").await;
        for id in 1..4 {
            page.press(&format!("NMail {id}Northwind")).await;
            assert_eq!(history.current_route(), format!("/mail?open={id}"));
        }
        page.press("Inbox").await;
        assert_eq!(history.current_route(), "/mail?open=");
        assert!(!history.can_go_back());
    }

    #[tokio::test(start_paused = true)]
    async fn what_was_opened_by_its_address_takes_no_focus_and_goes_back_to_the_list() {
        let (mut page, history) = open("/jobs/2").await;
        assert_eq!(*page.hands.focused.borrow(), "");
        page.press("Jobs").await;
        assert_eq!(path(&history.current_route()), "/jobs");
        assert!(history.can_go_back(), "it is a page after it, not before");
    }
}
