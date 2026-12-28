use super::*;
use crate::site::Site;
use serde_json::json;

/// What is on the site, with these changes to the details.
fn details(changes: &Value) -> Details {
    let mut details = Site::new().state().details.clone();
    for (name, value) in changes.as_object().unwrap() {
        details[name] = value.clone();
    }
    contract::read(details).unwrap()
}

fn jane() -> Details {
    details(&json!({}))
}

fn nobody() -> Details {
    details(&json!({ "country": "", "workAuthorizations": [] }))
}

/// What the site is told of these lines.
fn told(given: &[(&'static str, &str)], details: &Details) -> Value {
    json!(read(&lined(given), details).unwrap())
}

fn problems(given: &[(&'static str, &str)], details: &Details) -> Vec<Line> {
    read(&lined(given), details).unwrap_err()
}

fn lined(given: &[(&'static str, &str)]) -> Vec<Line> {
    given.iter().map(|(name, value)| (*name, (*value).to_owned())).collect()
}

fn shown(details: &Details, line: &str) -> String {
    let lines = details_lines(details);
    lines.into_iter().find(|(name, _)| *name == line).unwrap().1
}

#[test]
fn a_right_to_work_is_shown_for_the_country_of_the_person_and_never_guessed_from_it() {
    let (jane, nobody) = (jane(), nobody());
    assert_eq!(
        [shown(&jane, "country"), shown(&jane, "authorized")],
        ["United States", "yes"]
    );
    assert_eq!(shown(&jane, "needsSponsorship"), "no");
    let in_germany = details(&json!({ "country": "DE", "workAuthorizations": [] }));
    assert_eq!(
        [shown(&in_germany, "country"), shown(&in_germany, "authorized")],
        ["Germany", ""]
    );
    assert_eq!(shown(&nobody, "country"), "");
}

#[test]
fn lines_left_as_they_were_tell_the_site_the_same() {
    let site = Site::new();
    let mut profile = site.state().profile();
    profile["search"]["places"] = json!(["Austin, TX", "Berlin, Germany"]);
    profile["search"]["exclude"] = json!(["senior", "lead"]);
    let profile: Profile = contract::read(profile).unwrap();
    let told = json!(read(&lines(&profile), &profile.details).unwrap());
    assert_eq!(told["details"], json!(profile.details));
    for name in ["titles", "places", "exclude", "remote", "postedWithinDays"] {
        assert_eq!(told["search"][name], json!(profile.search)[name], "{name}");
    }
}

#[test]
fn one_line_changed_alone_tells_only_that_line() {
    let jane = jane();
    assert_eq!(
        told(&[("phone", " +1 312 555 0199 ")], &jane),
        json!({ "details": { "phone": "+1 312 555 0199" } })
    );
    let linkedin = json!({ "details": { "linkedin": "https://linkedin.com/in/jane" } });
    assert_eq!(told(&[("linkedin", "linkedin.com/in/jane")], &jane), linkedin);
    assert_eq!(told(&[("city", "")], &jane), json!({ "details": { "city": null } }));
    let street = told(&[("street", "1200 S Example Ave, Apt 4")], &jane);
    assert_eq!(street, json!({ "details": { "street": "1200 S Example Ave, Apt 4" } }));
    assert_eq!(
        told(&[("titles", "Nurse"), ("titles", "Doctor")], &jane),
        json!({ "search": { "titles": ["Doctor"] } })
    );
}

#[test]
fn the_right_to_work_is_of_the_country_of_the_form_and_the_other_countries_stay() {
    let jane = jane();
    let given = [
        ("country", "Germany"),
        ("authorized", "yes"),
        ("needsSponsorship", "no"),
    ];
    let details = &told(&given, &jane)["details"];
    let right = |country, needs| json!({ "country": country, "authorized": true, "needsSponsorship": needs });
    assert_eq!(details["country"], "DE");
    assert_eq!(
        details["workAuthorizations"],
        json!([right("DE", false), right("US", false)])
    );
    // One of the two alone is enough where the other is known, and not where it is not.
    let one = told(&[("needsSponsorship", "yes")], &jane);
    assert_eq!(one["details"]["workAuthorizations"], json!([right("US", true)]));
    let words = "Companies ask for both answers.";
    assert_eq!(
        problems(&[("authorized", "yes")], &nobody()),
        lined(&[("needsSponsorship", words)])
    );
}

#[test]
fn what_cannot_be_read_is_said_by_its_line() {
    let many = "abcdefghi".split("").collect::<Vec<_>>().join(",");
    for (line, typed, words) in [
        (
            "country",
            "Atlantis",
            "Type a country, like Germany, or its two letters.",
        ),
        ("authorized", "maybe", "Answer yes or no."),
        ("titles", " , ", "Type at least one job title."),
        ("titles", &many, "Up to 8."),
        (
            "postedWithinDays",
            "sixty",
            "Type a whole number of days, from 1 to 30.",
        ),
        ("postedWithinDays", "31", "Type a whole number of days, from 1 to 30."),
    ] {
        assert_eq!(problems(&[(line, typed)], &jane()), lined(&[(line, words)]), "{typed}");
    }
}

#[test]
fn a_search_is_read_as_it_is_typed() {
    let given = [
        ("titles", "Data Engineer, , Analyst,Data Engineer"),
        ("places", "Austin, TX; Berlin;"),
        ("remote", "no"),
        ("exclude", ""),
        ("postedWithinDays", "7"),
    ];
    let search = json!({
        "titles": ["Data Engineer", "Analyst"], "places": ["Austin, TX", "Berlin"], "remote": false, "exclude": [],
        "postedWithinDays": 7,
    });
    assert_eq!(told(&given, &jane()), json!({ "search": search }));
}

#[test]
fn the_problems_the_site_found_land_on_their_lines() {
    let lines = details_lines(&jane());
    let fields = json!({
        "details.postalCode": "Not a postal code.", "details.workAuthorizations.0.country": "Not a country.",
        "details.shoeSize": "Too large.",
    });
    let said = [("postalCode", "Not a postal code."), ("country", "Not a country.")];
    assert_eq!(by_line(fields.as_object().unwrap(), &lines), said);
}
