//! Regular expressions, as the rules for resumes are written in them.

use regex::Regex;

/// `\w`, `\d` and `\b` know the plain letters and digits alone: "Mär" has a boundary after its M. The rules came from
/// JavaScript, where that is so, and were tried on many resumes that way.
pub(crate) fn pattern(source: &str) -> Regex {
    let source = source
        .replace(r"\w", "[0-9A-Za-z_]")
        .replace(r"\d", "[0-9]")
        .replace(r"\b", r"(?-u:\b)");
    Regex::new(&source).expect("written here, and used by the tests")
}

/// Each is made once, when it is first needed.
macro_rules! patterns {
    ($($(#[$about:meta])* $name:ident = $source:expr;)*) => { $(
        $(#[$about])*
        static $name: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| $crate::pattern::pattern(AsRef::<str>::as_ref(&$source)));
    )* };
}
pub(crate) use patterns;
