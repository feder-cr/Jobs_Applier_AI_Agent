//! Light or dark. AIHawk is light, whatever the computer is set to.

/// Here while someone wants dark mode in this browser.
pub const DARK_COOKIE: &str = "__Host-aihawk-dark";
/// How many seconds the browser keeps it: a year.
pub const DARK_LASTS: i64 = 365 * 24 * 60 * 60;

/// Dark is for someone who is signed in and switched it on, because the switch is in the app: a page anyone can open
/// would have no way back. `cookie` is what the browser sent for [`DARK_COOKIE`].
pub fn is_dark(cookie: Option<&str>, signed_in: bool) -> bool {
    cookie == Some("1") && signed_in
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_is_only_for_someone_signed_in_who_switched_it_on() {
        for (cookie, signed_in, dark) in [
            (Some("1"), true, true),
            (Some("1"), false, false),
            (Some("0"), true, false),
            (None, true, false),
        ] {
            assert_eq!(is_dark(cookie, signed_in), dark, "{cookie:?} {signed_in}");
        }
        assert_eq!(DARK_LASTS, 31_536_000);
    }
}
