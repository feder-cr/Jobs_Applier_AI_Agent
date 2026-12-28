//! The signs beside words: icons, the marks of apps, the mark of a state, how well a job fits, a count.
use dioxus::prelude::*;

/// Drawings that stand in the page itself, so that they are there with the first words and take the color around them.
macro_rules! drawings {
    ($(#[$about:meta])* $name:ident { $($one:ident = $drawing:literal,)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($one),* }

        impl $name {
            /// Every one there is.
            pub const ALL: &[Self] = &[$(Self::$one),*];

            fn drawing(self) -> &'static str {
                match self { $(Self::$one => $drawing),* }
            }
        }
    };
}

drawings! {
    /// Line icons on a 20 grid, 1.5 px, round ends. All from this one set.
    Sign {
        Jobs = r#"<rect x="3" y="6.5" width="14" height="10" rx="1.5"/><path d="M7.5 6.5V5a1.5 1.5 0 0 1 1.5-1.5h2A1.5 1.5 0 0 1 12.5 5v1.5M3 11h14"/>"#,
        Applications = r#"<path d="M11.5 3H6a1.5 1.5 0 0 0-1.5 1.5v11A1.5 1.5 0 0 0 6 17h8a1.5 1.5 0 0 0 1.5-1.5V7z"/><path d="M7.7 11.5l1.7 1.7 3-3.2"/>"#,
        Inbox = r#"<rect x="3" y="4.5" width="14" height="11" rx="1.5"/><path d="M3.5 6l6.5 5 6.5-5"/>"#,
        Resume = r#"<rect x="4.5" y="3" width="11" height="14" rx="1.5"/><path d="M7.5 7h5M7.5 10h5M7.5 13h3"/>"#,
        Profile = r#"<circle cx="10" cy="7" r="3"/><path d="M4.5 16.5c.6-3 2.7-4.5 5.5-4.5s4.9 1.5 5.5 4.5"/>"#,
        Ai = r#"<path d="M7.5 3v3.5M12.5 3v3.5M5 6.5h10V10a5 5 0 0 1-10 0zM10 15v2.5"/>"#,
        Left = r#"<path d="M3 11.5L17 4l-3.5 13-3.7-4.3z"/><path d="M17 4l-7.2 8.7"/>"#,
        Me = r#"<circle cx="10" cy="10" r="7"/><circle cx="10" cy="8.3" r="2.2"/><path d="M5.7 15.4c.8-1.9 2.3-2.8 4.3-2.8s3.5.9 4.3 2.8"/>"#,
        Fold = r#"<rect x="3" y="4" width="14" height="12" rx="2"/><path d="M8 4v12"/>"#,
        Search = r#"<circle cx="9" cy="9" r="5"/><path d="M12.8 12.8L16.5 16.5"/>"#,
        Place = r#"<path d="M10 17.5s5.5-4.6 5.5-9a5.5 5.5 0 0 0-11 0c0 4.4 5.5 9 5.5 9z"/><circle cx="10" cy="8.5" r="1.8"/>"#,
        Filters = r#"<path d="M3 6h7M14 6h3M3 14h3M10 14h7"/><circle cx="12" cy="6" r="2"/><circle cx="8" cy="14" r="2"/>"#,
        Onsite = r#"<path d="M4.5 17V4.5A1.5 1.5 0 0 1 6 3h8a1.5 1.5 0 0 1 1.5 1.5V17M3 17h14M8 6.5h.01M12 6.5h.01M8 10h.01M12 10h.01M8.5 17v-3.5h3V17"/>"#,
        Hybrid = r#"<path d="M3.5 7.5h12M12.5 4.5l3 3-3 3M16.5 13h-12M7.5 10l-3 3 3 3"/>"#,
        Remote = r#"<path d="M3 9.5L10 3.5l7 6M5 8v7.5A1.5 1.5 0 0 0 6.5 17h7a1.5 1.5 0 0 0 1.5-1.5V8M8.5 17v-4.5h3V17"/>"#,
        Pay = r#"<rect x="2.5" y="5" width="15" height="10" rx="1.5"/><circle cx="10" cy="10" r="2.2"/><path d="M5.5 10h.01M14.5 10h.01"/>"#,
        When = r#"<circle cx="10" cy="10" r="7"/><path d="M10 6v4.2l2.7 1.8"/>"#,
        File = r#"<path d="M11.5 3H6a1.5 1.5 0 0 0-1.5 1.5v11A1.5 1.5 0 0 0 6 17h8a1.5 1.5 0 0 0 1.5-1.5V7zM11.5 3v4h4"/>"#,
        Bin = r#"<path d="M4 5.5h12M8 5.5V4h4v1.5M5.5 5.5l.7 10a1.5 1.5 0 0 0 1.5 1.5h4.6a1.5 1.5 0 0 0 1.5-1.5l.7-10"/>"#,
        Plus = r#"<path d="M10 4.5v11M4.5 10h11"/>"#,
        Up = r#"<path d="M10 16V4.5M5.5 9L10 4.5 14.5 9M4 16.5h12"/>"#,
        Terminal = r#"<rect x="2.5" y="4" width="15" height="12" rx="1.5"/><path d="M5.5 8l2.5 2-2.5 2M10 12.5h4"/>"#,
        Keep = r#"<path d="M6 3.5h8a1 1 0 0 1 1 1V16.5l-5-3.5-5 3.5V4.5a1 1 0 0 1 1-1z"/>"#,
        Down = r#"<path d="M6 8l4 4 4-4"/>"#,
        Back = r#"<path d="M12 4.5L6.5 10l5.5 5.5"/>"#,
        Next = r#"<path d="M8 4.5l5.5 5.5L8 15.5"/>"#,
        Out = r#"<path d="M7.5 5H15v7.5M15 5L5.5 14.5"/>"#,
        Moon = r#"<path d="M16 11.8A6.5 6.5 0 1 1 8.2 4 5.2 5.2 0 0 0 16 11.8z"/>"#,
        Keys = r#"<rect x="2.5" y="5" width="15" height="10" rx="1.5"/><path d="M6 8.5h.01M9 8.5h.01M12 8.5h.01M14.5 8.5h.01M7 12h6"/>"#,
        App = r#"<path d="M8 12l4-4M9 6l1.5-1.5a3.2 3.2 0 0 1 4.5 4.5L13.5 10.5M11 14l-1.5 1.5A3.2 3.2 0 0 1 5 11l1.5-1.5"/>"#,
        How = r#"<path d="M4 5.5h12M4 10h12M4 14.5h7"/>"#,
        Price = r#"<path d="M10.5 3H16a1 1 0 0 1 1 1v5.5L10 16.5a1 1 0 0 1-1.4 0L3.5 11.4a1 1 0 0 1 0-1.4z"/><path d="M13.5 6.5h.01"/>"#,
        Ask = r#"<circle cx="10" cy="10" r="7"/><path d="M8 8.2c.2-1.2 1-1.8 2-1.8 1.2 0 2.1.7 2.1 1.8 0 1.5-2.1 1.6-2.1 3M10 13.7h.01"/>"#,
        Pen = r#"<path d="M4 16l.8-3.3L13 4.5a1.4 1.4 0 0 1 2 0l.5.5a1.4 1.4 0 0 1 0 2l-8.2 8.2z"/><path d="M11.7 5.8l2.5 2.5"/>"#,
        Copy = r#"<rect x="7" y="7" width="9.5" height="9.5" rx="1.5"/><path d="M13 7V5a1.5 1.5 0 0 0-1.5-1.5H5A1.5 1.5 0 0 0 3.5 5v6.5A1.5 1.5 0 0 0 5 13h2"/>"#,
        Save = r#"<path d="M10 3.5v9M6.5 9l3.5 3.5L13.5 9M4 16.5h12"/>"#,
        Laptop = r#"<rect x="4" y="4.5" width="12" height="8.5" rx="1.5"/><path d="M2.5 16h15"/>"#,
        Exit = r#"<path d="M8 3.5H5A1.5 1.5 0 0 0 3.5 5v10A1.5 1.5 0 0 0 5 16.5h3M12.5 6.5L16 10l-3.5 3.5M16 10H8"/>"#,
    }
}

drawings! {
    /// The apps and plans that AIHawk works with.
    Brand {
        Claude = r#"<path d="M4.709 15.955l4.72-2.647.08-.23-.08-.128H9.2l-.79-.048-2.698-.073-2.339-.097-2.266-.122-.571-.121L0 11.784l.055-.352.48-.321.686.06 1.52.103 2.278.158 1.652.097 2.449.255h.389l.055-.157-.134-.098-.103-.097-2.358-1.596-2.552-1.688-1.336-.972-.724-.491-.364-.462-.158-1.008.656-.722.881.06.225.061.893.686 1.908 1.476 2.491 1.833.365.304.145-.103.019-.073-.164-.274-1.355-2.446-1.446-2.49-.644-1.032-.17-.619a2.97 2.97 0 01-.104-.729L6.283.134 6.696 0l.996.134.42.364.62 1.414 1.002 2.229 1.555 3.03.456.898.243.832.091.255h.158V9.01l.128-1.706.237-2.095.23-2.695.08-.76.376-.91.747-.492.584.28.48.685-.067.444-.286 1.851-.559 2.903-.364 1.942h.212l.243-.242.985-1.306 1.652-2.064.73-.82.85-.904.547-.431h1.033l.76 1.129-.34 1.166-1.064 1.347-.881 1.142-1.264 1.7-.79 1.36.073.11.188-.02 2.856-.606 1.543-.28 1.841-.315.833.388.091.395-.328.807-1.969.486-2.309.462-3.439.813-.042.03.049.061 1.549.146.662.036h1.622l3.02.225.79.522.474.638-.079.485-1.215.62-1.64-.389-3.829-.91-1.312-.329h-.182v.11l1.093 1.068 2.006 1.81 2.509 2.33.127.578-.322.455-.34-.049-2.205-1.657-.851-.747-1.926-1.62h-.128v.17l.444.649 2.345 3.521.122 1.08-.17.353-.608.213-.668-.122-1.374-1.925-1.415-2.167-1.143-1.943-.14.08-.674 7.254-.316.37-.729.28-.607-.461-.322-.747.322-1.476.389-1.924.315-1.53.286-1.9.17-.632-.012-.042-.14.018-1.434 1.967-2.18 2.945-1.726 1.845-.414.164-.717-.37.067-.662.401-.589 2.388-3.036 1.44-1.882.93-1.086-.006-.158h-.055L4.132 18.56l-1.13.146-.487-.456.061-.746.231-.243 1.908-1.312-.006.006z"></path>"#,
        ChatGpt = r#"<path d="M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z"></path>"#,
        Codex = r#"<path clip-rule="evenodd" d="M8.086.457a6.105 6.105 0 013.046-.415c1.333.153 2.521.72 3.564 1.7a.117.117 0 00.107.029c1.408-.346 2.762-.224 4.061.366l.063.03.154.076c1.357.703 2.33 1.77 2.918 3.198.278.679.418 1.388.421 2.126a5.655 5.655 0 01-.18 1.631.167.167 0 00.04.155 5.982 5.982 0 011.578 2.891c.385 1.901-.01 3.615-1.183 5.14l-.182.22a6.063 6.063 0 01-2.934 1.851.162.162 0 00-.108.102c-.255.736-.511 1.364-.987 1.992-1.199 1.582-2.962 2.462-4.948 2.451-1.583-.008-2.986-.587-4.21-1.736a.145.145 0 00-.14-.032c-.518.167-1.04.191-1.604.185a5.924 5.924 0 01-2.595-.622 6.058 6.058 0 01-2.146-1.781c-.203-.269-.404-.522-.551-.821a7.74 7.74 0 01-.495-1.283 6.11 6.11 0 01-.017-3.064.166.166 0 00.008-.074.115.115 0 00-.037-.064 5.958 5.958 0 01-1.38-2.202 5.196 5.196 0 01-.333-1.589 6.915 6.915 0 01.188-2.132c.45-1.484 1.309-2.648 2.577-3.493.282-.188.55-.334.802-.438.286-.12.573-.22.861-.304a.129.129 0 00.087-.087A6.016 6.016 0 015.635 2.31C6.315 1.464 7.132.846 8.086.457zm-.804 7.85a.848.848 0 00-1.473.842l1.694 2.965-1.688 2.848a.849.849 0 001.46.864l1.94-3.272a.849.849 0 00.007-.854l-1.94-3.393zm5.446 6.24a.849.849 0 000 1.695h4.848a.849.849 0 000-1.696h-4.848z"></path>"#,
        Cursor = r#"<path d="M22.106 5.68L12.5.135a.998.998 0 00-.998 0L1.893 5.68a.84.84 0 00-.419.726v11.186c0 .3.16.577.42.727l9.607 5.547a.999.999 0 00.998 0l9.608-5.547a.84.84 0 00.42-.727V6.407a.84.84 0 00-.42-.726zm-.603 1.176L12.228 22.92c-.063.108-.228.064-.228-.061V12.34a.59.59 0 00-.295-.51l-9.11-5.26c-.107-.062-.063-.228.062-.228h18.55c.264 0 .428.286.296.514z"></path>"#,
    }
}

/// A line icon beside words. It says nothing by itself, so a button with nothing else needs an `aria-label`.
#[component]
pub fn Icon(sign: Sign, #[props(default)] small: bool) -> Element {
    rsx! {
        svg {
            class: if small { "icon icon-sm" } else { "icon" },
            view_box: "0 0 20 20",
            "aria-hidden": "true",
            dangerous_inner_html: sign.drawing(),
        }
    }
}

#[component]
pub fn Logo(brand: Brand) -> Element {
    rsx! {
        svg {
            class: "logo",
            view_box: "0 0 24 24",
            fill: "currentColor",
            "fill-rule": "evenodd",
            "aria-hidden": "true",
            dangerous_inner_html: brand.drawing(),
        }
    }
}

/// The x that takes something out or closes it. Always in a button of class `x` with a name.
#[component]
pub fn Cross() -> Element {
    rsx! {
        svg { view_box: "0 0 14 14", "aria-hidden": "true",
            path { d: "M3.5 3.5l7 7M10.5 3.5l-7 7" }
        }
    }
}

/// A check: yes, this one. `lacks` is the dash for what is not there.
#[component]
pub fn Tick(#[props(default)] lacks: bool) -> Element {
    rsx! {
        svg { class: "tick", view_box: "0 0 16 16", "aria-hidden": "true",
            path { d: if lacks { "M4 8h8" } else { "M3 8.5l3.3 3.3L13 5" } }
        }
    }
}

/// What an application waits for, or what became of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The person's turn. The one yellow thing.
    Turn,
    /// It is being worked on.
    Work,
    Sent,
    /// Sent, and the company said so.
    Sure,
    /// It may have arrived. Nobody knows, and nothing is sent twice.
    Maybe,
    Not,
}

impl Mark {
    pub const ALL: [Mark; 6] = [Mark::Turn, Mark::Work, Mark::Sent, Mark::Sure, Mark::Maybe, Mark::Not];
}

/// The mark of a state and its words, which stay soft: the mark carries it.
#[component]
pub fn State(mark: Mark, children: Element) -> Element {
    let (class, line) = match mark {
        Mark::Turn => ("state state-turn", None),
        Mark::Work => ("state state-work", Some("M8 2.5A5.5 5.5 0 1 1 2.5 8")),
        Mark::Sent => ("state state-sent", Some("M3 8.5l3.3 3.3L13 5")),
        Mark::Sure => ("state state-sure", Some("M1 8.7l3.1 3.1L10.4 5.3M8.3 11.3l.6.5L15 5.3")),
        Mark::Maybe => ("state state-maybe", Some("M3 8.5l3.3 3.3L13 5")),
        Mark::Not => ("state state-not", Some("M4 4l8 8M12 4l-8 8")),
    };
    rsx! {
        span { class,
            if let Some(line) = line {
                svg { view_box: "0 0 16 16", "aria-hidden": "true",
                    path { d: line, stroke_dasharray: (mark == Mark::Maybe).then_some("1.5 2.6") }
                }
            } else {
                Dot {}
            }
            {children}
        }
    }
}

/// Your turn, and nothing else.
#[component]
pub fn Dot() -> Element {
    rsx! {
        span { class: "dot" }
    }
}

/// How many of something wait for the person. Never for "18 jobs". Nothing is shown for none.
#[component]
pub fn Count(n: u32) -> Element {
    if n == 0 {
        return rsx! {};
    }
    rsx! {
        span { class: "count",
            span { class: "sr", ", " }
            "{n}"
            span { class: "sr", if n == 1 { " waits for you" } else { " wait for you" } }
        }
    }
}

/// How well a job fits the resume, as an AI judged it or as the rules do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    Badly,
    InPart,
    Well,
    VeryWell,
}

impl Fit {
    /// From a score of one to five.
    pub fn of(score: u8) -> Fit {
        match score {
            0..=2 => Fit::Badly,
            3 => Fit::InPart,
            4 => Fit::Well,
            _ => Fit::VeryWell,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Fit::VeryWell => "Fits very well",
            Fit::Well => "Fits well",
            Fit::InPart => "Fits in part",
            Fit::Badly => "Fits badly",
        }
    }
}

/// Three steps that go up. `says` where its words do not stand beside it.
#[component]
pub fn FitMark(fit: Fit, #[props(default)] says: bool) -> Element {
    let off = |step: Fit| (fit < step).then_some("off");
    rsx! {
        svg {
            class: "fit",
            view_box: "0 0 14 14",
            role: says.then_some("img"),
            "aria-label": says.then_some(fit.words()),
            "aria-hidden": (!says).then_some("true"),
            rect { x: "0.5", y: "9", width: "3", height: "4", rx: "0.8", class: off(Fit::InPart) }
            rect { x: "5.5", y: "5.5", width: "3", height: "7.5", rx: "0.8", class: off(Fit::Well) }
            rect { x: "10.5", y: "2", width: "3", height: "11", rx: "0.8", class: off(Fit::VeryWell) }
        }
    }
}
