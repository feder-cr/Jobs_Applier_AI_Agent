use std::time::Duration;

use contract::{
    ApiError, DetailsPatch, MissingPart, PersonApi, ProfilePatch, SearchPatch, WorkAuthorization, Workplace,
};

use store::seal::Purpose;

use crate::testing::TestServer;

fn jane() -> DetailsPatch {
    DetailsPatch {
        first_name: Some("Jane".into()),
        last_name: Some("Doe".into()),
        phone: Some("+1 312 555 0123".into()),
        country: Some("US".into()),
        postal_code: Some("60616".into()),
        ..Default::default()
    }
}

fn details(details: DetailsPatch) -> ProfilePatch {
    ProfilePatch {
        details: Some(details),
        search: None,
    }
}

fn search(search: SearchPatch) -> ProfilePatch {
    ProfilePatch {
        details: None,
        search: Some(search),
    }
}

#[tokio::test]
async fn a_new_profile_is_empty_says_what_is_missing_and_starts_with_the_email_they_signed_in_with() {
    let test = TestServer::new().await;
    let profile = test
        .signed_in("jane.doe@example.com")
        .await
        .api
        .profile()
        .await
        .unwrap();
    assert_eq!((profile.details.first_name.as_str(), profile.details.city), ("", None));
    assert_eq!(profile.details.email, "jane.doe@example.com");
    assert_eq!(profile.search, rules::search::empty_search());
    assert_eq!((profile.search.posted_within_days, profile.search.pay_from), (14, 0));
    assert_eq!((profile.mail.address, profile.resume), (None, None));
    assert_eq!(profile.ready.missing, [MissingPart::Resume, MissingPart::Details]);
}

#[tokio::test]
async fn a_change_keeps_everything_it_does_not_name_and_the_details_are_sealed() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    let titles = ["Backend Engineer", "backend engineer", " "].map(Into::into).to_vec();
    let first = ProfilePatch {
        details: Some(jane()),
        search: Some(SearchPatch {
            titles: Some(titles),
            ..Default::default()
        }),
    };
    me.update_profile(first).await.unwrap();
    let second = ProfilePatch {
        details: Some(DetailsPatch {
            linkedin: Some(Some("linkedin.com/in/jane-doe-example".into())),
            street: Some(Some(" 1200 S Example Ave,  Apt 4 ".into())),
            city: Some(Some(" Chicago ".into())),
            ..Default::default()
        }),
        search: Some(SearchPatch {
            places: Some(vec!["Berlin".into()]),
            ..Default::default()
        }),
    };
    let profile = me.update_profile(second).await.unwrap();
    let known = &profile.details;
    assert_eq!(
        (known.first_name.as_str(), known.postal_code.as_str()),
        ("Jane", "60616")
    );
    assert_eq!(
        (known.street.as_deref(), known.city.as_deref()),
        (Some("1200 S Example Ave, Apt 4"), Some("Chicago"))
    );
    assert_eq!(
        known.linkedin.as_deref(),
        Some("https://linkedin.com/in/jane-doe-example")
    );
    assert_eq!(
        (profile.search.titles, profile.search.places),
        (vec!["Backend Engineer".into()], vec!["Berlin".into()])
    );
    assert!(profile.ready.details);
    let sealed: Vec<u8> = test.one("SELECT details FROM profiles").await;
    assert!(!sealed.windows(7).any(|part| part == b"Chicago"));
}

#[tokio::test]
async fn details_from_before_there_was_a_street_are_read_as_they_were() {
    let test = TestServer::new().await;
    let signed_in = test.signed_in("jane.doe@example.com").await;
    let me = signed_in.api;
    let before = me.update_profile(details(jane())).await.unwrap();
    let mut old = serde_json::to_value(&before.details).unwrap();
    assert!(old.as_object_mut().unwrap().remove("street").is_some());
    let sealed = (test.server.settings.secret).seal_json(Purpose::Details, signed_in.person.id, &old);
    let puts = sqlx::query("UPDATE profiles SET details = $1").bind(sealed);
    puts.execute(&test.server.db).await.unwrap();
    assert_eq!(me.profile().await.unwrap(), before);
}

#[tokio::test]
async fn changes_from_two_devices_at_once_are_both_kept() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    let first_name = DetailsPatch {
        first_name: Some("Jane".into()),
        ..Default::default()
    };
    let last_name = DetailsPatch {
        last_name: Some("Doe".into()),
        ..Default::default()
    };
    let remote = SearchPatch {
        remote: Some(true),
        ..Default::default()
    };
    let changed = tokio::join!(
        me.update_profile(details(first_name)),
        me.update_profile(details(last_name)),
        me.update_profile(search(remote)),
    );
    assert!(matches!(changed, (Ok(_), Ok(_), Ok(_))));
    let profile = me.profile().await.unwrap();
    let names = (profile.details.first_name.as_str(), profile.details.last_name.as_str());
    assert_eq!((names, profile.search.remote), (("Jane", "Doe"), true));

    // The second begins while the first is not done yet.
    let mut first = test.server.db.begin().await.unwrap();
    let saves = "UPDATE profiles SET search = jsonb_set(search, '{remote}', 'false')";
    sqlx::query(saves).execute(&mut first).await.unwrap();
    let second = me.update_profile(details(DetailsPatch {
        first_name: Some("Joan".into()),
        ..Default::default()
    }));
    let done = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        first.commit().await.unwrap();
    };
    let profile = tokio::join!(second, done).0.unwrap();
    assert_eq!(
        (profile.details.first_name.as_str(), profile.search.remote),
        ("Joan", false)
    );
}

#[tokio::test]
async fn remote_jobs_too_and_the_ways_of_working_never_disagree() {
    use Workplace::{Hybrid, Onsite, Remote};
    type Ways = &'static [Workplace];
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    // The terminal says only the first, and the site names each way of working.
    let steps: [(Option<bool>, Option<Ways>, bool, Ways); 11] = [
        (Some(true), None, true, &[]),
        (None, Some(&[Remote, Hybrid, Onsite]), true, &[Remote, Hybrid, Onsite]),
        (Some(true), None, true, &[Remote, Hybrid, Onsite]),
        (Some(false), None, false, &[]),
        (None, Some(&[Hybrid]), false, &[Hybrid]),
        (Some(false), None, false, &[Hybrid]),
        (Some(true), None, true, &[Hybrid, Remote]),
        (None, None, true, &[Hybrid, Remote]),
        (Some(false), None, false, &[Hybrid]),
        (Some(true), Some(&[Remote]), true, &[Remote]),
        (None, Some(&[]), false, &[]),
    ];
    for (at, (remote, workplace, then_remote, then_workplace)) in steps.into_iter().enumerate() {
        let patch = SearchPatch {
            remote,
            workplace: workplace.map(<[_]>::to_vec),
            ..Default::default()
        };
        let now = me.update_profile(search(patch)).await.unwrap().search;
        assert_eq!(
            (now.remote, now.workplace.as_slice()),
            (then_remote, then_workplace),
            "step {at}"
        );
    }
}

#[tokio::test]
async fn what_does_not_fit_is_named_field_by_field_and_nothing_is_saved() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    let permit = |country: &str, authorized| WorkAuthorization {
        country: country.into(),
        authorized,
        needs_sponsorship: false,
    };
    let patch = ProfilePatch {
        details: Some(DetailsPatch {
            first_name: Some("Jane".into()),
            email: Some("jane".into()),
            phone: Some("call me".into()),
            country: Some("XX".into()),
            linkedin: Some(Some("github.com/jane".into())),
            work_authorizations: Some(vec![permit("US", true), permit("us", false)]),
            ..Default::default()
        }),
        search: Some(SearchPatch {
            places: Some(vec!["B".into()]),
            posted_within_days: Some(90),
            ..Default::default()
        }),
    };
    let ApiError {
        status, code, extra, ..
    } = me.update_profile(patch).await.unwrap_err();
    assert_eq!((status, code.as_str()), (422, "invalid_details"));
    let wrong: Vec<_> = extra
        .fields
        .iter()
        .map(|(field, words)| (field.as_str(), words.as_str()))
        .collect();
    assert_eq!(
        wrong,
        [
            ("details.country", "Choose a country."),
            ("details.email", "This does not look like an email address."),
            ("details.linkedin", "Paste the address of your profile on linkedin.com."),
            ("details.phone", "Use digits only, like +1 312 555 0123."),
            ("details.workAuthorizations", "Name each country once."),
            ("search.places", "One of these is too short or too long."),
            ("search.postedWithinDays", "From 1 to 30 days."),
        ]
    );
    assert_eq!(me.profile().await.unwrap().details.first_name, "");
}

#[tokio::test]
async fn a_zip_code_is_checked_where_there_are_zip_codes_and_not_asked_for_where_there_are_none() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    let short = DetailsPatch {
        postal_code: Some("606".into()),
        ..jane()
    };
    assert_eq!(me.update_profile(details(short)).await.unwrap_err().status, 422);
    let place = |country: &str, postal_code: &str| DetailsPatch {
        country: Some(country.into()),
        postal_code: Some(postal_code.into()),
        ..jane()
    };
    let long = DetailsPatch {
        street: Some(Some("x".repeat(201))),
        ..jane()
    };
    let refused = me.update_profile(details(long)).await.unwrap_err();
    assert_eq!(refused.extra.fields["details.street"], "This is too long.");
    for (country, postal_code, ready) in [("DE", "10115", true), ("DE", "", false), ("AE", "", true)] {
        let now = me.update_profile(details(place(country, postal_code))).await.unwrap();
        assert_eq!(now.ready.details, ready, "{country} {postal_code}");
    }
}
