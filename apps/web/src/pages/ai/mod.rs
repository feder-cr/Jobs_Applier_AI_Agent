//! Your AI: the plan they have at ChatGPT or Claude does the thinking, on a computer of theirs. Which ones are connected,
//! one button to connect each, and what goes to it when.
mod pace;
pub mod work;

use crate::answer::Head;
use crate::data::ai::{Proposal, YourAi as Page, disconnect_app, forget_computer, your_ai};
use crate::data::connect::AsksToLink;
use crate::pages::connect::link::{AboutComputer, AskToLink, CodeForm, go_back, use_ask_to_link};
use crate::pages::connect::{Line, Numbered};
use crate::when::{Now, use_now};
use contract::{AiPlan, ApiError, Computer, ComputerId, DeviceKey, KeyId, Offered, PlanState};
use dioxus::fullstack::Loader;
use dioxus::prelude::*;
use pace::Pace;
use rules::ai_work::{apps_in, both_plans_work, is_offered, plan_name};
use rules::links::link_commands;
use std::time::Duration;
use ui::device::Moment;
use ui::{
    Back, Brand, Button, ButtonLink, Dialog, Hand, Icon, Logo, Look, Sign, Size, Thing, Trouble, say, use_act,
    use_device, use_listening,
};
use work::Stand;

const PLANS: [AiPlan; 2] = [AiPlan::Claude, AiPlan::Chatgpt];

const fn brand(plan: AiPlan) -> Brand {
    match plan {
        AiPlan::Claude => Brand::Claude,
        AiPlan::Chatgpt => Brand::ChatGpt,
    }
}

/// Where each shows what a plan used, and lets the person limit it.
const fn usage(plan: AiPlan) -> &'static str {
    match plan {
        AiPlan::Claude => "https://claude.ai/settings/usage",
        AiPlan::Chatgpt => "https://chatgpt.com/settings/usage",
    }
}

const fn does(plan: AiPlan) -> &'static str {
    match plan {
        AiPlan::Claude => "Your Claude plan does the work, in Claude Code on your computer.",
        AiPlan::Chatgpt => "Your ChatGPT plan does the work, on your computer.",
    }
}

/// How a computer stands, in the line under its name.
fn stands(computer: &Computer, offered: &Offered, now: Now) -> String {
    let plan = plan_name(computer.plan);
    if !is_offered(computer.plan, offered) {
        return format!("Gets no work: this website does not take work from a {plan} plan now.");
    }
    if !computer.online {
        let seen = computer.last_seen_at.as_ref().map(|at| now.ago(at));
        return match seen {
            Some(seen) => format!("Not connected now, last seen {seen}"),
            None => "Not connected now".into(),
        };
    }
    match computer.state {
        PlanState::Ready => format!("On, and using your {plan} plan"),
        PlanState::SignedOut => format!("On, but signed out of {plan}. Sign in there."),
        PlanState::Limit => format!("On. Your {plan} plan is at its limit for now."),
    }
}

/// What is different when something happened. When a computer was last seen changes all the time.
fn version(page: &Page) -> impl PartialEq + use<> {
    let computers = page.now.status.computers.iter();
    let computers: Vec<_> = computers
        .map(|one| (one.computer_id.clone(), one.online, one.plan, one.state))
        .collect();
    (computers, page.apps.len(), page.proposals.clone())
}

/// Asks again while something on the page can move, and when the person comes back to it.
fn use_fresh(mut page: Loader<Page>, waits: Signal<bool>) -> Callback<()> {
    let mut pace = use_signal(|| Pace::new(3.0, 1.4, 60.0));
    let look = use_callback(move |()| {
        spawn(async move {
            // One that did not arrive is no reason to take away what is there. The next one tells.
            let Ok(new) = your_ai().await else { return };
            if version(&new) != version(&page.peek()) {
                pace.write().wake();
            }
            work::know(&new.now);
            if new != *page.peek() {
                page.set(new);
            }
        });
    });
    use_future(move || async move {
        loop {
            dioxus_timers::sleep(Duration::from_secs(1)).await;
            let moves = *waits.peek() || !page.peek().now.status.computers.is_empty();
            if moves && pace.write().is_time() {
                look.call(());
            }
        }
    });
    let moment = use_callback(move |moment| {
        match moment {
            Moment::Hidden => pace.write().is_hidden = true,
            Moment::Seen | Moment::Online => {
                pace.write().is_hidden = false;
                pace.write().wake();
                look.call(());
            }
            Moment::Leaving => {}
        }
        true
    });
    use_listening(move |device| device.on_moment(moment));
    use_callback(move |()| {
        pace.write().wake();
        look.call(());
    })
}

/// What a dialog asks about.
#[derive(Clone, PartialEq)]
enum Asking {
    Forget(ComputerId, String, AiPlan),
    Disconnect(KeyId, String),
    Link(AsksToLink),
}

#[component]
pub fn YourAi() -> Element {
    let page = use_loader(your_ai)?;
    let now = use_now();
    // A computer was linked here just now, and will say hello any moment.
    let mut waits = use_signal(|| false);
    let refresh = use_fresh(page, waits);
    let mut asking = use_signal(|| None::<Asking>);
    let mut more = use_signal(|| false);

    let Page {
        now: ai,
        apps,
        proposals,
    } = page();
    let status = ai.status;
    let stand = Stand::of(&status);
    let is_linked = !status.computers.is_empty();
    let title = match stand {
        Stand::Ready(plan) => format!("Your AI is {}", plan_name(plan)),
        Stand::NoPlan | Stand::Unknown => "Bring your own AI".into(),
        _ => "Your AI waits for your computer".into(),
    };
    let lead = match stand {
        Stand::Ready(_) => {
            "It scores jobs, fits your resume to one and drafts answers when you press the button for it."
        }
        _ => {
            "It scores jobs, fits your resume to one and drafts answers, on the plan you already pay for. AIHawk takes \
             nothing for it."
        }
    };
    let plans = rsx! {
        Plans {
            offered: status.offered.clone(),
            has: status.computers.iter().map(|one| one.plan).collect::<Vec<_>>(),
            onfound: move |asked| asking.set(Some(Asking::Link(asked))),
        }
    };
    let is_ready = matches!(stand, Stand::Ready(_));
    let other = if stand == Stand::Ready(AiPlan::Claude) {
        AiPlan::Chatgpt
    } else {
        AiPlan::Claude
    };
    rsx! {
        Head { title: "Your AI" }
        main { class: "one", id: "page",
            div { class: "one-in",
                Back { to: "/you", "You" }
                h1 { "{title}" }
                p { class: "lead", {lead} }
                if is_linked || !apps.is_empty() {
                    section {
                        h2 { "Connected now" }
                        ul { class: "things",
                            for computer in status.computers.clone() {
                                Thing {
                                    key: "{computer.computer_id}",
                                    mark: rsx! { Logo { brand: brand(computer.plan) } },
                                    name: rsx! { b { "{computer.name}" } },
                                    says: stands(&computer, &status.offered, now),
                                    end: rsx! {
                                        Button {
                                            "aria-label": "Forget {computer.name}",
                                            onclick: move |_| {
                                                let Computer { computer_id, name, plan, .. } = computer.clone();
                                                asking.set(Some(Asking::Forget(computer_id, name, plan)));
                                            },
                                            "Forget"
                                        }
                                    },
                                }
                            }
                            for (key , name) in apps_in(&apps) {
                                InItsApp { key: "{key.key_id}", app: key.clone(), name: name.to_owned(), now, onforget: move |app| asking.set(Some(app)) }
                            }
                        }
                        if let Stand::Ready(plan) = stand {
                            p { class: "soft",
                                if both_plans_work(&status) {
                                    "With both plans connected, the computer you linked last does the work. "
                                }
                                "{plan_name(plan)} shows "
                                a { class: "link", href: usage(plan), target: "_blank", rel: "noopener noreferrer", "what your plan used" }
                                " and lets you limit it."
                            }
                        }
                    }
                }
                p { class: "sr", role: "status",
                    if waits() && !is_ready { "Waiting for your computer" }
                }
                if !is_ready {
                    {plans}
                    if !is_linked {
                        p { class: "soft", "It works without one too. AIHawk never sees your sign-in." }
                    }
                } else if more() {
                    {plans}
                }
                if !proposals.is_empty() {
                    section {
                        h2 { "Waits for you" }
                        ul { class: "things",
                            for proposal in proposals {
                                Made { key: "{proposal.listing_id}", proposal }
                            }
                        }
                    }
                }
                Gets {}
                if is_ready && !more() {
                    p { class: "aside",
                        "Rather use {plan_name(other)}, or another computer? "
                        button { class: "link", r#type: "button", onclick: move |_| more.set(true), "Connect another plan" }
                    }
                }
                p { class: "aside",
                    "AIHawk also works inside Claude, ChatGPT, Codex and Cursor. "
                    Link { class: "link", to: "/connect", "Connect an app" }
                }
            }
        }
        Asks {
            asking: asking(),
            plans: rules::ai_work::offered_words(&status.offered),
            onclose: move |()| asking.set(None),
            ondone: move |linked| {
                asking.set(None);
                if linked {
                    waits.set(true);
                }
                refresh.call(());
            },
        }
    }
}

/// An app that AIHawk works in.
#[component]
fn InItsApp(app: DeviceKey, name: String, now: Now, onforget: EventHandler<Asking>) -> Element {
    let is = |brand: &str| name.to_lowercase().contains(brand);
    let mark = match () {
        () if is("claude") => rsx! { Logo { brand: Brand::Claude } },
        () if is("codex") => rsx! { Logo { brand: Brand::Codex } },
        () if is("chatgpt") || is("openai") => rsx! { Logo { brand: Brand::ChatGpt } },
        () if is("cursor") => rsx! { Logo { brand: Brand::Cursor } },
        () => rsx! { Icon { sign: Sign::App } },
    };
    let used = match &app.last_used_at {
        Some(at) => format!("used {}", now.ago(at)),
        None => "not used yet".into(),
    };
    rsx! {
        Thing {
            mark,
            name: rsx! { b { "{name}, the app" } },
            says: "Works in its own app, {used}",
            end: rsx! {
                Button {
                    "aria-label": "Disconnect {name}",
                    onclick: move |_| onforget.call(Asking::Disconnect(app.key_id.clone(), name.clone())),
                    "Disconnect"
                }
            },
        }
    }
}

/// A resume that their AI made for one job.
#[component]
fn Made(proposal: Proposal) -> Element {
    let Proposal {
        listing_id,
        job_title,
        company,
    } = proposal;
    let job = [job_title, company]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" at ");
    rsx! {
        Thing {
            mark: rsx! { Icon { sign: Sign::Resume } },
            name: rsx! { b { "A resume waits for your yes" } },
            says: job,
            end: rsx! { ButtonLink { to: "/resume/for/{listing_id}", "Read it" } },
        }
    }
}

/// How far someone is with connecting a plan.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    /// The line is on the clipboard.
    Copied,
    /// It is not, or they want to see it.
    Shown,
    /// This is a phone, which has no terminal.
    Elsewhere,
}

/// Whether the terminal here is PowerShell. Asked after a press, never while drawing.
fn is_windows() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let read = |of: &_, name: &str| js_sys::Reflect::get(of, &name.into()).ok();
        let agent = read(&js_sys::global(), "navigator").and_then(|navigator| read(&navigator, "userAgent"));
        agent
            .and_then(|agent| agent.as_string())
            .is_some_and(|agent| agent.contains("Windows"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// One big button for each plan. It copies the line that gets the terminal program and links this computer, and then says
/// what is left to do. The line itself is shown only when it could not be copied, or when someone asks for it.
#[component]
fn Plans(offered: Offered, has: Vec<AiPlan>, onfound: EventHandler<AsksToLink>) -> Element {
    let device = use_device();
    let mut open = use_signal(|| None::<(AiPlan, bool, Step)>);
    let connect = use_callback(move |plan| {
        if device.hand() == Hand::Fingers {
            open.set(Some((plan, false, Step::Elsewhere)));
            return;
        }
        let windows = is_windows();
        let copied = device.copy(line(plan, windows));
        spawn(async move {
            let step = if copied.await { Step::Copied } else { Step::Shown };
            open.set(Some((plan, windows, step)));
        });
    });
    rsx! {
        ul { class: "things plans",
            for plan in PLANS {
                Thing {
                    key: "{plan_name(plan)}",
                    mark: rsx! { Logo { brand: brand(plan) } },
                    name: rsx! { h2 { {plan_name(plan)} } },
                    says: if is_offered(plan, &offered) { does(plan) } else { "It works with AIHawk in its own apps." },
                    end: if !is_offered(plan, &offered) {
                        Some(rsx! { ButtonLink { size: Size::Big, to: "/connect", "Connect an app" } })
                    } else if open().is_none_or(|(now, ..)| now != plan) {
                        Some(rsx! {
                            Button { size: Size::Big, onclick: move |_| connect.call(plan), "Connect {plan_name(plan)}" }
                        })
                    } else {
                        None
                    },
                    if let Some((_, windows, step)) = open().filter(|(now, ..)| *now == plan) {
                        Next {
                            line: line(plan, windows),
                            windows,
                            step,
                            again: has.contains(&plan),
                            onstep: move |step| open.set(Some((plan, windows, step))),
                            onfound,
                        }
                    }
                }
            }
        }
    }
}

fn line(plan: AiPlan, windows: bool) -> String {
    let lines = link_commands(plan);
    if windows { lines.windows } else { lines.unix }
}

const NEXT: &str = "next";

/// What is left to do after the press.
#[component]
fn Next(
    line: String,
    windows: bool,
    step: Step,
    /// A computer has this plan already, so its terminal may show no code.
    again: bool,
    onstep: EventHandler<Step>,
    onfound: EventHandler<AsksToLink>,
) -> Element {
    let device = use_device();
    let terminal = if windows { "PowerShell" } else { "a terminal" };
    let first = match step {
        Step::Copied => format!("The line is copied. Open {terminal} on your computer, paste it and press Enter."),
        Step::Shown => format!("Copy this line. Open {terminal} on your computer, paste it and press Enter."),
        Step::Elsewhere => "On your computer, open aihawk.app/ai and press Connect there.".into(),
    };
    let copy = {
        let line = line.clone();
        move |_| {
            let copied = device.copy(line.clone());
            async move {
                if copied.await {
                    say("Copied")
                } else {
                    onstep.call(Step::Shown)
                }
            }
        }
    };
    rsx! {
        div { class: "next",
            Numbered { steps: vec![
                rsx! {
                    span { id: NEXT, "{first}" }
                    if step == Step::Shown {
                        Line { id: "line", name: "The line", text: line }
                    }
                },
                rsx! {
                    if again { "If it shows a code, type it here." } else { "It shows a code. Type it here." }
                    CodeForm { described: NEXT, go: "Connect", onfound }
                },
            ] }
            if step == Step::Copied {
                p { class: "soft",
                    button { class: "link", r#type: "button", onclick: copy, "Copy the line again" }
                    button { class: "link", r#type: "button", onclick: move |_| onstep.call(Step::Shown), "What did I copy?" }
                }
            }
        }
    }
}

/// What it gets, and when.
const GETS: [(&str, &str, &str); 3] = [
    ("Score jobs", "Your resume, and the jobs", "How well each fits, and why"),
    (
        "Tailor resume",
        "Your resume without your name and contact, and the job",
        "A version for that job, to approve or not",
    ),
    (
        "Draft answers",
        "Your resume, your details and the open questions",
        "Answers, and where each comes from",
    ),
];

#[component]
fn Gets() -> Element {
    rsx! {
        section {
            h2 { "What it gets, and when" }
            p { class: "soft", "Nothing goes to your AI until you press the button for it." }
            table { class: "gets",
                thead {
                    tr {
                        th { scope: "col", "You press" }
                        th { scope: "col", "It reads" }
                        th { scope: "col", "You get" }
                    }
                }
                tbody {
                    for (press , reads , gives) in GETS {
                        tr { key: "{press}",
                            th { scope: "row", {press} }
                            td { "data-is": "It reads", {reads} }
                            td { "data-is": "You get", {gives} }
                        }
                    }
                }
            }
            p { "Questions about pay, your health or who you are stay with you." }
        }
    }
}

/// The question over the page, one at a time. `ondone` hears whether a computer was linked by it.
#[component]
fn Asks(asking: Option<Asking>, plans: String, onclose: EventHandler<()>, ondone: EventHandler<bool>) -> Element {
    match asking {
        Some(Asking::Link(asked)) => rsx! {
            LinkIt { asked, plans, onclose, ondone }
        },
        Some(Asking::Forget(computer, name, plan)) => rsx! {
            LetGo {
                title: "Forget {name}?",
                says: "It gets no more work from AIHawk. To use it again, press Connect {plan_name(plan)} on this page from that computer.",
                press: "Forget it",
                done: "{name} is forgotten.",
                gone: Gone::Computer(computer),
                onclose,
                ondone,
            }
        },
        Some(Asking::Disconnect(key, name)) => rsx! {
            LetGo {
                title: "Disconnect {name}?",
                says: "It can no longer use AIHawk for you. To use it again, connect it there once more.",
                press: "Disconnect it",
                done: "{name} is disconnected.",
                gone: Gone::App(key),
                onclose,
                ondone,
            }
        },
        None => rsx! {},
    }
}

/// The same yes as on the page at `/link`.
#[component]
fn LinkIt(asked: AsksToLink, plans: String, onclose: EventHandler<()>, ondone: EventHandler<bool>) -> Element {
    let after = go_back(&plans);
    let mut late = use_signal(|| None::<String>);
    let AskToLink { ask, is_busy, trouble } = use_ask_to_link(asked.code.clone(), move |answer| match answer {
        Ok(()) => {
            say(after.clone());
            ondone.call(true);
        }
        Err(over) => late.set(Some(over)),
    });
    let is_over = late.read().is_some();
    rsx! {
        Dialog {
            id: "link",
            open: true,
            title: "Link this computer?",
            onclose,
            onsubmit: move |()| if !is_over { ask.call(()) },
            foot: rsx! {
                if !is_over {
                    Button { look: Look::Main, size: Size::Big, submit: true, busy: is_busy.then_some("Linking it"), "Link this computer" }
                }
                Button { look: Look::Bare, size: Size::Big, onclick: move |_| onclose.call(()), if is_over { "Close" } else { "Don’t link it" } }
            },
            AboutComputer { asked, plans }
            Trouble { words: late().or(trouble) }
        }
    }
}

#[derive(Clone, PartialEq)]
enum Gone {
    Computer(ComputerId),
    App(KeyId),
}

#[component]
fn LetGo(
    title: String,
    says: String,
    press: &'static str,
    /// Said once it is done.
    done: String,
    gone: Gone,
    onclose: EventHandler<()>,
    ondone: EventHandler<bool>,
) -> Element {
    let act = use_act();
    let mut trouble = use_signal(|| None::<String>);
    let let_go = move |()| {
        let (gone, done) = (gone.clone(), done.clone());
        async move {
            if act.is_busy() {
                return;
            }
            let answer = act.run(async {
                match gone {
                    Gone::Computer(computer) => forget_computer(computer).await,
                    Gone::App(key) => disconnect_app(key).await,
                }
                .map_err(ApiError::from)
            });
            match answer.await {
                Ok(()) => {
                    say(done);
                    ondone.call(false);
                }
                Err(refusal) => trouble.set(Some(refusal.message)),
            }
        }
    };
    rsx! {
        Dialog {
            id: "let-go",
            open: true,
            title,
            onclose,
            onsubmit: let_go,
            foot: rsx! {
                Button { look: Look::Bad, size: Size::Big, submit: true, busy: act.is_busy().then_some("One moment"), {press} }
                Button { look: Look::Bare, size: Size::Big, onclick: move |_| onclose.call(()), "Keep it" }
            },
            p { "{says}" }
            Trouble { words: trouble() }
        }
    }
}
