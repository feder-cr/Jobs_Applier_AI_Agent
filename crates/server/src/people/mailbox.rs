//! Which addresses are one inbox, and which are at a provider that anyone can have one at.

use std::sync::LazyLock;

use regex::Regex;

/// Those that read nothing after a plus, like Gmail. Anywhere else a+b may be somebody of their own.
static DROPS_TAGS: LazyLock<Regex> = LazyLock::new(|| {
    hosts(r"(outlook|hotmail|live)\.COUNTRY|(icloud|me|mac|msn|fastmail|protonmail)\.com|(proton|pm)\.me")
});
static BIG: LazyLock<Regex> = LazyLock::new(|| {
    hosts(
        r"(gmail|yahoo|ymail|aol|gmx|yandex|zoho|naver|qq|163|126|orange|libero|web|mail|free|seznam|rediffmail)\.COUNTRY",
    )
});

fn hosts(names: &str) -> Regex {
    let names = names.replace("COUNTRY", r"(com|[a-z]{2}|com?\.[a-z]{2})");
    Regex::new(&format!("^({names})$")).expect("the two above are patterns")
}

/// The inbox behind an address, so that writing it in another way does not make another person.
pub(super) fn mailbox_of(email: &str) -> String {
    let email = email.to_lowercase();
    let (name, host) = email.split_once('@').unwrap_or((&email, ""));
    let untagged = name.split('+').next().unwrap_or(name);
    if matches!(host, "gmail.com" | "googlemail.com") {
        // Gmail reads no dots either.
        return format!("{}@gmail.com", untagged.replace('.', ""));
    }
    let name = if DROPS_TAGS.is_match(host) { untagged } else { name };
    format!("{name}@{host}")
}

/// The domain of an address, or None where so many people have theirs that it says nothing.
pub(super) fn own_domain_of(mailbox: &str) -> Option<&str> {
    let (_, host) = mailbox.split_once('@')?;
    (!DROPS_TAGS.is_match(host) && !BIG.is_match(host)).then_some(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_is_another_person_only_where_it_can_be_one() {
        for (written, one) in [
            ("J.Doe+x@gmail.com", "jdoe@gmail.com"),
            ("jdoe@googlemail.com", "jdoe@gmail.com"),
            ("j.doe+x@example.com", "j.doe+x@example.com"),
            ("me+7@outlook.example.com", "me+7@outlook.example.com"),
            ("me+7@notme.com", "me+7@notme.com"),
        ] {
            assert_eq!(mailbox_of(written), one);
        }
        for host in [
            "outlook.com",
            "hotmail.co.uk",
            "live.fr",
            "icloud.com",
            "me.com",
            "proton.me",
            "fastmail.com",
        ] {
            assert_eq!(mailbox_of(&format!("Me+7@{host}")), format!("me@{host}"));
        }
    }

    #[test]
    fn a_domain_says_something_where_not_everyone_has_theirs() {
        assert_eq!(own_domain_of("jane@example.com"), Some("example.com"));
        for host in ["gmail.com", "yahoo.co.uk", "gmx.de", "live.fr", "pm.me"] {
            assert_eq!(own_domain_of(&format!("jane@{host}")), None);
        }
    }
}
