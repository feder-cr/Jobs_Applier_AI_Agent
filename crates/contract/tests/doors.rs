//! What goes through the doors beside the shapes: refusals, moments, and what a refusal says about bad input.

use chrono::DateTime;
use contract::*;
use serde_json::json;

#[test]
fn everything_past_its_limit_is_named_at_once_where_json_has_it() {
    let input = json!({ "details": { "workAuthorizations": [{ "country": "USA", "authorized": true, "needsSponsorship": false }] },
        "search": { "payFrom": -1, "excludeCompany": ["Marlin", "x"] } });
    let Misfit { fields } = read::<ProfilePatch>(input).unwrap_err();
    let names: Vec<_> = fields.keys().collect();
    assert_eq!(
        names,
        [
            "details.workAuthorizations.0.country",
            "search.excludeCompany.1",
            "search.payFrom"
        ]
    );
}

#[test]
fn a_field_of_another_kind_is_named_with_the_refusal_of_a_request() {
    let misfit = read::<JobSearch>(json!({ "title": ["Nurse", 7] })).unwrap_err();
    let error = ApiError::from(misfit);
    assert_eq!((error.status, error.code.as_str()), (400, "invalid_request"));
    assert_eq!(error.extra.fields.keys().collect::<Vec<_>>(), ["title.1"]);
}

#[test]
fn a_field_that_is_missing_is_named_where_it_should_stand() {
    let named = |misfit: Misfit| misfit.fields.into_keys().next().unwrap();
    let code = json!({ "signInId": "x", "code": "12345678", "device": "Laptop" });
    assert_eq!(named(read::<SignInVerifyInput>(code).unwrap_err()), "acceptTerms");
    let answers = json!({ "answers": [{ "questionId": "q_1" }] });
    assert_eq!(named(read::<AnswersInput>(answers).unwrap_err()), "answers.0.value");
}

#[test]
fn a_whole_number_is_one_however_a_program_writes_it() {
    let search: JobSearch = read(json!({ "limit": 10.0, "payFrom": 8e4 })).unwrap();
    assert_eq!((search.limit, search.pay_from), (Some(10), Some(80_000)));
    for other in [json!(10.5), json!(1e300), json!(9_007_199_254_740_993_i64)] {
        assert!(read::<ProfilePatch>(json!({ "search": { "postedWithinDays": other } })).is_err());
    }
    let edit: Edit = read(json!({ "fieldId": "q_1", "value": 3.0 })).unwrap();
    assert_eq!(json!(edit).to_string(), r#"{"fieldId":"q_1","value":3}"#);
    let part: Edit = read(json!({ "fieldId": "q_1", "value": 0.5 })).unwrap();
    assert_eq!(json!(part)["value"], json!(0.5));
}

#[test]
fn null_empties_a_detail_and_leaving_it_out_changes_nothing() {
    let patch: ProfilePatch = read(json!({ "details": { "city": null } })).unwrap();
    let details = patch.details.unwrap();
    assert_eq!((&details.city, &details.state), (&Some(None), &None));
    assert_eq!(json!(details), json!({ "city": null }));
}

#[test]
fn a_refusal_travels_as_its_facts_beside_its_words() {
    let extra = Extra {
        tries_left: Some(4),
        missing: vec![MissingPart::Resume],
        ..Extra::default()
    };
    let error = ApiError::new(400, "wrong_code", "This is not the code we sent.").with(extra);
    let body = json!({ "triesLeft": 4, "missing": ["resume"], "code": "wrong_code", "message": "This is not the code we sent." });
    assert_eq!(error.body(), body);
    assert_eq!(ApiError::from_body(400, &body), Some(error));
    assert_eq!(ApiError::from_body(502, &json!("<html>")), None);
    // A newer site may say more than this program knows.
    let newer = json!({ "code": "x", "message": "Later.", "triesLeft": "many" });
    assert_eq!(
        ApiError::from_body(400, &newer),
        Some(ApiError::new(400, "x", "Later."))
    );
}

#[test]
fn a_problem_says_whether_it_is_in_the_form_or_in_the_resume() {
    let problems: Vec<Problem> = [Place::FieldId("q_1".into()), Place::Path("work.0.name".into())]
        .map(|at| Problem {
            at,
            message: "Look again.".into(),
        })
        .into();
    let wire =
        json!([{ "fieldId": "q_1", "message": "Look again." }, { "path": "work.0.name", "message": "Look again." }]);
    assert_eq!(json!(problems), wire);
    assert_eq!(serde_json::from_value::<Vec<Problem>>(wire).unwrap(), problems);
}

#[test]
fn a_moment_is_written_as_javascript_does_and_kept_as_it_came() {
    let at = DateTime::from_timestamp_millis(1_787_563_800_000).unwrap();
    assert_eq!(Time::from(at).as_str(), "2026-08-24T09:30:00.000Z");
    let foreign = Time::new("2026-08-24T11:30:00+02:00");
    assert_eq!(foreign.utc(), Some(at));
    assert_eq!(json!(foreign), json!("2026-08-24T11:30:00+02:00"));
    assert_eq!(foreign.to_string(), foreign.as_str());
    assert_eq!(Time::new("soon").utc(), None);
}

#[test]
fn a_key_does_not_show_itself() {
    let signed_in = SignedIn {
        api_key: ApiKey::new("ahk_secret"),
        key_id: "key_1".into(),
        email: "jane@example.com".into(),
        created: true,
    };
    assert!(!format!("{signed_in:?}").contains("secret"));
    assert_eq!(json!(signed_in)["apiKey"], "ahk_secret");
    assert_eq!(signed_in.api_key.secret(), "ahk_secret");
}

#[test]
fn a_typed_line_is_held_without_its_blanks_and_within_its_length() {
    let title: Typed<2, 5> = Typed::new("  Chef\u{feff}").unwrap();
    assert_eq!(
        (title.len(), &*title, title.clone().into_string()),
        (4, "Chef", "Chef".to_owned())
    );
    assert_eq!([" C ", "Doctor"].map(Typed::<2, 5>::new), [None, None]);
}
