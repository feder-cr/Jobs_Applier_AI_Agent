//! What someone writes about themselves, apart from how it looks: what is sent of it, what keeps it from being sent, and
//! what stays when the server knows something new.
use contract::{Details, Extra, Profile, ProfilePatch, Search};
use rules::countries::has_postal_codes;
use rules::details::{mistakes_in, tidy};
use rules::search::Wanted;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// What is wrong, by the name the contract has for the field.
pub type Mistakes = BTreeMap<String, String>;

/// What a press on the button is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    /// A step of setting up asks for all of it.
    Details,
    Search,
    /// The profile takes what was changed, so that nobody has to fill in one part to save the other.
    Changes,
}

fn fields(of: &impl Serialize) -> Map<String, Value> {
    match json!(of) {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

/// What was changed, as a patch with nothing else in it, so that two devices do not undo each other. None when nothing was.
fn changes<T: Serialize, Patch: DeserializeOwned>(before: &T, now: &T) -> Option<Patch> {
    let (before, mut now) = (fields(before), fields(now));
    now.retain(|field, value| before.get(field) != Some(value));
    let patch =
        |now: Map<_, _>| serde_json::from_value(now.into()).expect("a patch takes every field of what it changes");
    (!now.is_empty()).then(|| patch(now))
}

/// What stands in a form once the server knows something new. What the person changed since `before` is never written over.
pub fn kept<T: Serialize + DeserializeOwned>(typed: &T, before: &T, now: &T) -> T {
    let (mut typed, before, mut now) = (fields(typed), fields(before), fields(now));
    typed.retain(|field, value| before.get(field) != Some(value));
    now.extend(typed);
    serde_json::from_value(now.into()).expect("each field is one of the same kind of thing")
}

/// The saved search as the form has it. "Remote jobs too" of the terminal is one of the ways to work here.
pub fn as_asked(search: &Search) -> Search {
    Wanted::saved(search.clone()).to_save()
}

/// Whether something was changed and is not saved.
pub fn is_touched(saved: &Profile, details: &Details, search: &Search) -> bool {
    tidy(details.clone()) != tidy(saved.details.clone()) || *search != as_asked(&saved.search)
}

/// What was typed and is not saved, as the tab keeps it: a page that was left, a reload and a sign-in that ended lose none
/// of it.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Unsaved {
    /// Whose it is: the address they sign in with.
    pub who: String,
    /// What was saved as they typed, to tell what they changed.
    pub before: (Details, Search),
    pub typed: (Details, Search),
}

/// What to go on with when the page opens: what they changed, over what is saved by now. None when nothing is left, or it
/// is somebody else's.
pub fn left_over(text: Option<&str>, who: &str, saved: &Profile) -> Option<(Details, Search)> {
    let left: Unsaved = serde_json::from_str(text?).ok()?;
    let ((details, search), (had, asked)) = (left.typed, left.before);
    (left.who == who).then(|| {
        (
            kept(&details, &had, &saved.details),
            kept(&search, &asked, &as_asked(&saved.search)),
        )
    })
}

/// What every form asks for and is still empty.
fn still_empty(details: &Details) -> Mistakes {
    let postal_code = has_postal_codes(&details.country).then_some(("postalCode", &details.postal_code));
    let needed = [
        ("firstName", &details.first_name),
        ("lastName", &details.last_name),
        ("email", &details.email),
        ("phone", &details.phone),
        ("country", &details.country),
    ];
    let needed = needed.into_iter().chain(postal_code);
    let empty = needed.filter(|(_, text)| text.is_empty());
    empty
        .map(|(field, _)| (field.to_owned(), "This is still empty.".to_owned()))
        .collect()
}

/// What to send, or what has to be put right first.
pub fn to_send(saved: &Profile, details: &Details, search: &Search, about: About) -> Result<ProfilePatch, Mistakes> {
    let mut patch = ProfilePatch::default();
    let mut wrong = Mistakes::new();
    if about != About::Search {
        let details = tidy(details.clone());
        patch.details = changes(&tidy(saved.details.clone()), &details);
        if about == About::Details || patch.details.is_some() {
            wrong = still_empty(&details);
        }
    }
    if about != About::Details {
        patch.search = changes(&as_asked(&saved.search), search);
        if search.titles.is_empty() && (about == About::Search || patch.search.is_some()) {
            wrong.insert("titles".into(), "Name at least one job title.".into());
        }
    }
    if wrong.is_empty() { Ok(patch) } else { Err(wrong) }
}

/// What the server found wrong, by the field it belongs to.
pub fn found_wrong(extra: &Extra) -> Mistakes {
    let details = mistakes_in(extra).into_iter();
    let details = details.map(|(field, words)| (field.to_owned(), words.to_owned()));
    let of_search = |(path, words): (&String, &String)| {
        let field = path.strip_prefix("search.")?.split('.').next()?;
        Some((field.to_owned(), words.clone()))
    };
    details.chain(extra.fields.iter().filter_map(of_search)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{DetailsPatch, Mail, Ready, SearchPatch, Workplace};
    use rules::details::{Permit, empty_details};
    use rules::search::empty_search;

    fn details() -> Details {
        Details {
            first_name: "Ada".into(),
            last_name: "Rossi".into(),
            phone: "+1 312 555 0142".into(),
            postal_code: "60601".into(),
            ..empty_details("ada@example.com")
        }
    }

    fn profile(details: Details, titles: &[&str]) -> Profile {
        Profile {
            details,
            resume: None,
            search: Search {
                titles: titles.iter().map(|title| (*title).to_owned()).collect(),
                ..empty_search()
            },
            mail: Mail { address: None },
            ready: Ready {
                resume: false,
                details: false,
                missing: vec![],
                to_check: false,
            },
        }
    }

    #[test]
    fn only_what_was_changed_is_sent() {
        let saved = profile(details(), &["Baker"]);
        let same = to_send(&saved, &saved.details, &as_asked(&saved.search), About::Changes);
        assert_eq!(same, Ok(ProfilePatch::default()));
        let typed = Details {
            phone: " +1 312 555 0143 ".into(),
            website: Some(String::new()),
            ..details()
        };
        let patch = to_send(&saved, &typed, &as_asked(&saved.search), About::Changes);
        let only = DetailsPatch {
            phone: Some("+1 312 555 0143".into()),
            ..DetailsPatch::default()
        };
        assert_eq!(
            patch,
            Ok(ProfilePatch {
                details: Some(only),
                search: None
            })
        );
    }

    #[test]
    fn every_field_of_both_forms_can_be_changed_and_emptied() {
        let other = Details {
            first_name: "Bea".into(),
            last_name: "Moser".into(),
            email: "bea@example.com".into(),
            phone: "+49 30 1234567".into(),
            country: "DE".into(),
            postal_code: "10999".into(),
            street: Some("Oranienstraße 25".into()),
            city: Some("Berlin".into()),
            state: Some("Berlin".into()),
            linkedin: Some("https://linkedin.com/in/bea".into()),
            github: Some("https://github.com/bea".into()),
            website: Some("https://bea.example".into()),
            work_authorizations: vec![Permit::Later.in_country("DE")],
        };
        let there = changes::<_, DetailsPatch>(&details(), &other).expect("all is changed");
        assert_eq!(json!(there), json!(other));
        let back = changes::<_, DetailsPatch>(&other, &details()).expect("all is changed back");
        assert_eq!(back.city, Some(None), "emptied, and not left out");
        let search = Search {
            titles: vec!["Baker".into()],
            places: vec!["Lyon".into()],
            remote: true,
            workplace: vec![Workplace::Remote],
            posted_within_days: 3,
            exclude: vec!["night".into()],
            ..empty_search()
        };
        let patch = changes::<_, SearchPatch>(&empty_search(), &search).expect("it is changed");
        assert_eq!((patch.remote, patch.posted_within_days), (Some(true), Some(3)));
        assert_eq!(
            (patch.visa, patch.company),
            (None, None),
            "what this form does not have"
        );
    }

    #[test]
    fn a_new_resume_fills_in_what_was_left_alone_and_nothing_that_was_typed() {
        let before = empty_details("ada@example.com");
        let typed = Details {
            first_name: "Adelaide".into(),
            ..before.clone()
        };
        let read = Details {
            linkedin: Some("https://linkedin.com/in/ada".into()),
            ..details()
        };
        let now = kept(&typed, &before, &read);
        assert_eq!((now.first_name.as_str(), now.last_name.as_str()), ("Adelaide", "Rossi"));
        assert_eq!(now.linkedin, read.linkedin);
        // What someone emptied by hand stays empty.
        let emptied = Details {
            phone: String::new(),
            ..details()
        };
        assert_eq!(kept(&emptied, &details(), &read).phone, "");
    }

    #[test]
    fn what_was_typed_and_not_saved_is_there_again_over_what_is_saved_by_now() {
        let before = profile(details(), &["Baker"]);
        let typed = Details {
            phone: "+1 312 555 0143".into(),
            ..details()
        };
        let left = Unsaved {
            who: "ada".into(),
            before: (before.details.clone(), as_asked(&before.search)),
            typed: (typed, as_asked(&before.search)),
        };
        let text = serde_json::to_string(&left).unwrap();
        // Another device saved a city and a title meanwhile.
        let mut now = before.clone();
        now.details.city = Some("Lyon".into());
        now.search.titles.push("Cook".into());
        let (details, search) = left_over(Some(&text), "ada", &now).expect("it is theirs");
        assert_eq!(
            (details.phone.as_str(), details.city.as_deref()),
            ("+1 312 555 0143", Some("Lyon"))
        );
        assert_eq!(search.titles, ["Baker", "Cook"]);
        assert!(is_touched(&now, &details, &search));
        // It was saved, and only the answer never came.
        now.details.phone = "+1 312 555 0143".into();
        let (details, search) = left_over(Some(&text), "ada", &now).expect("it is theirs");
        assert!(!is_touched(&now, &details, &search));
        assert_eq!(left_over(Some(&text), "bea", &now), None);
        assert_eq!(left_over(Some("{}"), "ada", &now), None);
        assert_eq!(left_over(None, "ada", &now), None);
    }

    #[test]
    fn setting_up_asks_for_all_of_a_step_and_the_profile_only_for_what_was_begun() {
        let nobody = profile(empty_details("ada@example.com"), &[]);
        let search = as_asked(&nobody.search);
        let missing = to_send(&nobody, &nobody.details, &search, About::Details).expect_err("it is empty");
        let fields: Vec<_> = missing.keys().map(String::as_str).collect();
        assert_eq!(fields, ["firstName", "lastName", "phone", "postalCode"]);
        assert!(
            to_send(&nobody, &nobody.details, &search, About::Search).is_err_and(|wrong| wrong.contains_key("titles"))
        );

        // The search alone, from someone who has not given their details.
        let wanted = Search {
            titles: vec!["Baker".into()],
            ..search.clone()
        };
        let patch = to_send(&nobody, &nobody.details, &wanted, About::Changes).expect("nothing else is asked for");
        assert_eq!(patch.details, None);
        // And the details alone, from someone who looks for nothing yet.
        assert!(to_send(&nobody, &details(), &search, About::Changes).is_ok_and(|patch| patch.search.is_none()));
    }

    #[test]
    fn nobody_is_asked_for_a_postal_code_where_there_are_none() {
        let mut there = details();
        there.postal_code.clear();
        assert!(still_empty(&there).contains_key("postalCode"));
        there.country = "AE".into();
        assert!(still_empty(&there).is_empty());
    }

    #[test]
    fn what_the_server_finds_wrong_lands_on_its_field() {
        let fields = [("details.phone", "Too short."), ("search.places.0", "Too long.")];
        let extra = Extra {
            fields: fields.map(|(path, words)| (path.to_owned(), words.to_owned())).into(),
            ..Extra::default()
        };
        let wrong = found_wrong(&extra);
        assert_eq!(
            (wrong["phone"].as_str(), wrong["places"].as_str()),
            ("Too short.", "Too long.")
        );
    }
}
