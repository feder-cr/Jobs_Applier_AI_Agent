//! Every part in every state it has.
use crate::desk::logo;
use contract::ApiError;
use dioxus::prelude::*;
use std::time::Duration;
use ui::*;

#[component]
fn Show(name: &'static str, children: Element) -> Element {
    rsx! {
        section {
            h2 { "{name}" }
            {children}
        }
    }
}

#[component]
pub fn Parts() -> Element {
    rsx! {
        div { class: "app", "data-side": "folded",
            div {}
            main { class: "one", id: "page",
                div { class: "one-in",
                    h1 { "The parts" }
                    p { class: "lead", "Each in every state it has. Everything here is invented." }
                    DarkSwitch { class: "part-row",
                        Icon { sign: Sign::Moon }
                        b { "Dark mode" }
                    }
                    Buttons {}
                    Signs {}
                    Squares {}
                    Fields {}
                    Choices {}
                    Words {}
                    Over {}
                    Writes {}
                    Birds {}
                    Rows {}
                    Steps {}
                    Waits {}
                }
            }
        }
    }
}

#[component]
fn Buttons() -> Element {
    let mut busy = use_signal(|| false);
    rsx! {
        Show { name: "Buttons",
            for (size , name) in [(Size::Small, "Small"), (Size::Medium, "Medium"), (Size::Big, "Big")] {
                div { key: "{name}", class: "btns gap",
                    for look in [Look::Main, Look::Plain, Look::Bare, Look::Bad] {
                        Button { look, size, "{name}" }
                        Button { look, size, disabled: true, "{name}" }
                        Button { look, size, busy: "Working", "{name} one" }
                    }
                }
            }
            div { class: "btns gap",
                Button {
                    look: Look::Main,
                    size: Size::Big,
                    busy: busy().then_some("Preparing"),
                    onclick: move |_| async move {
                        busy.set(true);
                        dioxus_timers::sleep(Duration::from_secs(2)).await;
                        busy.set(false);
                        say("Prepared");
                    },
                    "Prepare application"
                }
                ButtonLink { to: "/jobs", size: Size::Big, "A link that looks like one" }
                CopyButton { words: "Hello from the parts" }
                Button { look: Look::Bare, aria_pressed: "true", "Pressed" }
            }
        }
    }
}

#[component]
fn Signs() -> Element {
    rsx! {
        Show { name: "Icons, marks, counts",
            div { class: "btns",
                for sign in Sign::ALL {
                    Icon { sign: *sign }
                }
                for brand in Brand::ALL {
                    Logo { brand: *brand }
                }
            }
            div { class: "btns gap",
                for (mark , words) in Mark::ALL.into_iter().zip(["2 questions left", "Filling in the form", "Sent", "Confirmed", "May have arrived", "Job closed"]) {
                    State { key: "{words}", mark, "{words}" }
                }
            }
            div { class: "btns gap",
                for fit in [Fit::VeryWell, Fit::Well, Fit::InPart, Fit::Badly] {
                    span { key: "{fit.words()}", class: "state",
                        FitMark { fit }
                        {fit.words()}
                    }
                }
                Tick {}
                Tick { lacks: true }
                Dot {}
                Count { n: 1 }
                Count { n: 24 }
                Count { n: 0 }
            }
        }
    }
}

#[component]
fn Squares() -> Element {
    rsx! {
        Show { name: "The square of a company",
            for size in [Square::Small, Square::Row, Square::Big] {
                div { class: "btns gap",
                    for name in ["Northwind", "Halcyon Labs", "Vireo", "Quill and Post", "élan vital"] {
                        CompanyLogo { key: "{name}", name, logo: logo(name), size }
                    }
                    CompanyLogo { name: "Never Comes", logo: "/no-such-logo.svg", size }
                }
            }
        }
    }
}

#[component]
fn Fields() -> Element {
    let mut text = use_signal(String::new);
    let mut land = use_signal(|| "Germany".to_owned());
    let options = ["Germany", "Italy", "Portugal"].map(|land| (land.to_owned(), land.to_owned()));
    rsx! {
        Show { name: "Fields",
            div { class: "form",
                Field { id: "p-empty", label: "Empty", soft: "optional", value: text(), oninput: move |to| text.set(to), placeholder: "you@example.com" }
                Field { id: "p-hint", label: "With a hint", value: "Berlin", hint: "A city, a state or a country.", oninput: |_| {} }
                Field { id: "p-wrong", label: "Wrong", value: "not an address", wrong: "That is not an email address.", oninput: |_| {} }
                Field { id: "p-off", label: "Off", value: "Nobody can change it", disabled: true, oninput: |_| {} }
                Select { id: "p-select", label: "Country you live in", options: options.to_vec(), value: land(), onchange: move |to| land.set(to) }
                Select { id: "p-select-wrong", label: "Country", options: options.to_vec(), value: "Italy", wrong: "Choose another one.", onchange: |_| {} }
                Field {
                    id: "p-guess",
                    label: "From your PDF",
                    value: "March 2023",
                    oninput: |_| {},
                    beside: rsx! {
                        button { class: "guess", r#type: "button",
                            Dot {}
                            "Is this right?"
                        }
                    },
                }
                Drop { name: "Your resume, as a PDF", kinds: "application/pdf", onfile: |file: dioxus::html::FileData| say(file.name()),
                    b { "Drop it here" }
                    span { class: "btn", "Choose a file" }
                }
                TextArea { id: "p-text", label: "In two sentences", whole: true, value: "It grows with what is in it.", oninput: |_| {}, rows: "3" }
                TextArea { id: "p-text-wrong", label: "Too long", whole: true, value: "This one was refused.", wrong: "Shorten it.", oninput: |_| {}, rows: "2" }
            }
        }
    }
}

#[component]
fn Choices() -> Element {
    let mut one = use_signal(|| "1 month");
    let mut on = use_signal(|| true);
    rsx! {
        Show { name: "Choices, boxes, the switch",
            div { class: "choices",
                for word in ["None", "1 month", "2 months", "3 months"] {
                    Choice { key: "{word}", name: "p-notice", value: word, checked: one() == word, onchange: move |_| one.set(word), "{word}" }
                }
            }
            div { class: "opts gap",
                Opt { checked: on(), onchange: move |to| on.set(to), "A box" }
                Opt { checked: false, onchange: |_| {}, "Another" }
                Opt { name: "p-dot", many: false, checked: true, onchange: |_| {}, "One of several" }
                Opt { name: "p-dot", many: false, checked: false, onchange: |_| {}, "Another one" }
            }
            Switch { id: "p-switch", checked: on(), onchange: move |to| on.set(to), says: "It works at once.", "Show me every form before it goes" }
        }
    }
}

#[component]
fn Words() -> Element {
    let mut places = use_signal(|| vec!["Austin, TX".to_owned(), "Berlin".to_owned()]);
    let mut full = use_signal(|| vec!["Backend Engineer".to_owned(), "Platform Engineer".to_owned()]);
    rsx! {
        Show { name: "Words in a field",
            Tags { label: "Places", add: "Add a place", sign: Sign::Place, comma_belongs: true, words: places(), onchange: move |to| places.set(to) }
            p { class: "hint", "A comma belongs to a place." }
            div { class: "gap",
                Tags { label: "Job titles", add: "Add a title", most: 3, words: full(), onchange: move |to| full.set(to) }
            }
            p { class: "hint", "Three at most." }
        }
    }
}

#[component]
fn Over() -> Element {
    let mut asks = use_signal(|| false);
    let mut order = use_signal(|| "Best match");
    let mut fields = use_signal(|| vec!["Mid".to_owned(), "Senior".to_owned(), "Entry".to_owned()]);
    rsx! {
        Show { name: "What lies over the page",
            div { class: "btns",
                Menu { id: "p-order", name: "Order", says: order(),
                    div { class: "opts",
                        for word in ["Best match", "Newest"] {
                            Opt { key: "{word}", name: "p-order", many: false, checked: order() == word, onchange: move |_| order.set(word), "{word}" }
                        }
                    }
                }
                Filter { id: "p-level", name: "Level", chosen: fields(), onclear: move |()| fields.set(vec![]),
                    p { "What one can choose" }
                    Button { onclick: move |_| fields.set(vec!["Mid".to_owned()]), "Choose Mid" }
                }
                Button { onclick: move |_| asks.set(true), "Ask something" }
                Button { onclick: |_| say("Saved"), "Say something" }
                Button { onclick: |_| say(format!("Saved again, at some length, so that it takes the room it has {}", "on a phone")), "Say more" }
            }
            Dialog {
                id: "p-ask",
                open: asks(),
                title: "Leave this page?",
                onclose: move |()| asks.set(false),
                onsubmit: move |()| asks.set(false),
                foot: rsx! {
                    Button { look: Look::Main, size: Size::Big, submit: true, "Leave it" }
                    Button { look: Look::Bare, size: Size::Big, onclick: move |_| asks.set(false), "Not now" }
                },
                p { "The focus starts at the title, and goes back to the button when this is closed." }
            }
            Trouble { words: "This went wrong, and it says so where it did.".to_owned() }
        }
    }
}

#[component]
fn Writes() -> Element {
    let mut text = use_signal(|| "Kept as you write".to_owned());
    let mut fails = use_signal(|| false);
    let saving = use_autosave(text(), true, move |_| async move {
        dioxus_timers::sleep(Duration::from_millis(400)).await;
        if fails() {
            Err(ApiError::new(0, "unreached", "AIHawk did not answer."))
        } else {
            Ok(())
        }
    });
    let saved = saving.saved();
    rsx! {
        Show { name: "Saving while one writes",
            Field {
                id: "p-writes",
                label: "A draft",
                value: text(),
                oninput: move |to| text.set(to),
                beside: rsx! { span { class: "soft", role: "status", {saved.words()} } },
            }
            Trouble { words: saved.why().map(str::to_owned) }
            Opt { checked: fails(), onchange: move |to| fails.set(to), "The server does not answer" }
        }
    }
}

#[component]
fn Birds() -> Element {
    let mut does = use_signal(|| Does::Sit);
    let flight = use_flight();
    let all = [
        (Does::Sit, "Sits"),
        (Does::LookAround, "Looks around"),
        (Does::LookUp, "Looks up"),
        (Does::LookDown, "Looks down"),
        (Does::Hop, "Hops"),
        (Does::Land, "Lands"),
        (Does::Sleep, "Sleeps"),
    ];
    rsx! {
        Show { name: "The hawk",
            div { class: "btns",
                for size in [16, 28, 36, 40, 56, 72, 80, 96] {
                    Hawk { key: "{size}", size }
                }
            }
            div { class: "btns gap",
                Perch { flight, does: does(), size: 80 }
                for (one , name) in all {
                    Button { key: "{name}", size: Size::Small, onclick: move |_| does.set(one), "{name}" }
                }
                Button { size: Size::Small, onclick: move |_| async move { flight.carry_off(80).await }, "Carries it off" }
            }
        }
    }
}

#[component]
fn Rows() -> Element {
    let mut picked = use_signal(|| true);
    let place = |place: &str| vec![(Sign::Place, place.to_owned()), (Sign::Remote, "Remote".to_owned())];
    let long = "Senior Staff Backend Engineer for Payments, Ledgers, Reconciliation and Everything Else";
    rsx! {
        Show { name: "Rows",
            div { class: "list", "data-picking": "",
                Group { name: "Fits very well", fit: Fit::VeryWell, end: rsx! { Button { look: Look::Bare, size: Size::Small, "Score 3 with Claude" } },
                    Row { to: "/jobs/0", title: "Picked", company: "Northwind", logo: logo("Northwind"), when: "3 h", facts: place("Berlin"), pay: "€75k to €95k", pick: Pick { is_on: picked(), onpick: EventHandler::new(move |to| picked.set(to)) } }
                    Row { to: "/jobs/1", title: "It has an application already", company: "Halcyon Labs", logo: logo("Halcyon Labs"), when: "7 h", facts: place("Berlin"), end: rsx! { State { mark: Mark::Turn, "2 questions left" } } }
                }
                PickBar { count: usize::from(picked()), onprepare: |()| {} }
            }
            ul { class: "rows gap",
                Row { to: "/jobs/2", title: long, company: "A Company With Quite a Long Name as Well, Incorporated", when: "Yesterday", facts: place("Berlin and 2 more"), pay: "€175k to €195k", fit: Fit::Well, open: true }
                Row { to: "/jobs/3", title: "Without a place, a pay or an age", company: "Pineway", when: "" }
            }
            PaneHead {
                id: "p-head",
                title: long,
                company: "Northwind",
                logo: logo("Northwind"),
                go: rsx! { Go { to: "https://example.com", out: true, "Company’s page" } },
                facts: place("Berlin"),
            }
        }
    }
}

#[component]
fn Steps() -> Element {
    let mut now = use_signal(|| 2_usize);
    rsx! {
        Show { name: "Steps, and lines with a thing",
            ol { class: "steps",
                for (number , title) in [(1_usize, "Your resume"), (2, "Your details"), (3, "What you look for")] {
                    Step {
                        key: "{number}",
                        number,
                        title,
                        progress: if number < now() { Progress::Done } else if number == now() { Progress::Now } else { Progress::Later },
                        says: "It is done",
                        onchange: move |()| now.set(number),
                        Button { look: Look::Main, onclick: move |_| now += 1, "Go on" }
                    }
                }
            }
            ul { class: "things",
                Thing { mark: rsx! { Icon { sign: Sign::Laptop } }, name: rsx! { b { "This browser" } }, says: "Used now", end: rsx! { Button { "Sign out" } } }
                Thing { mark: rsx! { Logo { brand: Brand::Claude } }, name: rsx! { b { "Claude" } }, says: "Not used yet",
                    div { class: "next", "What comes next, under it." }
                }
            }
        }
    }
}

#[component]
fn Waits() -> Element {
    rsx! {
        Show { name: "Nothing here, and not yet",
            Empty { title: "No mail yet", p { "Companies write to your AIHawk address, and you read it here." } }
            RowBones { count: 3_usize }
            PaneBones {}
        }
    }
}
