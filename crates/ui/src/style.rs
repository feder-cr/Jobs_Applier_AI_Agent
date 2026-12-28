//! The style sheets, the faces and the pictures. Each file gets a name made of what is in it, so a browser keeps it for good.
use crate::dark::ground;
use dioxus::prelude::*;

/// All of the app, and signing in.
const SHEET: Asset = asset!("/assets/aihawk.css");
/// What only the pages of words have.
const WORDS: Asset = asset!("/assets/words.css");
const SANS: Asset = asset!("/assets/fonts/VendSans-latin.woff2");
const SANS_MORE: Asset = asset!("/assets/fonts/VendSans-latin-ext.woff2");
/// The paper of a resume, and nothing of the app. It is fetched where one is shown.
const SERIF: Asset = asset!("/assets/fonts/SourceSerif-normal.woff2");
const SERIF_SLANTED: Asset = asset!("/assets/fonts/SourceSerif-italic.woff2");
const ICON: Asset = asset!("/assets/icon.svg");

const LATIN: &str = "U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+0304,U+0308,U+0329,U+2000-206F,U+20AC,U+2122,U+2191,U+2193,U+2212,U+2215,U+FEFF,U+FFFD";
const LATIN_MORE: &str = "U+0100-02BA,U+02BD-02C5,U+02C7-02CC,U+02CE-02D7,U+02DD-02FF,U+0304,U+0308,U+0329,U+1D00-1DBF,U+1E00-1E9F,U+1EF2-1EFF,U+2020,U+20A0-20AB,U+20AD-20C4,U+2113,U+2C60-2C7F,U+A720-A7FF";

/// A style sheet cannot name a file whose name is made of its content, so the faces are written here.
fn faces() -> String {
    let face = |name, file: Asset, more: &str| {
        format!("@font-face{{font-family:\"{name}\";src:url(\"{file}\") format(\"woff2\");font-display:block;{more}}}")
    };
    [
        face("Vend Sans", SANS, &format!("font-weight:400 600;unicode-range:{LATIN}")),
        face(
            "Vend Sans",
            SANS_MORE,
            &format!("font-weight:400 600;unicode-range:{LATIN_MORE}"),
        ),
        face("Source Serif", SERIF, "font-weight:400 600"),
        face("Source Serif", SERIF_SLANTED, "font-weight:400;font-style:italic"),
    ]
    .concat()
}

/// What stands in the head of every page. `nonce` is what the content policy of this answer asks of a style in the page.
#[component]
pub(crate) fn Head(nonce: Option<String>, dark: bool) -> Element {
    rsx! {
        document::Link { rel: "preload", href: SANS, r#as: "font", r#type: "font/woff2", crossorigin: "anonymous" }
        document::Link { rel: "stylesheet", href: SHEET }
        document::Link { rel: "icon", href: ICON, r#type: "image/svg+xml" }
        document::Meta { name: "theme-color", content: ground(dark) }
        document::Style { nonce, {faces()} }
    }
}

/// For the page that says how it works, and other pages of words like the terms.
#[component]
pub fn WordsStyle() -> Element {
    rsx! {
        document::Link { rel: "stylesheet", href: WORDS }
    }
}
