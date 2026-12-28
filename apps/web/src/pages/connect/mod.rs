//! AIHawk from the app they have open already: how to connect each, and the two doors where a computer or an app asks to
//! be let in.
mod consent;
pub mod link;

pub use consent::Consent;
pub use link::LinkComputer;

use crate::answer::sign_in_here;
use crate::data::connect::devices;
use crate::frame::Person;
use crate::when::use_now;
use contract::{DeviceKey, Time};
use dioxus::prelude::*;
use rules::links::{CLAUDE_CODE, CLAUDE_URL, CODEX, CURSOR_URL, FIRST_WORDS, MCP_URL, POWERSHELL, SITE_URL, TERMINAL};
use ui::{Back, Brand, CopyButton, Hawk, Icon, Logo, Look, Sign, Size, Tick, WordsStyle};

/// What something may do, and what stays with the person.
#[component]
pub fn Rules(can: &'static str, may: &'static [&'static str], never: &'static [&'static str]) -> Element {
    rsx! {
        section { class: "why", "aria-label": can,
            h3 { {can} }
            ul {
                for one in may {
                    li { key: "{one}", Tick {} {*one} }
                }
            }
        }
        section { class: "why", "aria-label": "It can never",
            h3 { "It can never" }
            ul {
                for one in never {
                    li { key: "{one}", Tick { lacks: true } {*one} }
                }
            }
        }
    }
}

/// The apps, by the id each has in the address of this page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum App {
    Claude,
    ChatGpt,
    Cursor,
    Codex,
    ClaudeCode,
    Terminal,
    Other,
}

impl App {
    const ALL: [App; 7] = [
        App::Claude,
        App::ChatGpt,
        App::Cursor,
        App::Codex,
        App::ClaudeCode,
        App::Terminal,
        App::Other,
    ];

    fn id(self) -> &'static str {
        match self {
            App::Claude => "claude",
            App::ChatGpt => "chatgpt",
            App::Cursor => "cursor",
            App::Codex => "codex",
            App::ClaudeCode => "claude-code",
            App::Terminal => "terminal",
            App::Other => "other",
        }
    }

    /// Its name, and where it runs.
    fn says(self) -> (&'static str, &'static str) {
        match self {
            App::Claude => ("Claude", "On the web, the desktop and the phone"),
            App::ChatGpt => ("ChatGPT", "On the web, with a paid plan"),
            App::Cursor => ("Cursor", "One press"),
            App::Codex => ("Codex", "One line in the terminal"),
            App::ClaudeCode => ("Claude Code", "Two lines in the terminal"),
            App::Terminal => ("The terminal", "AIHawk by itself, without an AI"),
            App::Other => ("Something else", "Any app that speaks MCP"),
        }
    }

    /// Which app a device is, by what it called itself when it was let in or signed in.
    fn of(device: &str) -> Option<Self> {
        if device.starts_with("AIHawk terminal") {
            return Some(App::Terminal);
        }
        let name = device.strip_suffix(" (MCP)")?.to_lowercase();
        let is = |app: &str| {
            let rest = name.strip_prefix(app);
            rest.is_some_and(|rest| !rest.starts_with(|next: char| next.is_alphanumeric()))
        };
        Some(match () {
            () if is("claude code") => App::ClaudeCode,
            () if is("claude") => App::Claude,
            () if is("chatgpt") || is("openai") => App::ChatGpt,
            () if is("codex") => App::Codex,
            () if is("cursor") => App::Cursor,
            () => return None,
        })
    }
}

/// Whether an app is in, and when it was last used, if ever. Of several devices, the last one.
fn used(keys: &[DeviceKey], app: App) -> Option<Option<Time>> {
    let of_app = keys.iter().filter(|key| App::of(&key.device) == Some(app));
    let used = of_app.map(|key| key.last_used_at.clone());
    // Times are written so that their order as text is their order.
    used.max_by(|one, other| one.as_ref().map(Time::as_str).cmp(&other.as_ref().map(Time::as_str)))
}

const TITLE: &str = "Connect Claude, ChatGPT, Codex, Cursor or the terminal · AIHawk";
const ABOUT: &str = "Use AIHawk from the app you have open already. Exact commands and links to connect it.";

/// Anyone can read it, and find it. Someone who is signed in sees what is connected.
#[component]
pub fn Connect() -> Element {
    let keys = use_loader(devices)?;
    let is_inside = try_consume_context::<Person>().is_some();
    let mut open = use_signal(|| used(&keys.read(), App::Claude).is_none().then_some(App::Claude));
    use_effect(move || {
        let address = history().current_route();
        let asked = address.split_once('#').map(|(_, id)| id);
        if let Some(app) = App::ALL.into_iter().find(|app| Some(app.id()) == asked) {
            open.set(Some(app));
        }
    });
    let page = rsx! {
        h1 { "Connect the app you have open" }
        p { class: "lead",
            "Say there what you are looking for. It finds, compares and prepares. Sending stays with you, on the form. The \
             first time, it opens this site and asks you to sign in with your email."
        }
        ul { class: "apps",
            for app in App::ALL {
                Way { key: "{app.id()}", app, used: used(&keys.read(), app), open: open() == Some(app) }
            }
        }
        section {
            h2 { "Then say" }
            p { class: "lead", "{FIRST_WORDS}" }
            div { class: "btns", CopyButton { words: FIRST_WORDS, name: "Copy the words" } }
        }
        p { class: "aside",
            "For an AI that works on the pages here, go to "
            Link { class: "link", to: "/ai", "Your AI" }
            "."
        }
    };
    rsx! {
        document::Title { {TITLE} }
        document::Link { rel: "canonical", href: "{SITE_URL}/connect" }
        document::Meta { name: "description", content: ABOUT }
        if is_inside {
            main { class: "one", id: "page",
                div { class: "one-in",
                    Back { to: "/you", "You" }
                    {page}
                }
            }
        } else {
            a { class: "skip", href: "#page", "Skip to the page" }
            // As the pages of words have it. The way to one of them is an ordinary link, because it comes without the program.
            WordsStyle {}
            header { class: "top wrap",
                a { class: "brand", href: "/",
                    Hawk { size: 32 }
                    span { "AIHawk" }
                }
                nav { "aria-label": "This site",
                    a { class: "btn btn-bare", href: "/about", "How it works" }
                    a { class: "btn btn-bare sign", href: sign_in_here(), "Sign in" }
                }
            }
            main { class: "one-in", id: "page", {page} }
        }
    }
}

#[component]
fn Way(app: App, used: Option<Option<Time>>, open: bool) -> Element {
    let now = use_now();
    let (name, says) = app.says();
    let says = match &used {
        None => says.to_owned(),
        Some(None) => "Connected, not used yet".to_owned(),
        Some(Some(at)) => format!("Connected, used {}", now.ago(at)),
    };
    let look = if used.is_none() { Look::Main } else { Look::Plain };
    let mark = match app {
        App::Claude | App::ClaudeCode => rsx! { Logo { brand: Brand::Claude } },
        App::ChatGpt => rsx! { Logo { brand: Brand::ChatGpt } },
        App::Cursor => rsx! { Logo { brand: Brand::Cursor } },
        App::Codex => rsx! { Logo { brand: Brand::Codex } },
        App::Terminal => rsx! { Icon { sign: Sign::Terminal } },
        App::Other => rsx! { Icon { sign: Sign::App } },
    };
    let how = match app {
        App::Claude => rsx! {
            Numbered { steps: vec![
                rsx! { "Press the button. Claude opens, with AIHawk filled in." },
                rsx! { "Press Add, and sign in with your email." },
            ] }
            div { class: "btns",
                Away { to: CLAUDE_URL, look, "Open Claude" }
            }
            p { class: "soft",
                "Claude’s free plan takes one connector of this kind. On a Team or Enterprise plan, an owner adds it for \
                 everyone."
            }
        },
        App::ChatGpt => rsx! {
            Numbered { steps: vec![
                rsx! {
                    "Open "
                    a { class: "link", href: "https://chatgpt.com/plugins", target: "_blank", rel: "noopener noreferrer", "chatgpt.com/plugins" }
                    ", press the plus and choose Add custom MCP server."
                },
                rsx! {
                    "Name it AIHawk, choose OAuth, and paste this address."
                    Line { id: "chatgpt-address", name: "The address", text: MCP_URL }
                },
                rsx! { "Confirm, create it as a plugin and install it." },
                rsx! { "In a chat, type @AIHawk and what you are looking for." },
            ] }
            p { class: "soft",
                "OpenAI lists this for ChatGPT Business, Enterprise and Edu. If your plan does not show it, Codex works with \
                 your ChatGPT sign-in."
            }
        },
        App::Cursor => rsx! {
            Numbered { steps: vec![
                rsx! { "Press the button. Cursor opens and asks whether to install it." },
                rsx! { "Say yes, then press Login beside AIHawk." },
            ] }
            div { class: "btns",
                a { class: "btn btn-big", href: CURSOR_URL, "Add to Cursor" }
            }
        },
        App::Codex => rsx! {
            Numbered { steps: vec![rsx! {
                "Copy the line and paste it in a terminal."
                Line { id: "codex-line", name: "The line for Codex", text: CODEX }
            }] }
            p { class: "soft", "The command line, the desktop app and the editor extension share it." }
        },
        App::ClaudeCode => rsx! {
            Numbered { steps: vec![
                rsx! {
                    "Copy both lines and paste them in a terminal."
                    Line { id: "claude-code-lines", name: "The lines for Claude Code", text: CLAUDE_CODE }
                },
                rsx! { "Ask for jobs in any folder." },
            ] }
            p { class: "soft", "Over SSH, add --no-browser to the second line." }
        },
        App::Terminal => rsx! {
            Numbered { steps: vec![
                rsx! {
                    "On macOS and Linux, copy the line and paste it in a terminal."
                    Line { id: "unix-line", name: "The line for macOS and Linux", text: TERMINAL }
                },
                rsx! {
                    "On Windows, paste this one in PowerShell."
                    Line { id: "windows-line", name: "The line for Windows", text: POWERSHELL }
                },
            ] }
            p { class: "soft", "The same line opens it again. What you start there shows up here." }
        },
        App::Other => rsx! {
            Numbered { steps: vec![rsx! {
                "Give it this address."
                Line { id: "other-address", name: "The address for any app", text: MCP_URL }
            }] }
            p { class: "soft", "Streamable HTTP, with OAuth. The app registers itself and sends you here to sign in." }
        },
    };
    rsx! {
        li {
            details { open,
                summary {
                    {mark}
                    span {
                        b { {name} }
                        span { class: "soft", "{says}" }
                    }
                    Icon { sign: Sign::Down }
                }
                // Here and not around it: a browser opens what holds the place that an address names.
                div { class: "next", id: app.id(), {how} }
            }
        }
    }
}

/// Steps with their numbers, under what they belong to.
#[component]
pub fn Numbered(steps: Vec<Element>) -> Element {
    rsx! {
        ol {
            for (at , step) in steps.into_iter().enumerate() {
                li { key: "{at}",
                    span { "{at + 1}" }
                    div { {step} }
                }
            }
        }
    }
}

/// Something to copy as it is, and to read before.
#[component]
pub fn Line(id: &'static str, name: &'static str, text: String) -> Element {
    rsx! {
        div { class: "code-row",
            if text.contains('\n') {
                textarea { class: "field", id, "aria-label": name, readonly: true, rows: "2", spellcheck: "false", "{text}" }
            } else {
                input { class: "field", id, "aria-label": name, readonly: true, spellcheck: "false", value: "{text}" }
            }
            CopyButton { words: text, size: Size::Big }
        }
    }
}

/// A button that opens another site beside this one.
#[component]
fn Away(to: &'static str, look: Look, children: Element) -> Element {
    rsx! {
        a {
            class: if look == Look::Main { "btn btn-big btn-main" } else { "btn btn-big" },
            href: to,
            target: "_blank",
            rel: "noopener noreferrer",
            {children}
            Icon { sign: Sign::Out, small: true }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_the_app_it_said_it_was() {
        for (device, app) in [
            ("Claude (MCP)", Some(App::Claude)),
            ("Claude Desktop (MCP)", Some(App::Claude)),
            ("Claude Code (aihawk) (MCP)", Some(App::ClaudeCode)),
            ("ChatGPT (MCP)", Some(App::ChatGpt)),
            ("OpenAI (MCP)", Some(App::ChatGpt)),
            ("codex (MCP)", Some(App::Codex)),
            ("Cursor (MCP)", Some(App::Cursor)),
            ("AIHawk terminal on laptop", Some(App::Terminal)),
            ("Claudette (MCP)", None),
            ("Not Claude (MCP)", None),
            ("Claude", None),
            ("AIHawk website", None),
        ] {
            assert_eq!(App::of(device), app, "{device}");
        }
    }

    #[test]
    fn of_several_devices_the_one_used_last_counts() {
        let key = |device: &str, used: Option<&str>| DeviceKey {
            key_id: device.into(),
            device: device.into(),
            created_at: Time::new(""),
            last_used_at: used.map(Time::new),
            current: false,
        };
        let keys = [
            key("Claude (MCP)", None),
            key("Claude (MCP)", Some("2026-12-24T09:30:00.000Z")),
            key("Claude (MCP)", Some("2026-12-20T09:30:00.000Z")),
            key("Cursor (MCP)", None),
        ];
        assert_eq!(
            used(&keys, App::Claude),
            Some(Some(Time::new("2026-12-24T09:30:00.000Z")))
        );
        assert_eq!(used(&keys, App::Cursor), Some(None));
        assert_eq!(used(&keys, App::Codex), None);
    }
}
