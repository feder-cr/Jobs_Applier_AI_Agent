//! The details form apart from how it looks: what it holds, and what the server says is wrong with it.

use crate::countries::has_postal_codes;
use contract::{Details, Extra, WorkAuthorization, trimmed};
use std::collections::BTreeMap;

/// Where the person stands on working in a country, as people say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permit {
    Yes,
    Later,
    No,
}

impl Permit {
    pub const ALL: [Self; 3] = [Self::Yes, Self::Later, Self::No];

    pub fn of(authorization: &WorkAuthorization) -> Self {
        match (authorization.authorized, authorization.needs_sponsorship) {
            (true, false) => Self::Yes,
            (true, true) => Self::Later,
            (false, _) => Self::No,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Self::Yes => "I may work there",
            Self::Later => "I may work there now, and need a visa later",
            Self::No => "I need a visa to work there",
        }
    }

    pub fn in_country(self, country: impl Into<String>) -> WorkAuthorization {
        let (authorized, needs_sponsorship) = (self != Self::No, self != Self::Yes);
        WorkAuthorization {
            country: country.into(),
            authorized,
            needs_sponsorship,
        }
    }
}

/// The details of someone who gave none yet.
pub fn empty_details(email: impl Into<String>) -> Details {
    Details {
        first_name: String::new(),
        last_name: String::new(),
        email: email.into(),
        phone: String::new(),
        country: "US".into(),
        postal_code: String::new(),
        street: None,
        city: None,
        state: None,
        linkedin: None,
        github: None,
        website: None,
        work_authorizations: vec![],
    }
}

/// Whether an application can be sent with them.
pub fn is_complete(details: &Details) -> bool {
    let needed = [
        &details.first_name,
        &details.last_name,
        &details.phone,
        &details.country,
    ];
    let has_place = !details.postal_code.is_empty() || !has_postal_codes(&details.country);
    needed.iter().all(|text| !text.is_empty()) && has_place
}

/// What the server found wrong, by the field of the form it belongs to. The refusal goes by path ("details.phone"), and
/// the form knows its fields by their first name.
pub fn mistakes_in(extra: &Extra) -> BTreeMap<&str, &str> {
    let on_its_field = |(path, words)| {
        let path: &str = String::as_str(path);
        let path = path.strip_prefix("details.").unwrap_or(path);
        (path.split('.').next().unwrap_or(path), String::as_str(words))
    };
    extra.fields.iter().map(on_its_field).collect()
}

/// What was typed, as it is kept: no blanks around it, links with their https.
pub fn tidy(details: Details) -> Details {
    let clean = |text: String| trimmed(&text).to_owned();
    let or_nothing = |text: Option<String>| text.map(clean).filter(|text| !text.is_empty());
    let web = |text| or_nothing(text).map(|link| if is_web(&link) { link } else { format!("https://{link}") });
    Details {
        first_name: clean(details.first_name),
        last_name: clean(details.last_name),
        email: clean(details.email),
        phone: clean(details.phone),
        postal_code: clean(details.postal_code),
        street: or_nothing(details.street),
        city: or_nothing(details.city),
        state: or_nothing(details.state),
        linkedin: web(details.linkedin),
        github: web(details.github),
        website: web(details.website),
        ..details
    }
}

fn is_web(link: &str) -> bool {
    let starts = |with: &str| {
        link.get(..with.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(with))
    };
    starts("https://") || starts("http://")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_are_kept_without_blanks_and_a_link_works_however_it_was_typed() {
        let typed = Details {
            first_name: " Ada ".into(),
            city: Some(" ".into()),
            linkedin: Some("linkedin.com/in/ada-example".into()),
            github: Some("HTTP://github.com/ada-example".into()),
            website: Some(String::new()),
            ..empty_details("ada@example.com")
        };
        let tidy = tidy(typed);
        assert_eq!((tidy.first_name.as_str(), tidy.city, tidy.website), ("Ada", None, None));
        assert_eq!(tidy.linkedin.as_deref(), Some("https://linkedin.com/in/ada-example"));
        assert_eq!(tidy.github.as_deref(), Some("HTTP://github.com/ada-example"));
    }

    #[test]
    fn no_field_keeps_the_blanks_around_it() {
        let all = |text: &str, link: &str| Details {
            first_name: text.into(),
            last_name: text.into(),
            phone: text.into(),
            country: "DE".into(),
            postal_code: text.into(),
            street: Some(text.into()),
            city: Some(text.into()),
            state: Some(text.into()),
            linkedin: Some(link.into()),
            github: Some(link.into()),
            website: Some(link.into()),
            ..empty_details(text)
        };
        assert_eq!(tidy(all(" x\t", " x.example ")), all("x", "https://x.example"));
    }

    #[test]
    fn what_the_server_finds_wrong_lands_on_its_field() {
        let fields = [
            ("details.phone", "Too short."),
            ("details.workAuthorizations.0.country", "Which one?"),
            ("email", "Not one."),
        ];
        let fields = fields.map(|(path, words)| (path.to_owned(), words.to_owned())).into();
        let extra = Extra {
            fields,
            ..Extra::default()
        };
        let expected = [
            ("phone", "Too short."),
            ("workAuthorizations", "Which one?"),
            ("email", "Not one."),
        ];
        assert_eq!(mistakes_in(&extra), expected.into());
        assert!(mistakes_in(&Extra::default()).is_empty());
    }

    #[test]
    fn each_way_to_say_where_one_may_work_is_read_back_as_the_same_one() {
        for permit in Permit::ALL {
            assert_eq!(Permit::of(&permit.in_country("US")), permit);
        }
        let words: std::collections::BTreeSet<_> = Permit::ALL.into_iter().map(Permit::words).collect();
        assert_eq!(words.len(), Permit::ALL.len());
        let neither = WorkAuthorization {
            country: "US".into(),
            authorized: false,
            needs_sponsorship: false,
        };
        assert_eq!(Permit::of(&neither), Permit::No);
    }

    #[test]
    fn a_postal_code_is_needed_only_where_there_are_any() {
        let without = Details {
            first_name: "Ada".into(),
            last_name: "Rossi".into(),
            phone: "+1 312 555 0142".into(),
            ..empty_details("ada@example.com")
        };
        assert!(!is_complete(&without));
        assert!(is_complete(&Details {
            postal_code: "60601".into(),
            ..without.clone()
        }));
        assert!(is_complete(&Details {
            country: "AE".into(),
            ..without
        }));
    }
}
