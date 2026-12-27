//! Linking a computer: the person types the code that its terminal shows, sees which computer asks, and says yes. This is
//! the page the terminal opens. The parts of it stand on the page of their AI too.
use super::Rules;
use crate::address::Query;
use crate::answer::{GoOn, Head, sign_in_here};
use crate::data::connect::{AsksToLink, Door, LinkDoor, find_computer, link_computer, link_door};
use crate::pages::NotFound;
use contract::ApiError;
use dioxus::prelude::*;
use rules::words::plural;
use ui::{Alone, Button, ButtonLink, Does, Look, Size, Trouble, use_act, use_device};

/// What the address brings is not read: whoever sends a link could otherwise say something in our name.
#[component]
pub fn LinkComputer(query: Query) -> Element {
    _ = query;
    let door = match use_loader(link_door)?() {
        Door::Here(door) => door,
        Door::SignedOut => return rsx! { GoOn { to: sign_in_here() } },
        Door::Nowhere => return rsx! { NotFound { path: Vec::new() } },
    };
    rsx! {
        Head { title: "Link a computer" }
        Steps { door }
    }
}

#[derive(Clone, PartialEq)]
enum Step {
    /// With what was wrong about the last code.
    Code(Option<String>),
    Yes(AsksToLink),
    Linked,
}

#[component]
fn Steps(door: LinkDoor) -> Element {
    let mut step = use_signal(|| Step::Code(None));
    let LinkDoor { email, plans } = door;
    match step() {
        Step::Code(wrong) => rsx! {
            Alone { does: Does::LookDown,
                h1 { "Link your computer" }
                p { class: "lead", id: HOW,
                    "Your terminal shows a code. Type it here, and your {plans} plan can work for you on that computer."
                }
                CodeForm { alone: true, described: HOW, go: "Go on", wrong, onfound: move |asked| step.set(Step::Yes(asked)) }
                p { class: "fine",
                    "No code yet? Start on "
                    Link { class: "link", to: "/ai", "Your AI" }
                    "."
                }
            }
        },
        Step::Yes(asked) => rsx! {
            Alone {
                h1 { id: ASKS, "Link this computer?" }
                Yes { asked, email, plans, ondone: move |next| step.set(next) }
            }
        },
        Step::Linked => rsx! {
            Alone { does: Does::Hop,
                h1 { id: DONE, "Your computer is linked" }
                Linked { plans }
            }
        },
    }
}

const HOW: &str = "how";
const ASKS: &str = "asks";
const DONE: &str = "done";

/// Puts the keyboard, and who listens, at the title of what has just come.
fn use_start_at(id: &'static str) {
    let device = use_device();
    use_effect(move || device.focus(&format!("#{id}")));
}

#[component]
fn Yes(asked: AsksToLink, email: String, plans: String, ondone: EventHandler<Step>) -> Element {
    use_start_at(ASKS);
    let act = use_act();
    let mut trouble = use_signal(|| None::<String>);
    let code = asked.code.clone();
    let link = move |_| {
        let code = code.clone();
        async move {
            if act.is_busy() {
                return;
            }
            trouble.set(None);
            let answer = act.run(async { link_computer(code).await.map_err(ApiError::from) });
            match answer.await {
                Ok(()) => ondone.call(Step::Linked),
                Err(refusal) if refusal.code == "code_expired" => ondone.call(Step::Code(Some(refusal.message))),
                // Nobody knows yet, or it did not work now. The same yes can be said again.
                Err(refusal) => trouble.set(Some(refusal.message)),
            }
        }
    };
    rsx! {
        AboutComputer { asked, plans }
        p { class: "fine", "You are signed in as {email}." }
        div { class: trouble.read().is_some().then_some("gap"), Trouble { words: trouble() } }
        div { class: "btns",
            Button { look: Look::Main, size: Size::Big, busy: act.is_busy().then_some("Linking it"), onclick: link, "Link this computer" }
            ButtonLink { size: Size::Big, to: "/ai", "Don’t link it" }
        }
    }
}

#[component]
fn Linked(plans: String) -> Element {
    use_start_at(DONE);
    rsx! {
        p { class: "lead", {go_back(&plans)} }
        div { class: "btns",
            ButtonLink { look: Look::Main, size: Size::Big, to: "/ai", "Go to Your AI" }
        }
    }
}

/// What happens next, once a computer is linked.
pub fn go_back(plans: &str) -> String {
    format!(
        "Go back to your terminal, which may ask you to sign in to {plans}. Leave it open while you want to use your AI here."
    )
}

/// What a yes is for. Its name comes from the computer, and is told as that.
#[component]
pub fn AboutComputer(asked: AsksToLink, plans: String) -> Element {
    let AsksToLink {
        device,
        place,
        minutes_ago,
        ..
    } = asked;
    rsx! {
        p { class: "lead",
            "It calls itself "
            b { "{device}" }
            ", and asked {asked_when(minutes_ago, place.as_deref())}."
        }
        Rules {
            can: "It gets",
            may: &[
                "your resume, your contact details and where you may work",
                "the jobs you ask it to score",
                "the open questions of a company’s form",
            ],
            never: &["send or approve an application", "read your mail", "buy anything"],
        }
        p { class: "fine",
            "Your sign-in to {plans} stays on that computer. You can forget the computer under Your AI at any time."
        }
        p { class: "fine",
            b { "Say yes only if you started this yourself a moment ago." }
            " Nobody else has a reason to send you a code."
        }
    }
}

fn asked_when(minutes: i64, place: Option<&str>) -> String {
    let when = match minutes {
        ..1 => "less than a minute ago".to_owned(),
        _ => format!("{} ago", plural(minutes, "minute")),
    };
    match place {
        Some(place) => format!("{when} from {place}"),
        None => when,
    }
}

/// The code, and which computer it is for. Nothing is linked by it.
#[component]
pub fn CodeForm(
    /// The id of what says where the code comes from.
    described: &'static str,
    go: &'static str,
    /// It is all that is on the page, and not a step among others.
    #[props(default)]
    alone: bool,
    #[props(default)] wrong: Option<String>,
    onfound: EventHandler<AsksToLink>,
) -> Element {
    let device = use_device();
    let act = use_act();
    let mut typed = use_signal(String::new);
    let mut trouble = use_signal(|| wrong);
    let page = device.clone();
    use_effect(move || page.focus("#code"));
    let look = move |event: FormEvent| {
        event.prevent_default();
        let device = device.clone();
        async move {
            if typed.peek().trim().is_empty() {
                return device.focus("#code");
            }
            if act.is_busy() {
                return;
            }
            let code = typed.peek().clone();
            match act
                .run(async { find_computer(code).await.map_err(ApiError::from) })
                .await
            {
                Ok(asked) => onfound.call(asked),
                Err(refusal) => {
                    trouble.set(Some(refusal.message));
                    device.focus("#code");
                }
            }
        }
    };
    let wrong = trouble();
    let described = if wrong.is_some() { "code-wrong" } else { described };
    let field = rsx! {
        input {
            class: "field code",
            id: "code",
            name: "code",
            value: "{typed}",
            maxlength: "12",
            placeholder: "K7M-4QXR",
            autocomplete: "off",
            autocapitalize: "characters",
            spellcheck: "false",
            "aria-invalid": wrong.is_some().then_some("true"),
            "aria-describedby": described,
            oninput: move |event| {
                typed.set(event.value());
                trouble.set(None);
            },
        }
    };
    let press = rsx! {
        Button { look: Look::Main, size: Size::Big, submit: true, busy: act.is_busy().then_some("Looking"), {go} }
    };
    let why = rsx! {
        div { role: "alert",
            if let Some(wrong) = wrong {
                p { class: "wrong", id: "code-wrong", "{wrong}" }
            }
        }
    };
    rsx! {
        form { onsubmit: look,
            label { class: if alone { "label" } else { "sr" }, r#for: "code", "Code" }
            if alone {
                {field}
                {why}
                {press}
            } else {
                div { class: "code-row",
                    {field}
                    {press}
                }
                {why}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_when_and_from_where_a_computer_asked_as_far_as_that_is_known() {
        assert_eq!(asked_when(0, None), "less than a minute ago");
        assert_eq!(asked_when(1, Some("Berlin, DE")), "1 minute ago from Berlin, DE");
        assert_eq!(asked_when(9, None), "9 minutes ago");
        // Two clocks that do not agree.
        assert_eq!(asked_when(-1, None), "less than a minute ago");
    }
}
