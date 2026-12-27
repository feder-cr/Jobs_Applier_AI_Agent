//! The square of a company: its logo, or the first letters of its name.
use crate::device::{Picture, use_device};
use dioxus::prelude::*;
use std::rc::Rc;

/// "Quill and Post" is QP: the first letters of up to two words that do not begin small. Where all do, of any two.
pub fn initials(name: &str) -> String {
    let words = || {
        name.split(|letter: char| !letter.is_alphanumeric())
            .filter_map(|word| word.chars().next())
    };
    let two =
        |letters: &mut dyn Iterator<Item = char>| letters.take(2).flat_map(char::to_uppercase).collect::<String>();
    let mut said = two(&mut words().filter(|first| !first.is_lowercase()));
    if said.is_empty() {
        said = two(&mut words());
    }
    // A name of signs alone.
    if said.is_empty() {
        name.trim().chars().take(1).collect()
    } else {
        said
    }
}

/// 40 px in a row, `Big` 56 in what is open, `Small` 24 in a line of words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Square {
    Small,
    #[default]
    Row,
    Big,
}

/// The logo stands on white, whole and never cropped. It comes straight from the service that knows the logos of
/// companies, the one address the content policy lets pictures in from, and that gets to know this site and no page of it.
/// Until it is here, and when it never comes, the letters stand in the same square, so that nothing jumps. The name always
/// stands beside it.
#[component]
pub fn CompanyLogo(name: String, logo: Option<String>, #[props(default)] size: Square) -> Element {
    let device = use_device();
    let mut picture = use_signal(|| None::<Rc<MountedData>>);
    // Which address it was: another company in the same place starts with its letters again.
    let mut seen = use_signal(|| None::<(String, Picture)>);
    let kind = seen
        .read()
        .as_ref()
        .filter(|(at, _)| Some(at) == logo.as_ref())
        .map(|(_, kind)| *kind);
    let kind_class = match kind {
        None => "co-letters",
        Some(Picture::Mark) => "",
        Some(Picture::Whole) => "co-whole",
    };
    let (size_class, side) = match size {
        Square::Small => ("co-small", "24"),
        Square::Row => ("", "40"),
        Square::Big => ("co-big", "56"),
    };
    let at_once = (device.clone(), logo.clone());
    rsx! {
        span { class: crate::cx(["co", size_class, kind_class]), "aria-hidden": "true",
            if kind.is_none() {
                {initials(&name)}
            }
            if let Some(logo) = logo {
                img {
                    key: "{logo}",
                    src: "{logo}",
                    alt: "",
                    width: side,
                    height: side,
                    loading: "lazy",
                    decoding: "async",
                    referrerpolicy: "origin",
                    // What it is can only be read from a picture that was asked for this way.
                    crossorigin: "anonymous",
                    onmounted: move |at| {
                        // It may have come before this program did.
                        let (device, logo) = &at_once;
                        seen.set(logo.clone().zip(device.look_at(&at.data())));
                        picture.set(Some(at.data()));
                    },
                    onload: move |_| {
                        let kind = picture.peek().as_ref().and_then(|at| device.look_at(at));
                        seen.set(Some((logo.clone(), kind.unwrap_or(Picture::Mark))));
                    },
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;

    #[test]
    fn a_company_without_a_logo_has_its_first_letters() {
        for (name, letters) in [
            ("Pell & Marlow", "PM"),
            ("Quill and Post", "QP"),
            ("Northwind", "N"),
            ("Juniper9", "J"),
            ("3M", "3"),
            ("élan vital group", "ÉV"),
            ("日本 会社", "日会"),
            ("🦊", "🦊"),
            (" ", ""),
        ] {
            assert_eq!(initials(name), letters, "{name}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_letters_stand_there_until_the_logo_is() {
        fn app() -> Element {
            let mut name = use_signal(|| "Quill and Post");
            rsx! {
                CompanyLogo { name: name(), logo: (name() != "Northwind").then(|| "https://logos.example/quill".to_owned()) }
                button { onclick: move |_| name.set("Northwind"), "Another" }
            }
        }
        let mut page = Page::open(app).await;
        assert_eq!(page.says_at(".co"), "QP");
        page.hands.picture.set(Some(Picture::Whole));
        page.loaded("<img>").await;
        assert_eq!(page.says_at(".co-whole"), "");
        page.press("Another").await;
        assert_eq!(page.says_at(".co-letters"), "N");
    }
}
