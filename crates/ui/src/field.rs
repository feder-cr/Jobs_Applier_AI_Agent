//! What one types in, or chooses from. Each has its name over it, always: a placeholder is an example and never the name.
use crate::device::{Hand, use_device};
use crate::signs::{Cross, Icon, Sign, Tick};
use dioxus::html::FileData;
use dioxus::prelude::*;

/// The name over a control, and under it what helps or what is wrong. Never both.
#[component]
fn Framed(
    id: String,
    label: String,
    soft: Option<&'static str>,
    hint: Option<String>,
    wrong: Option<String>,
    whole: bool,
    beside: Option<Element>,
    #[props(default)] unnamed: bool,
    children: Element,
) -> Element {
    let name = rsx! {
        label { class: if unnamed { "sr" } else { "label" }, r#for: "{id}",
            "{label}"
            if let Some(soft) = soft {
                " "
                span { class: "soft", "{soft}" }
            }
        }
    };
    rsx! {
        div { class: whole.then_some("whole"),
            if let Some(beside) = beside {
                div { class: "label-line", {name} {beside} }
            } else {
                {name}
            }
            {children}
            if let Some(wrong) = wrong {
                p { class: "wrong", id: "{id}-wrong", "{wrong}" }
            } else if let Some(hint) = hint {
                p { class: "hint", id: "{id}-hint", "{hint}" }
            }
        }
    }
}

/// What ties a control to the line under it.
fn described(id: &str, hint: &Option<String>, wrong: &Option<String>) -> Option<String> {
    match (wrong, hint) {
        (Some(_), _) => Some(format!("{id}-wrong")),
        (_, Some(_)) => Some(format!("{id}-hint")),
        _ => None,
    }
}

/// One line to type in. After a press that finds several wrong ones, the focus goes to the first: `focus("[aria-invalid]")`.
#[component]
pub fn Field(
    /// One of its own on the page.
    #[props(into)]
    id: String,
    #[props(into)] label: String,
    #[props(into)] value: String,
    oninput: EventHandler<String>,
    /// "optional", after the name.
    soft: Option<&'static str>,
    #[props(into)] hint: Option<String>,
    #[props(into)] wrong: Option<String>,
    /// As wide as the form, where it has two columns.
    #[props(default)]
    whole: bool,
    /// At the right of the name.
    beside: Option<Element>,
    #[props(default = "text")] kind: &'static str,
    #[props(extends = GlobalAttributes, extends = input)] attributes: Vec<Attribute>,
) -> Element {
    let described = described(&id, &hint, &wrong);
    rsx! {
        Framed { id: "{id}", label, soft, hint, wrong: wrong.clone(), whole, beside,
            input {
                class: "field",
                id: "{id}",
                r#type: kind,
                value: "{value}",
                "aria-invalid": wrong.map(|_| "true"),
                "aria-describedby": described,
                oninput: move |event| oninput.call(event.value()),
                ..attributes,
            }
        }
    }
}

/// Several lines. It grows with what is in it.
#[component]
pub fn TextArea(
    #[props(into)] id: String,
    #[props(into)] label: String,
    #[props(into)] value: String,
    oninput: EventHandler<String>,
    soft: Option<&'static str>,
    #[props(into)] hint: Option<String>,
    #[props(into)] wrong: Option<String>,
    #[props(default)] whole: bool,
    beside: Option<Element>,
    /// The name is only read out: what stands around it says it.
    #[props(default)]
    unnamed: bool,
    #[props(extends = GlobalAttributes, extends = textarea)] attributes: Vec<Attribute>,
) -> Element {
    let described = described(&id, &hint, &wrong);
    rsx! {
        Framed { id: "{id}", label, soft, hint, wrong: wrong.clone(), whole, beside, unnamed,
            Lines {
                id: "{id}",
                value,
                oninput,
                "aria-invalid": wrong.map(|_| "true"),
                "aria-describedby": described,
                attributes,
            }
        }
    }
}

/// The text field of several lines by itself, for where its name looks another way: a question in a form, a point of a
/// resume.
#[component]
pub fn Lines(
    #[props(into)] id: String,
    #[props(into)] value: String,
    oninput: EventHandler<String>,
    #[props(extends = GlobalAttributes, extends = textarea)] attributes: Vec<Attribute>,
) -> Element {
    // In a page from the server the text stands inside of the element: there is no attribute for it.
    let first = use_hook(|| inside(&value));
    rsx! {
        textarea {
            class: "field",
            id: "{id}",
            value: "{value}",
            oninput: move |event| oninput.call(event.value()),
            dangerous_inner_html: "{first}",
            ..attributes,
        }
    }
}

/// A text as it is written inside of a `<textarea>`, which drops one line break at the start.
fn inside(text: &str) -> String {
    // A page that is there already does not always drop it.
    if text.is_empty() {
        return String::new();
    }
    format!("\n{}", text.replace('&', "&amp;").replace('<', "&lt;"))
}

/// One out of many. `options` are what is kept and what one reads.
#[component]
pub fn Select(
    #[props(into)] id: String,
    #[props(into)] label: String,
    options: Vec<(String, String)>,
    #[props(into)] value: String,
    onchange: EventHandler<String>,
    soft: Option<&'static str>,
    #[props(into)] hint: Option<String>,
    #[props(into)] wrong: Option<String>,
    #[props(default)] whole: bool,
    /// At the right of the name.
    beside: Option<Element>,
    /// The name is only read out: what stands around it says it.
    #[props(default)]
    unnamed: bool,
    #[props(extends = GlobalAttributes, extends = select)] attributes: Vec<Attribute>,
) -> Element {
    let described = described(&id, &hint, &wrong);
    rsx! {
        Framed {
            id: "{id}",
            label,
            soft,
            hint,
            wrong: wrong.clone(),
            whole,
            beside,
            unnamed,
            select {
                class: "field",
                id: "{id}",
                "aria-invalid": wrong.map(|_| "true"),
                "aria-describedby": described,
                onchange: move |event| onchange.call(event.value()),
                ..attributes,
                for (kept , words) in options {
                    option { key: "{kept}", value: "{kept}", selected: kept == value, "{words}" }
                }
            }
        }
    }
}

fn kind(many: bool) -> &'static str {
    if many { "checkbox" } else { "radio" }
}

/// One answer out of a few, as buttons in a line: `div { class: "choices" }` holds them.
#[component]
pub fn Choice(
    name: String,
    value: String,
    checked: bool,
    /// Several can be chosen.
    #[props(default)]
    many: bool,
    onchange: EventHandler<bool>,
    children: Element,
) -> Element {
    rsx! {
        label { class: "choice",
            input { r#type: kind(many), name, value, checked, onchange: move |event| onchange.call(event.checked()) }
            Tick {}
            {children}
        }
    }
}

/// A box to tick, or a dot out of several, with its words. The whole line can be pressed. `div { class: "opts" }` holds
/// those of a menu.
#[component]
pub fn Opt(
    #[props(default)] name: String,
    #[props(default)] value: String,
    checked: bool,
    #[props(default = true)] many: bool,
    onchange: EventHandler<bool>,
    children: Element,
) -> Element {
    rsx! {
        label { class: "opt",
            input {
                class: "box",
                r#type: kind(many),
                name,
                value,
                checked,
                onchange: move |event| onchange.call(event.checked()),
            }
            span { {children} }
        }
    }
}

/// On or off, for what works at once.
#[component]
pub fn Switch(
    id: String,
    checked: bool,
    onchange: EventHandler<bool>,
    /// What it means, under it.
    says: Option<String>,
    children: Element,
) -> Element {
    let described = says.as_ref().map(|_| format!("{id}-says"));
    rsx! {
        div {
            label { class: "line-switch",
                span { {children} }
                input {
                    class: "switch",
                    id: "{id}",
                    r#type: "checkbox",
                    role: "switch",
                    checked,
                    "aria-describedby": described,
                    onchange: move |event| onchange.call(event.checked()),
                }
            }
            if let Some(says) = says {
                p { class: "soft", id: "{id}-says", "{says}" }
            }
        }
    }
}

/// The single ones in what was typed or pasted. A comma ends one, but where it belongs to it, as in "Austin, TX".
fn separate(text: &str, comma_ends: bool, longest: usize) -> Vec<String> {
    let ends = if comma_ends { [',', '\n'] } else { [';', '\n'] };
    let cut = |one: &str| one.trim().chars().take(longest).collect::<String>().trim().to_owned();
    text.split(ends)
        .map(cut)
        .filter(|one| one.chars().nth(1).is_some())
        .collect()
}

/// Several words in one field, each with its own way out. Enter or a comma keeps one, Backspace in the empty field takes
/// the last one out.
#[component]
pub fn Tags(
    label: &'static str,
    /// "Add a place"
    add: &'static str,
    words: Vec<String>,
    onchange: EventHandler<Vec<String>>,
    sign: Option<Sign>,
    /// A comma is part of what is typed: places and companies. Then a semicolon ends one.
    #[props(default)]
    comma_belongs: bool,
    #[props(default = 20)] most: usize,
    #[props(default = 120)] longest: usize,
) -> Element {
    let device = use_device();
    let mut typed = use_signal(String::new);
    let mut field = use_signal(|| None::<std::rc::Rc<MountedData>>);
    let words = use_memo(use_reactive!(|words| words));
    // It takes the text and not a view of the field, which nobody may still read while it is emptied.
    let keep = move |text: String| {
        typed.set(String::new());
        let mut all = words.peek().clone();
        for one in separate(&text, !comma_belongs, longest) {
            if all.len() < most && !all.iter().any(|had| had.to_lowercase() == one.to_lowercase()) {
                all.push(one);
            }
        }
        if all != *words.peek() {
            onchange.call(all);
        }
    };
    let take_out = move |at: usize| {
        let mut all = words.peek().clone();
        all.remove(at);
        onchange.call(all);
        // Its button goes with it. A finger is spared the keyboard of the phone.
        if device.hand() == Hand::Keys
            && let Some(field) = field.peek().clone()
        {
            spawn(async move { _ = field.set_focus(true).await });
        }
    };
    let is_full = words.read().len() >= most;
    rsx! {
        div {
            class: "tags",
            // A press beside the text is a press on the text.
            onclick: move |_| async move {
                if let Some(field) = field.peek().clone() {
                    _ = field.set_focus(true).await;
                }
            },
            if let Some(sign) = sign {
                Icon { sign }
            }
            if !words.read().is_empty() {
                ul { class: "tag-list", "aria-label": label,
                    for (at , word) in words.read().iter().enumerate() {
                        li { key: "{word}", class: "tag",
                            span { "{word}" }
                            button {
                                class: "x",
                                r#type: "button",
                                "aria-label": "Take out {word}",
                                onclick: {
                                    let take_out = take_out.clone();
                                    move |event: MouseEvent| {
                                        event.stop_propagation();
                                        take_out(at);
                                    }
                                },
                                Cross {}
                            }
                        }
                    }
                }
            }
            input {
                r#type: "text",
                "aria-label": add,
                placeholder: if !is_full { add },
                disabled: is_full,
                enterkeyhint: "done",
                value: "{typed}",
                onmounted: move |at| field.set(Some(at.data())),
                oninput: {
                    let mut keep = keep;
                    move |event| {
                        let text = event.value();
                        if text.contains(if comma_belongs { ';' } else { ',' }) { keep(text) } else { typed.set(text) }
                    }
                },
                onpaste: {
                    let mut keep = keep;
                    move |event| {
                        // A field of one line would run pasted lines together.
                        let pasted = event.data_transfer().get_as_text().unwrap_or_default();
                        if pasted.trim().contains('\n') {
                            event.prevent_default();
                            keep(format!("{typed}{pasted}"));
                        }
                    }
                },
                onkeydown: {
                    let mut keep = keep;
                    move |event| match event.key() {
                        Key::Named(NamedKey::Enter) if !event.is_composing() && !typed.peek().trim().is_empty() => {
                            event.prevent_default();
                            keep(typed.take());
                        }
                        Key::Named(NamedKey::Backspace) if typed.peek().is_empty() && !words.peek().is_empty() => {
                            let mut all = words.peek().clone();
                            all.pop();
                            onchange.call(all);
                        }
                        _ => {}
                    }
                },
                onblur: {
                    let mut keep = keep;
                    move |_| keep(typed.take())
                },
            }
        }
    }
}

/// Where a file is dropped, or chosen with a press. What is too large is known by [`FileData::size`] before it is read.
#[component]
pub fn Drop(
    /// "Your resume, as a PDF"
    name: &'static str,
    /// As in `<input accept>`.
    kinds: &'static str,
    onfile: EventHandler<FileData>,
    /// What stands in it: words, and a `span` that looks like a button.
    children: Element,
) -> Element {
    let mut turn = use_signal(|| 0);
    rsx! {
        label { class: "drop",
            // A new one each time, or the same file could not be chosen twice.
            for _ in [()] {
                input {
                    key: "{turn}",
                    r#type: "file",
                    accept: kinds,
                    "aria-label": name,
                    onchange: move |event| {
                        if let Some(file) = event.files().into_iter().next() {
                            turn += 1;
                            onfile.call(file);
                        }
                    },
                }
            }
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;

    #[test]
    fn a_place_keeps_its_comma_and_a_title_ends_at_one() {
        assert_eq!(separate("Austin, TX", false, 120), ["Austin, TX"]);
        assert_eq!(
            separate("Austin, TX; Berlin, Germany;", false, 120),
            ["Austin, TX", "Berlin, Germany"]
        );
        assert_eq!(
            separate("Backend Engineer, Data Analyst,", true, 120),
            ["Backend Engineer", "Data Analyst"]
        );
    }

    #[test]
    fn several_lines_are_several_of_them() {
        assert_eq!(
            separate("Austin, TX\r\nParis, Texas\n\n", false, 120),
            ["Austin, TX", "Paris, Texas"]
        );
        assert_eq!(separate("Baker\nCook, Waiter", true, 120), ["Baker", "Cook", "Waiter"]);
    }

    #[test]
    fn a_text_cannot_leave_its_field() {
        fn page() -> Element {
            rsx! {
                Lines { id: "it", value: "\n</textarea><script>&lt;", oninput: |_| {} }
            }
        }
        let mut dom = VirtualDom::new(page);
        dom.rebuild_in_place();
        let page = dioxus::ssr::render(&dom);
        assert!(
            page.contains(">\n\n&lt;/textarea>&lt;script>&amp;lt;</textarea>"),
            "{page}"
        );
    }

    #[test]
    fn what_is_too_long_is_cut() {
        assert_eq!(separate("Northwind Traders", false, 9), ["Northwind"]);
        assert_eq!(separate("a, b, Go", true, 120), ["Go"], "a single letter is no word");
    }

    fn tags() -> Element {
        let mut words = use_signal(|| vec!["Berlin".to_owned()]);
        rsx! {
            Tags { label: "Places", add: "Add a place", most: 3, words: words(), onchange: move |all| words.set(all) }
            p { class: "all", {words.read().join("|")} }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn enter_a_comma_and_leaving_each_keep_a_word() {
        let mut page = Page::open(tags).await;
        page.write("Add a place", "Rome").await;
        assert_eq!(page.says_at(".all"), "Berlin", "it is still written");
        page.key_at("Add a place", NamedKey::Enter).await;
        assert_eq!(page.says_at(".all"), "Berlin|Rome");
        assert_eq!(page.attribute("Add a place", "value"), Some(""));
        page.write("Add a place", "rome,").await;
        assert_eq!(page.says_at(".all"), "Berlin|Rome", "it is there already");
        assert_eq!(page.attribute("Add a place", "value"), Some(""));
        page.write("Add a place", "Oslo").await;
        page.leave("Add a place").await;
        assert_eq!(page.says_at(".all"), "Berlin|Rome|Oslo");
        assert_eq!(page.attribute("Add a place", "disabled"), Some("true"), "three at most");
    }

    #[tokio::test(start_paused = true)]
    async fn the_x_takes_a_word_out_and_backspace_the_last_one() {
        let mut page = Page::open(tags).await;
        page.write("Add a place", "Rome,").await;
        page.press("Take out Berlin").await;
        assert_eq!(page.says_at(".all"), "Rome");
        page.write("Add a place", "O").await;
        page.key_at("Add a place", NamedKey::Backspace).await;
        assert_eq!(page.says_at(".all"), "Rome", "it takes the letter first");
        page.write("Add a place", "").await;
        page.key_at("Add a place", NamedKey::Backspace).await;
        assert_eq!(page.says_at(".all"), "");
    }

    #[tokio::test(start_paused = true)]
    async fn of_too_many_at_once_the_first_are_kept() {
        let mut page = Page::open(tags).await;
        page.write("Add a place", "Rome, Oslo, Bonn,").await;
        assert_eq!(page.says_at(".all"), "Berlin|Rome|Oslo");
    }

    #[tokio::test(start_paused = true)]
    async fn what_is_wrong_is_said_to_who_cannot_see_it() {
        fn app() -> Element {
            rsx! { Field { id: "mail", label: "Email", value: "x", hint: "Where we write.", wrong: "That is no address.", oninput: |_| {} } }
        }
        let page = Page::open(app).await;
        assert_eq!(page.attribute("Email", "aria-invalid"), Some("true"));
        assert_eq!(page.attribute("Email", "aria-describedby"), Some("mail-wrong"));
        assert_eq!(page.attribute(".wrong", "id"), Some("mail-wrong"));
        assert!(!page.has(".hint"), "one line at a time");
    }
}
