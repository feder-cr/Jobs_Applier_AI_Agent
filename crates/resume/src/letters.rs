//! What Unicode knows of letters. Its tables would be a tenth of all that a page downloads, and every browser has them
//! already: there it is asked, and everywhere else they are in the program.

pub(crate) use known::*;

#[cfg(not(target_arch = "wasm32"))]
mod known {
    use unicode_normalization::UnicodeNormalization;
    use unicode_properties::{GeneralCategory, GeneralCategoryGroup as Group, UnicodeGeneralCategory};

    /// A letter and its accent as one, where there is such a one.
    pub(crate) fn joined(text: &str) -> impl Iterator<Item = char> {
        text.nfc()
    }

    /// A letter, and its accent for itself.
    pub(crate) fn parted(one: char) -> impl Iterator<Item = char> {
        one.nfd()
    }

    /// Without the other ways that Unicode has to write a letter or a digit: "４０" is 40 and "½" is 1/2.
    pub(crate) fn plain(text: &str) -> String {
        text.nfkc().collect()
    }

    pub(crate) fn is_letter(one: char) -> bool {
        one.general_category_group() == Group::Letter
    }

    pub(crate) fn is_capital(one: char) -> bool {
        one.general_category() == GeneralCategory::UppercaseLetter
    }

    #[cfg(feature = "read")]
    pub(crate) fn is_small(one: char) -> bool {
        one.general_category() == GeneralCategory::LowercaseLetter
    }

    /// An accent, which stands on the letter before it.
    pub(crate) fn is_mark(one: char) -> bool {
        one.general_category_group() == Group::Mark
    }

    /// A space of any kind, the end of a line, or an order to a machine.
    pub(crate) fn is_gap(one: char) -> bool {
        one.general_category() == GeneralCategory::Control || one.general_category_group() == Group::Separator
    }

    /// What nobody sees, or what no letter was given to yet.
    pub(crate) fn is_unseen(one: char) -> bool {
        one.general_category_group() == Group::Other
    }
}

#[cfg(target_arch = "wasm32")]
mod known {
    use js_sys::{JsString, RegExp};
    use std::thread::LocalKey;

    fn normal(text: &str, form: &str) -> String {
        JsString::from(text).normalize(form).into()
    }

    pub(crate) fn joined(text: &str) -> impl Iterator<Item = char> + use<> {
        normal(text, "NFC").chars().collect::<Vec<_>>().into_iter()
    }

    pub(crate) fn parted(one: char) -> impl Iterator<Item = char> {
        let parts = normal(one.encode_utf8(&mut [0; 4]), "NFD");
        parts.chars().collect::<Vec<_>>().into_iter()
    }

    pub(crate) fn plain(text: &str) -> String {
        normal(text, "NFKC")
    }

    thread_local! {
        static LETTER: RegExp = RegExp::new(r"\p{L}", "u");
        static CAPITAL: RegExp = RegExp::new(r"\p{Lu}", "u");
        static MARK: RegExp = RegExp::new(r"\p{M}", "u");
        static GAP: RegExp = RegExp::new(r"[\p{Cc}\p{Z}]", "u");
        static UNSEEN: RegExp = RegExp::new(r"\p{C}", "u");
    }

    /// Asked only for what the standard library cannot tell by itself, because to ask takes a while.
    fn is(class: &'static LocalKey<RegExp>, one: char) -> bool {
        class.with(|class| class.test(one.encode_utf8(&mut [0; 4])))
    }

    pub(crate) fn is_letter(one: char) -> bool {
        one.is_ascii_alphabetic() || (one.is_alphabetic() && is(&LETTER, one))
    }

    pub(crate) fn is_capital(one: char) -> bool {
        one.is_ascii_uppercase() || (one.is_uppercase() && is(&CAPITAL, one))
    }

    pub(crate) fn is_mark(one: char) -> bool {
        !one.is_ascii() && is(&MARK, one)
    }

    pub(crate) fn is_gap(one: char) -> bool {
        !one.is_alphanumeric() && is(&GAP, one)
    }

    pub(crate) fn is_unseen(one: char) -> bool {
        !one.is_alphanumeric() && is(&UNSEEN, one)
    }
}
