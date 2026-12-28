//! The whole resume as a form: every part of it can be added, moved, changed and taken out. What a press or a key does to
//! the document is `rules::resume_form`.
use super::words::{field_name, goes_on, list_name, list_words, month_in, month_words, place_and_links, row_words};
use contract::WebProfile;
use dioxus::prelude::*;
use rules::countries::countries;
use rules::resume_form::{
    Editing, Kind, Line, List, MOST_IN_POINT, MOST_LINKS, MOST_POINTS, SECTIONS, Section, Way, link_of, pasted_at,
    skills_in,
};
use rules::words::plural_as;
use serde::Serialize;
use std::collections::HashMap;
use std::ops::Range;
use std::time::Duration;
use ui::{Button, Dot, Field, Icon, Lines, Look, Select, Sign, Size, TextArea, say, use_device};

/// "Place and links" among the parts that unfold. The lists have their own names.
const PLACE: &str = "place";
/// What stands under "The rest", in this order.
const REST: [List; 5] = [
    List::Education,
    List::Projects,
    List::Skills,
    List::Certificates,
    List::Languages,
];

const fn line(name: &'static str, label: &'static str) -> Line {
    Line {
        name,
        label,
        kind: Kind::Text,
        required: false,
        hint: None,
        max: 400,
    }
}

static YOU: [Line; 5] = [
    Line {
        required: true,
        ..line("basics.name", "Name")
    },
    line("basics.label", "What you do"),
    line("basics.email", "Email"),
    line("basics.phone", "Phone"),
    Line {
        kind: Kind::Long,
        max: 2000,
        ..line("basics.summary", "In two sentences")
    },
];
static CITY: Line = line("basics.location.city", "City");
static REGION: Line = line("basics.location.region", "State or region");
static WEBSITE: Line = line("basics.url", "Website");
const COUNTRY: &str = "basics.location.countryCode";
const LINKS: &str = "basics.profiles";

/// What finds the field of a value on the page. It has dots in it, so it is no name for a style sheet.
fn field_at(id: &str) -> String {
    format!("[id=\"{id}\"]")
}

/// The field a path leads to: a list of skills and a link are one field for several paths.
fn field_of(path: &str) -> String {
    let parts: Vec<_> = path.split('.').collect();
    let most = match parts[..] {
        ["skills", _, "keywords", ..] | ["basics", "profiles", ..] => 3,
        _ => parts.len(),
    };
    parts[..most.min(parts.len())].join(".")
}

/// Which part has to be unfolded to see a path, and which entry.
fn folds_of(path: &str) -> (Option<&'static str>, Option<String>) {
    let mut parts = path.split('.');
    let (list, at) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    if list == "basics" {
        return (matches!(at, "location" | "url" | "profiles").then_some(PLACE), None);
    }
    let Some(section) = SECTIONS.iter().find(|section| section.list.as_str() == list) else {
        return (None, None);
    };
    let part = (section.list != List::Work).then_some(section.list.as_str());
    (part, (!at.is_empty()).then(|| format!("{list}.{at}")))
}

fn section(list: List) -> &'static Section {
    let found = SECTIONS.iter().find(|section| section.list == list);
    found.expect("every list has its section")
}

/// Entries of a line or two are never folded.
const fn is_short(list: List) -> bool {
    matches!(list, List::Skills | List::Languages)
}

/// Folded ones together, and after each group the open one that follows it.
fn groups(count: usize, is_open: impl Fn(usize) -> bool) -> Vec<(Range<usize>, Option<usize>)> {
    let (mut groups, mut from) = (Vec::new(), 0);
    for at in (0..count).filter(|at| is_open(*at)) {
        groups.push((from..at, Some(at)));
        from = at + 1;
    }
    if from < count {
        groups.push((from..count, None));
    }
    groups
}

/// What was taken out, to put it back.
#[derive(Clone, PartialEq)]
struct Gone {
    words: String,
    before: Editing,
}

/// The form of one resume, and what all of its parts do to it.
#[derive(Clone, Copy, PartialEq)]
pub struct Form {
    now: ReadSignal<Editing>,
    /// Every text by its path.
    texts: Memo<HashMap<String, String>>,
    edit: Callback<Editing>,
    parts: Signal<Vec<&'static str>>,
    gone: Signal<Option<Gone>>,
    /// Who gets the focus once what a press made is there.
    next: Signal<Option<String>>,
}

pub fn use_form(now: ReadSignal<Editing>, edit: Callback<Editing>) -> Form {
    let device = use_device();
    let texts = use_memo(move || resume::texts(&now.read().document).into_iter().collect());
    let mut next = use_signal(|| None::<String>);
    use_effect(move || {
        if let Some(css) = next() {
            device.focus(&css);
            next.set(None);
        }
    });
    Form {
        now,
        texts,
        edit,
        parts: use_signal(Vec::new),
        gone: use_signal(|| None),
        next,
    }
}

impl Form {
    fn text(self, path: &str) -> String {
        self.texts.read().get(path).cloned().unwrap_or_default()
    }

    fn is_guess(self, path: &str) -> bool {
        self.now.read().unsure.iter().any(|one| one == path)
    }

    /// How many guesses are inside of a part or an entry.
    fn guesses(self, path: &str) -> usize {
        let now = self.now.read();
        let inside = now
            .unsure
            .iter()
            .filter(|one| one.strip_prefix(path).is_some_and(|rest| rest.starts_with('.')));
        inside.count()
    }

    fn change(mut self, change: impl FnOnce(&mut Editing)) {
        self.gone.set(None);
        self.fold(change);
    }

    /// The same for what is no change to the resume.
    fn fold(self, change: impl FnOnce(&mut Editing)) {
        let mut now = self.now.peek().clone();
        change(&mut now);
        self.edit.call(now);
    }

    fn write(self, path: &str, value: &impl Serialize) {
        self.change(|now| now.write(path, value));
    }

    fn focus(mut self, css: String) {
        self.next.set(Some(css));
    }

    fn unfold_part(mut self, part: &'static str) {
        if !self.parts.peek().contains(&part) {
            self.parts.write().push(part);
        }
    }

    /// Unfolds what a path is in and goes there.
    pub fn go_to(self, path: &str) {
        let (part, entry) = folds_of(path);
        if let Some(part) = part {
            self.unfold_part(part);
        }
        if let Some(entry) = entry.filter(|entry| !self.now.peek().open.contains(entry)) {
            self.fold(|now| now.open.push(entry));
        }
        self.focus(field_at(&field_of(path)));
    }

    /// The person looked at it. On to the next one, so that all of them can be checked without looking for them.
    fn is_right(self, path: &str) {
        let next = {
            let now = self.now.peek();
            let at = now.unsure.iter().position(|one| one == path);
            at.and_then(|at| now.unsure.get(at + 1).cloned())
        };
        self.change(|now| now.check(path));
        self.go_to(next.as_deref().unwrap_or(path));
    }

    /// Takes one out of a list, and offers to put it back.
    fn take_out(mut self, list: &str, at: usize, words: String) {
        let before = self.now.peek().clone();
        self.fold(|now| now.remove(list, at));
        self.gone.set(Some(Gone { words, before }));
    }
}

/// The form itself: the person, their work, and the rest.
#[component]
pub fn ResumeForm(form: Form) -> Element {
    rsx! {
        h2 { "You" }
        div { class: "form",
            for line in &YOU {
                Value { key: "{line.name}", form, path: line.name, line }
            }
        }
        PlaceAndLinks { form }
        h2 { "Work" }
        Entries { form, list: List::Work }
        h2 { "The rest" }
        Rest { form }
        PutBack { form }
    }
}

/// What was taken out last can come back.
#[component]
pub fn PutBack(form: Form) -> Element {
    let gone = form.gone.read();
    rsx! {
        div { role: "status",
            if let Some(Gone { words, before }) = &*gone {
                p { class: "toast",
                    "{words} removed."
                    button {
                        class: "link",
                        r#type: "button",
                        onclick: {
                            let before = before.clone();
                            move |_| form.change(|now| *now = before.clone())
                        },
                        "Put it back"
                    }
                }
            }
        }
    }
}

/// A part or an entry on one line. A press unfolds it.
#[component]
fn PartRow(
    id: String,
    name: String,
    more: String,
    /// How many guesses are in it.
    #[props(default)]
    guesses: usize,
    #[props(default)] open: bool,
    onpress: EventHandler<()>,
) -> Element {
    rsx! {
        button {
            class: "part-row",
            id,
            r#type: "button",
            "aria-expanded": "{open}",
            onclick: move |_| onpress.call(()),
            b { "{name}" }
            span { class: "soft", if !open { "{more}" } }
            if guesses > 0 && !open {
                Dot {}
                span { class: "sr", "{guesses} to check" }
            }
            Icon { sign: if open { Sign::Down } else { Sign::Next }, small: true }
        }
    }
}

/// The parts that take a line each until someone works on them.
#[component]
fn Rest(form: Form) -> Element {
    let mut parts = form.parts;
    let is_open = |at: usize| parts.read().contains(&REST[at].as_str());
    let press = use_callback(move |list: List| {
        let name = list.as_str();
        if parts.peek().contains(&name) {
            return parts.write().retain(|one| *one != name);
        }
        form.unfold_part(name);
        // A list of one is open with its entry.
        if list.len(&form.now.peek().document) == 1 {
            form.fold(|now| now.open.push(format!("{name}.0")));
        }
    });
    rsx! {
        for (rows , open) in groups(REST.len(), is_open) {
            div { key: "{rows.start}", class: "part-rows",
                for at in rows.start..open.map_or(rows.end, |at| at + 1) {
                    PartRow {
                        key: "{at}",
                        id: "part-{REST[at].as_str()}",
                        name: list_name(REST[at]),
                        more: list_words(REST[at], &form.now.read().document),
                        guesses: form.guesses(REST[at].as_str()),
                        open: open == Some(at),
                        onpress: move |()| press.call(REST[at]),
                    }
                }
            }
            if let Some(at) = open {
                Entries { key: "open-{at}", form, list: REST[at] }
            }
        }
    }
}

/// The entries of a list, each on its line or open.
#[component]
pub fn Entries(form: Form, list: List) -> Element {
    let section = section(list);
    let name = list.as_str();
    let now = form.now.read();
    let count = list.len(&now.document);
    let is_open = |at: usize| is_short(list) || now.open.contains(&format!("{name}.{at}"));
    rsx! {
        for (rows , open) in groups(count, is_open) {
            if !rows.is_empty() {
                div { key: "rows-{rows.start}", class: "part-rows",
                    for (at , (title , more)) in rows.map(|at| (at, row_words(list, &now.document, at))) {
                        PartRow {
                            key: "{at}",
                            id: "fold-{name}.{at}",
                            name: title,
                            more,
                            guesses: form.guesses(&format!("{name}.{at}")),
                            onpress: move |()| form.go_to(&format!("{name}.{at}.{}", section.lines[0].name)),
                        }
                    }
                }
            }
            if let Some(at) = open {
                Entry { key: "{at}", form, list, at, of: count }
            }
        }
        if count < section.max {
            Button {
                id: "add-{name}",
                onclick: move |_| {
                    form.change(|now| now.add(list));
                    form.go_to(&format!("{name}.{count}.{}", section.lines[0].name));
                },
                {section.add}
            }
        }
    }
}

/// One entry with all of its values.
#[component]
fn Entry(form: Form, list: List, at: usize, of: usize) -> Element {
    let section = section(list);
    let path = format!("{}.{at}", list.as_str());
    let (name, _) = row_words(list, &form.now.read().document, at);
    let (fold, gone) = (path.clone(), name.clone());
    rsx! {
        fieldset { class: "job-block",
            legend { class: "sr", "{name}" }
            div { class: "form",
                for line in section.lines {
                    Value { key: "{line.name}", form, path: "{path}.{line.name}", line }
                }
                if list == List::Skills {
                    Skills { form, path: "{path}.keywords" }
                }
            }
            if list == List::Work {
                Points { form, at }
            }
            div { class: "btns",
                if !is_short(list) {
                    Button {
                        look: Look::Bare,
                        size: Size::Small,
                        onclick: move |_| {
                            form.fold(|now| now.open.retain(|one| *one != fold));
                            form.focus(field_at(&format!("fold-{fold}")));
                        },
                        "Done"
                        span { class: "sr", " with {name}" }
                    }
                }
                Move { form, list: list.as_str(), at, of, name: name.clone() }
                Button {
                    look: Look::Bare,
                    size: Size::Small,
                    onclick: move |_| {
                        let list = list.as_str();
                        form.take_out(list, at, gone.clone());
                        let row = at.min(of.saturating_sub(2));
                        form.focus(format!("{}, {}", field_at(&format!("fold-{list}.{row}")), field_at(&format!("add-{list}"))));
                    },
                    "Take out"
                    span { class: "sr", " {name}" }
                }
            }
        }
    }
}

/// Up and down. The focus stays on what was moved, so that it can go further.
#[component]
fn Move(form: Form, #[props(into)] list: String, at: usize, of: usize, name: String) -> Element {
    if of < 2 {
        return rsx! {};
    }
    let ways = [
        ("up", "Move up", Way::Up, at == 0),
        ("down", "Move down", Way::Down, at + 1 == of),
    ];
    rsx! {
        for (key , words , way , is_end) in ways {
            Button {
                key: "{key}",
                id: "{key}-{list}.{at}",
                look: Look::Bare,
                size: Size::Small,
                disabled: is_end,
                onclick: {
                    let list = list.clone();
                    move |_| {
                        form.change(|now| now.shift(&list, at, way));
                        let to = if way == Way::Up { at.saturating_sub(1) } else { at + 1 };
                        // At the end of the list only the way back is left.
                        let key = if to == 0 { "down" } else if to + 1 == of { "up" } else { key };
                        form.focus(field_at(&format!("{key}-{list}.{to}")));
                    }
                },
                "{words}"
                span { class: "sr", " {name}" }
            }
        }
    }
}

/// Beside the name of a field whose value is a guess. A press says that it is right, and so does writing in the field.
fn guess(form: Form, path: &str, label: &str) -> Option<Element> {
    let own = path.to_owned();
    form.is_guess(path).then(|| {
        rsx! {
            button { class: "guess", r#type: "button", onclick: move |_| form.is_right(&own),
                Dot {}
                span { class: "sr", "{label}: " }
                "Is this right?"
            }
        }
    })
}

/// One value with its name.
#[component]
fn Value(form: Form, #[props(into)] path: String, line: &'static Line) -> Element {
    let label = field_name(line.name, line.label);
    let value = form.text(&path);
    let beside = guess(form, &path, label);
    let id = path.clone();
    let write = move |text: String| {
        if text.is_empty() && !line.required {
            form.write(&path, &None::<String>);
        } else {
            form.write(&path, &text);
        }
    };
    match line.kind {
        Kind::Month | Kind::MonthOrPresent => rsx! {
            Month { form, path: id, label, may_go_on: line.kind == Kind::MonthOrPresent }
        },
        Kind::Long => rsx! {
            TextArea { id, label, value, beside, hint: line.hint.map(String::from), whole: true, maxlength: "{line.max}", oninput: write }
        },
        Kind::Text => rsx! {
            Field {
                id,
                label,
                value,
                beside,
                hint: line.hint.map(String::from),
                maxlength: "{line.max}",
                autocomplete: "off",
                kind: match line.label {
                    "Email" => "email",
                    "Phone" => "tel",
                    _ => "text",
                },
                oninput: write,
            }
        },
    }
}

/// A month or a year, typed the way people write it.
#[component]
fn Month(form: Form, path: String, label: &'static str, may_go_on: bool) -> Element {
    let mut typed = use_signal(|| None::<String>);
    let mut is_typing = use_signal(|| false);
    let value = form.text(&path);
    let unread = form.now.read().unread_at(&path).map(str::to_owned);
    // Another entry may have moved into this place.
    use_effect(use_reactive!(|value| {
        let says = |typed: &String| month_in(typed).unwrap_or_default() == value;
        if !typed.peek().as_ref().is_some_and(says) {
            typed.set(None);
        }
    }));
    let is_empty = move |text: &str| text.trim().is_empty() || (may_go_on && goes_on(text));
    // It goes on when it has begun and there is no end.
    let begun = may_go_on && !form.text(&path.replace("endDate", "startDate")).is_empty();
    let kept = if value.is_empty() && begun {
        "Today".into()
    } else {
        month_words(&value)
    };
    let beside = guess(form, &path, label);
    let id = path.clone();
    let wrong = (unread.is_some() && !is_typing()).then(|| "Write it like Mar 2022, 03/2022 or 2022.".to_owned());
    rsx! {
        div {
            onfocusout: move |_| async move {
                typed.set(None);
                // Said once a press on the button that took the focus is over. What it says would move that button away.
                dioxus_timers::sleep(Duration::from_millis(200)).await;
                is_typing.set(false);
            },
            Field {
                id,
                label,
                value: unread.or(typed.cloned()).unwrap_or(kept),
                beside,
                wrong,
                maxlength: 40,
                autocomplete: "off",
                placeholder: if may_go_on { "Today" } else { "March 2022" },
                oninput: move |text: String| {
                    let read = month_in(&text);
                    is_typing.set(true);
                    if read.is_some() || is_empty(&text) {
                        form.write(&path, &read);
                        typed.set(Some(text));
                    } else {
                        form.change(|now| now.write_unread(&path, text));
                    }
                },
            }
        }
    }
}

/// The skills of a group, in one field.
#[component]
pub fn Skills(form: Form, #[props(into)] path: String) -> Element {
    let skills: Vec<String> = (0..)
        .map_while(|at| form.texts.read().get(&format!("{path}.{at}")).cloned())
        .collect();
    let mut typed = use_signal(|| skills.join(", "));
    // What was typed is shown while it means the same, so that a comma just written does not go away.
    let shown = if skills_in(&typed.read()) == skills {
        typed()
    } else {
        skills.join(", ")
    };
    let id = path.clone();
    let beside = (form.guesses(&path) > 0).then(|| guess_of_all(form, &path));
    rsx! {
        TextArea {
            id,
            label: "Skills",
            hint: "With commas between them, the ones that matter most first.",
            value: shown,
            whole: true,
            beside,
            rows: 2,
            oninput: move |text: String| {
                form.write(&path, &skills_in(&text));
                typed.set(text);
            },
        }
    }
}

/// The same for a field that holds several values, of which some are guesses.
fn guess_of_all(form: Form, path: &str) -> Element {
    let own = path.to_owned();
    rsx! {
        button { class: "guess", r#type: "button", onclick: move |_| form.change(|now| now.check(&own)),
            Dot {}
            "Is this right?"
        }
    }
}

/// What someone did in a job, a line each. Enter begins the next, Backspace takes an empty one away, Alt and an arrow
/// move it.
#[component]
fn Points(form: Form, at: usize) -> Element {
    let device = use_device();
    let path = use_memo(use_reactive!(|at| format!("work.{at}.highlights")));
    let points = form
        .now
        .read()
        .document
        .work
        .get(at)
        .map(|job| job.highlights.clone())
        .unwrap_or_default();
    let count = points.len();
    // The one that was written in last. It has its buttons in a line that stays where it is.
    let mut here = use_signal(|| None::<usize>);
    let set = move |points: &[String], focus: usize| {
        form.write(&path.peek(), &points);
        here.set(Some(focus));
        form.focus(field_at(&format!("{}.{focus}", path.peek())));
    };
    let take = move |points: &[String], at: usize, marked: (usize, usize), text: &str| {
        let mut set = set;
        let now = pasted_at(points, at, marked, text);
        set(&now.points, now.last);
        if now.left > 0 {
            say(format!(
                "A job takes {MOST_POINTS} points. {} of these did not fit.",
                now.left
            ));
        }
    };
    let points = use_memo(use_reactive!(|points| points));
    let caret = device.clone();
    let press = use_callback(move |(at, event): (usize, KeyboardEvent)| {
        let mut set = set;
        let mut all = points.peek().clone();
        if event.is_composing() || at >= all.len() {
            return;
        }
        match event.key() {
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown) if event.modifiers().alt() => {
                let is_up = event.key() == Key::Named(NamedKey::ArrowUp);
                form.change(|now| now.shift(&path.peek(), at, if is_up { Way::Up } else { Way::Down }));
                let to = if is_up {
                    at.saturating_sub(1)
                } else {
                    (at + 1).min(all.len() - 1)
                };
                here.set(Some(to));
                form.focus(field_at(&format!("{}.{to}", path.peek())));
            }
            Key::Named(NamedKey::Enter) => {
                if all.len() < MOST_POINTS {
                    let units: Vec<u16> = all[at].encode_utf16().collect();
                    let (from, to) = caret.marked().unwrap_or((units.len(), units.len()));
                    let part = |units: Option<&[u16]>| String::from_utf16_lossy(units.unwrap_or_default());
                    let (before, after) = (part(units.get(..from)), part(units.get(to..)));
                    all.splice(at..=at, [before.trim_end().to_owned(), after.trim_start().to_owned()]);
                    set(&all, at + 1);
                }
            }
            Key::Named(NamedKey::Backspace) if all[at].is_empty() && all.len() > 1 => {
                all.remove(at);
                set(&all, at.saturating_sub(1));
            }
            _ => return,
        }
        event.prevent_default();
    });
    let paste = use_callback(move |(at, event): (usize, ClipboardEvent)| {
        let text = event.data_transfer().get_as_text().unwrap_or_default();
        // Not left to the browser, which cuts all of it to the length of one point.
        if let (true, Some(marked)) = (text.trim().contains('\n'), device.marked()) {
            event.prevent_default();
            take(&points.peek(), at, marked, text.trim());
        }
    });
    let chosen = here().filter(|at| *at < count);
    rsx! {
        p { class: "label points-label", id: "{path}-name", "What you did" }
        ul { class: "points", "aria-labelledby": "{path}-name",
            for (at , point) in points.read().iter().enumerate() {
                li {
                    key: "{at}",
                    onfocusin: move |_| here.set(Some(at)),
                    onkeydown: move |event| press.call((at, event)),
                    onpaste: move |event| paste.call((at, event)),
                    Lines {
                        id: "{path}.{at}",
                        value: "{point}",
                        rows: 1,
                        maxlength: "{MOST_IN_POINT}",
                        "aria-label": "Point {at + 1}",
                        oninput: move |text: String| {
                            let mut all = points.peek().clone();
                            // Text put in without a paste, by a drop or by voice, may have lines too.
                            if text.contains('\n') {
                                all[at].clear();
                                take(&all, at, (0, 0), &text);
                            } else {
                                form.write(&format!("{}.{at}", path.peek()), &text);
                            }
                        },
                    }
                    if form.is_guess(&format!("{path}.{at}")) {
                        {guess(form, &format!("{path}.{at}"), "Point")}
                    }
                }
            }
        }
        div { class: "btns",
            if count < MOST_POINTS {
                Button {
                    look: Look::Bare,
                    size: Size::Small,
                    id: "add-{path}",
                    onclick: move |_| {
                        let mut set = set;
                        let mut all = points.peek().clone();
                        all.push(String::new());
                        let last = all.len() - 1;
                        set(&all, last);
                    },
                    "Add a point"
                }
            }
            if let Some(at) = chosen.filter(|_| count > 1) {
                span { class: "soft", "Point {at + 1}" }
                Move { form, list: path(), at, of: count, name: "point {at + 1}" }
                Button {
                    look: Look::Bare,
                    size: Size::Small,
                    onclick: move |_| {
                        form.take_out(&path.peek(), at, format!("Point {}", at + 1));
                        here.set(None);
                        form.focus(field_at(&format!("add-{}", path.peek())));
                    },
                    "Take out"
                    span { class: "sr", " point {at + 1}" }
                }
            }
        }
    }
}

/// Where they live, and the addresses they give.
#[component]
fn PlaceAndLinks(form: Form) -> Element {
    let mut parts = form.parts;
    let open = parts.read().contains(&PLACE);
    let now = form.now.read();
    let links = &now.document.basics.profiles;
    let guesses = ["basics.location", LINKS]
        .map(|path| form.guesses(path))
        .iter()
        .sum::<usize>()
        + usize::from(form.is_guess("basics.url"));
    let country = guess(form, COUNTRY, "Country");
    let codes = countries().map(|country| (country.code.to_owned(), country.name.to_owned()));
    let options = std::iter::once((String::new(), "Not on the resume".to_owned())).chain(codes);
    rsx! {
        div { class: "part-rows",
            PartRow {
                id: "part-place",
                name: "Place and links",
                more: place_and_links(&now.document),
                guesses,
                open,
                onpress: move |()| {
                    if open {
                        parts.write().retain(|one| *one != PLACE);
                    } else {
                        form.unfold_part(PLACE);
                    }
                },
            }
        }
        if open {
            div { class: "form",
                Value { form, path: CITY.name, line: &CITY }
                Value { form, path: REGION.name, line: &REGION }
                Select {
                    id: COUNTRY,
                    label: "Country",
                    beside: country,
                    options: options.collect::<Vec<_>>(),
                    value: form.text(COUNTRY),
                    onchange: move |code: String| form.write(COUNTRY, &(!code.is_empty()).then_some(code)),
                }
                Value { form, path: WEBSITE.name, line: &WEBSITE }
                for (at , link) in links.iter().enumerate() {
                    Link { key: "{at}", form, at, link: link.clone() }
                }
            }
            if links.len() < MOST_LINKS {
                div { class: "btns",
                    Button {
                        look: Look::Bare,
                        id: "add-link",
                        size: Size::Small,
                        onclick: move |_| {
                            let at = form.now.peek().document.basics.profiles.len();
                            form.change(Editing::add_link);
                            form.focus(field_at(&format!("{LINKS}.{at}")));
                        },
                        "Add a link"
                    }
                }
            }
        }
    }
}

#[component]
fn Link(form: Form, at: usize, link: WebProfile) -> Element {
    let path = format!("{LINKS}.{at}");
    let is_guess = form.guesses(&path) > 0;
    let own = path.clone();
    let name = if link.url.is_empty() {
        "The link".to_owned()
    } else {
        link.url.clone()
    };
    let beside = rsx! {
        span { class: "guesses",
            if is_guess {
                {guess_of_all(form, &path)}
            }
            if at > 0 {
                button {
                    class: "guess",
                    r#type: "button",
                    onclick: move |_| {
                        form.change(|now| now.shift(LINKS, at, Way::Up));
                        form.focus(field_at(&format!("{LINKS}.{}", at - 1)));
                    },
                    "Move up"
                }
            }
            button {
                class: "guess",
                r#type: "button",
                onclick: move |_| {
                    form.take_out(LINKS, at, name.clone());
                    form.focus(field_at("add-link"));
                },
                "Take out"
            }
        }
    };
    rsx! {
        Field {
            id: path,
            label: "Link {at + 1}",
            value: link.url,
            whole: true,
            beside,
            inputmode: "url",
            autocapitalize: "none",
            autocomplete: "off",
            maxlength: 400,
            placeholder: "linkedin.com/in/your-name",
            oninput: move |url: String| form.write(&own, &link_of(&url)),
        }
    }
}

/// How many guesses there are to check, for the line over the form.
pub fn guesses_words(count: usize) -> String {
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    format!("{} from your PDF to check", plural_as(count, "guess", "guesses"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_found_wherever_it_is_folded_away() {
        for (path, part, entry, field) in [
            ("basics.name", None, None, "basics.name"),
            ("basics.location.city", Some(PLACE), None, "basics.location.city"),
            ("basics.profiles.1.url", Some(PLACE), None, "basics.profiles.1"),
            ("work.2.highlights.3", None, Some("work.2"), "work.2.highlights.3"),
            (
                "skills.1.keywords.4",
                Some("skills"),
                Some("skills.1"),
                "skills.1.keywords",
            ),
            (
                "education.0.area",
                Some("education"),
                Some("education.0"),
                "education.0.area",
            ),
        ] {
            assert_eq!(folds_of(path), (part, entry.map(str::to_owned)), "{path}");
            assert_eq!(field_of(path), field, "{path}");
        }
    }

    #[test]
    fn folded_entries_stand_together_between_the_open_ones() {
        let open = |open: &'static [usize]| groups(4, move |at| open.contains(&at));
        assert_eq!(open(&[]), [(0..4, None)]);
        assert_eq!(open(&[0]), [(0..0, Some(0)), (1..4, None)]);
        assert_eq!(open(&[1, 3]), [(0..1, Some(1)), (2..3, Some(3))]);
        assert_eq!(groups(0, |_| true), []);
    }

    #[test]
    fn every_list_of_a_resume_has_its_place_in_the_form() {
        for section in &SECTIONS {
            assert_eq!(
                section.list != List::Work,
                REST.contains(&section.list),
                "{:?}",
                section.list
            );
        }
    }

    #[test]
    fn guesses_are_counted_in_words() {
        assert_eq!(guesses_words(1), "1 guess from your PDF to check");
        assert_eq!(guesses_words(2), "2 guesses from your PDF to check");
    }
}
