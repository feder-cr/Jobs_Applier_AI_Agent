use contract::{
    ApplicationsLeft, File, Is, PersonApi, PublicApi, Reply, SignInId, SignInVerifyInput, SignedIn, Typed, Visitor,
};
use futures_util::future::join_all;
use rules::offer::TERMS_VERSION;
use serde_json::json;
use store::PersonId;
use store::testing::heard;
use uuid::Uuid;

use crate::people::{Scope, find_key};
use crate::testing::{Sent, TestServer, pdf_saying};

const HERE: &str = "203.0.113.7";

struct Started {
    id: SignInId,
    code: String,
}

fn from(ip: &str) -> Visitor {
    Visitor {
        ip: ip.into(),
        country: None,
    }
}

/// Eight digits that are not these.
fn wrong(code: &str, by: u32) -> String {
    let code: u32 = code.parse().unwrap();
    format!("{:08}", (code + by) % 100_000_000)
}

/// "in", or the code of the refusal.
fn said<T>(attempt: Reply<T>) -> String {
    attempt.map_or_else(|refusal| refusal.code, |_| "in".into())
}

impl TestServer {
    async fn start_from(&self, ip: &str, email: &str) -> Reply<Started> {
        let started = self.server.start_sign_in(email, &from(ip)).await?;
        let subject = self.outbox.sent().pop().expect("an email went out").subject;
        Ok(Started {
            id: started.sign_in_id,
            code: subject[..8].into(),
        })
    }

    async fn start(&self, email: &str) -> Reply<Started> {
        self.start_from(HERE, email).await
    }

    async fn verify_from(&self, ip: &str, id: &SignInId, code: &str, device: &str) -> Reply<SignedIn> {
        let input = SignInVerifyInput {
            sign_in_id: id.clone(),
            code: Typed::new(code).unwrap(),
            accept_terms: Is,
            device: Typed::new(device).unwrap(),
        };
        self.server.verify_sign_in(input, &from(ip)).await
    }

    async fn verify(&self, id: &SignInId, code: &str) -> Reply<SignedIn> {
        self.verify_from(HERE, id, code, "AIHawk website").await
    }

    async fn sign_in(&self, email: &str) -> Reply<SignedIn> {
        let Started { id, code } = self.start(email).await?;
        self.verify(&id, &code).await
    }

    /// Someone new from there: "in", or why not.
    async fn arrive(&self, ip: &str, email: &str) -> String {
        self.run("DELETE FROM rate_limits WHERE key LIKE 'sign_in%'").await;
        let Started { id, code } = self.start_from(ip, email).await.unwrap();
        said(self.verify_from(ip, &id, &code, "A test").await)
    }

    async fn mailboxes(&self) -> Vec<(String, String)> {
        let people = sqlx::query_as("SELECT mailbox, email FROM people ORDER BY created_at");
        people.fetch_all(&self.server.db).await.unwrap()
    }
}

#[tokio::test]
async fn a_code_goes_to_the_address_and_typing_it_makes_a_person() {
    let test = TestServer::new().await;
    let visitor = from(HERE);
    let started = test
        .server
        .start_sign_in(" Jane.Doe@example.com", &visitor)
        .await
        .unwrap();
    assert_eq!(
        (started.sent_to.as_str(), started.expires_in_seconds),
        ("jane.doe@example.com", 600)
    );
    let [Sent { to, subject, text, key }] = &test.outbox.sent()[..] else {
        panic!("one email");
    };
    let code = &subject[..8];
    assert_eq!(
        (to.as_str(), subject.as_str()),
        ("jane.doe@example.com", &*format!("{code} is your AIHawk code"))
    );
    assert_eq!(
        *text,
        format!(
            "{code} is your code to sign in to AIHawk. It works for 10 minutes.\n\nIf you did not ask for it, ignore \
             this email."
        )
    );
    assert!(!key.is_empty());
    let kept: Vec<u8> = test.one("SELECT code FROM sign_ins").await;
    let known = format!("{}:{code}", started.sign_in_id);
    assert_eq!(kept, test.server.settings.secret.sign_in_hash(&known));

    let typed = format!(" {} {}", &code[..3], &code[3..]);
    let signed_in = test.verify(&started.sign_in_id, &typed).await.unwrap();
    assert_eq!(
        (signed_in.email.as_str(), signed_in.created),
        ("jane.doe@example.com", true)
    );
    let (id, mailbox, spent, terms): (PersonId, String, i32, String) =
        sqlx::query_as("SELECT id, mailbox, spent, terms_version FROM people")
            .fetch_one(&test.server.db)
            .await
            .unwrap();
    assert_eq!(
        (mailbox.as_str(), spent, terms.as_str()),
        ("jane.doe@example.com", 0, TERMS_VERSION)
    );
    let found = find_key(&test.server, &signed_in.api_key, Scope::Person).await.unwrap();
    assert_eq!(found.unwrap().id, id);
    let log = format!("{:?}", heard());
    assert!(
        log.contains("signed_in") && !log.contains("jane.doe") && !log.contains(code),
        "{log}"
    );
}

#[tokio::test]
async fn someone_new_begins_with_the_country_they_are_in_and_keeps_the_one_they_choose() {
    let test = TestServer::new().await;
    let sign_in_from = async |country: Option<&str>, email: &str| {
        let Started { id, code } = test.start(email).await.unwrap();
        let input = SignInVerifyInput {
            sign_in_id: id,
            code: Typed::new(&code).unwrap(),
            accept_terms: Is,
            device: Typed::new("AIHawk website").unwrap(),
        };
        let visitor = Visitor {
            country: country.map(Into::into),
            ..from(HERE)
        };
        let signed_in = test.server.verify_sign_in(input, &visitor).await.unwrap();
        let me = test.server.signed_in(&signed_in.api_key).await.unwrap().unwrap();
        me.profile().await.unwrap().details
    };
    let jane = sign_in_from(Some("DE"), "jane.doe@example.com").await;
    assert_eq!(
        (jane.country.as_str(), jane.email.as_str()),
        ("DE", "jane.doe@example.com")
    );
    assert_eq!(sign_in_from(Some("FR"), "jane.doe@example.com").await.country, "DE");
    // What is no country is not taken for one.
    for (at, unknown) in [Some("XX"), Some("T1"), None].into_iter().enumerate() {
        assert_eq!(
            sign_in_from(unknown, &format!("john{at}@example.com")).await.country,
            "US"
        );
    }
}

#[tokio::test]
async fn the_country_on_the_resume_takes_the_place_of_the_one_they_signed_up_from_until_they_say_it_themselves() {
    let test = TestServer::new().await;
    let new_from = async |country: Option<&str>, email: &str| {
        let Started { id, code } = test.start(email).await.unwrap();
        let input = SignInVerifyInput {
            sign_in_id: id,
            code: Typed::new(&code).unwrap(),
            accept_terms: Is,
            device: Typed::new("AIHawk website").unwrap(),
        };
        let visitor = Visitor {
            country: country.map(Into::into),
            ..from(HERE)
        };
        let signed_in = test.server.verify_sign_in(input, &visitor).await.unwrap();
        test.server.signed_in(&signed_in.api_key).await.unwrap().unwrap()
    };
    let country_of = async |me: &dyn PersonApi| me.profile().await.unwrap().details.country;
    let resume_from = |place: &str| File {
        bytes: pdf_saying(&[
            "Jane Doe",
            &format!("{place} | jane.doe@example.com"),
            "Experience",
            "Baker, Paper Lantern, Jan 2021 - Present",
            "- Baked four hundred loaves of bread before six in the morning, every day of the week, all year.",
        ]),
        file_name: "baker.pdf".into(),
    };
    let says = |patch: serde_json::Value| contract::read(patch).unwrap();
    // From a hotel in the United States, and from where nobody knows.
    for (network, email) in [(Some("US"), "jane.doe@example.com"), (None, "john.roe@example.com")] {
        let me = new_from(network, email).await;
        // The search is not where they live, and neither is a phone.
        for said in [
            json!({ "search": { "titles": ["Baker"] } }),
            json!({ "details": { "phone": "+1 312 555 0123" } }),
        ] {
            me.update_profile(says(said)).await.unwrap();
        }
        for (place, country) in [
            ("Berlin, Germany", "DE"),
            ("Recife, PE, Brazil", "BR"),
            ("Lyon, France", "FR"),
            ("Unterdorf", "FR"),
        ] {
            me.put_resume(resume_from(place)).await.unwrap();
            assert_eq!(country_of(&*me).await, country, "{place}");
        }
        // They leave it as it is where they are asked for all of it, and that says it too. So does its name.
        let same = match network {
            Some(_) => json!({ "firstName": "Jane", "lastName": "Doe", "postalCode": "69003" }),
            None => json!({ "country": "FR" }),
        };
        me.update_profile(says(json!({ "details": same }))).await.unwrap();
        me.put_resume(resume_from("Berlin, Germany")).await.unwrap();
        assert_eq!(country_of(&*me).await, "FR");
    }
}

#[tokio::test]
async fn coming_back_is_the_same_person_and_the_first_device_stays_signed_in() {
    let test = TestServer::new().await;
    let first = test.sign_in("jane.doe@example.com").await.unwrap();
    let Started { id, code } = test.start("jane.doe@example.com").await.unwrap();
    let second = test.verify_from(HERE, &id, &code, "AIHawk terminal").await.unwrap();
    assert!(!second.created);
    assert_eq!(test.mailboxes().await.len(), 1);
    let me = test.server.signed_in(&first.api_key).await.unwrap().unwrap();
    let devices: Vec<_> = me.keys().await.unwrap().into_iter().map(|key| key.device).collect();
    assert_eq!(devices, ["AIHawk terminal", "AIHawk website"]);
}

#[tokio::test]
async fn a_code_works_once_also_when_it_is_typed_many_times_at_the_same_moment() {
    let test = TestServer::new().await;
    for round in 1..=5_i64 {
        let Started { id, code } = test.start("jane.doe@example.com").await.unwrap();
        let mut all: Vec<_> = join_all((0..5).map(|_| test.verify(&id, &code)))
            .await
            .into_iter()
            .map(said)
            .collect();
        all.sort();
        assert_eq!(
            all,
            ["code_expired", "code_expired", "code_expired", "code_expired", "in"]
        );
        assert_eq!(said(test.verify(&id, &code).await), "code_expired");
        assert_eq!(test.one::<i64>("SELECT count(*) FROM device_keys").await, round);
    }
}

#[tokio::test]
async fn guesses_that_come_at_once_get_five_tries_in_all_and_then_not_even_the_right_code_works() {
    let test = TestServer::new().await;
    let Started { id, code } = test.start("jane.doe@example.com").await.unwrap();
    let guesses = (1..=20).map(|by| {
        let (test, id, code) = (&test, &id, wrong(&code, by));
        async move { test.verify(id, &code).await.unwrap_err() }
    });
    let refusals = join_all(guesses).await;
    let mut left: Vec<_> = refusals.iter().filter_map(|refusal| refusal.extra.tries_left).collect();
    left.sort_unstable();
    assert_eq!(left, [1, 2, 3, 4], "after the fifth there is nothing left to try");
    assert_eq!(
        refusals.iter().filter(|refusal| refusal.code == "code_expired").count(),
        16
    );
    assert_eq!(test.one::<i32>("SELECT tries FROM sign_ins").await, 5);
    assert_eq!(said(test.verify(&id, &code).await), "code_expired");
}

#[tokio::test]
async fn a_code_is_over_after_ten_minutes_and_opens_only_the_sign_in_it_was_sent_for() {
    let test = TestServer::new().await;
    let one = test.start("jane.doe@example.com").await.unwrap();
    let other = test.start("john.roe@example.com").await.unwrap();
    if one.code != other.code {
        assert_eq!(said(test.verify(&one.id, &other.code).await), "wrong_code");
    }
    let minutes = "SELECT round(extract(epoch FROM max(expires_at) - now()) / 60)::int FROM sign_ins";
    assert_eq!(test.one::<i32>(minutes).await, 10);
    test.run("UPDATE sign_ins SET expires_at = now()").await;
    assert_eq!(said(test.verify(&one.id, &one.code).await), "code_expired");
    for made_up in ["made-up".to_owned(), Uuid::new_v4().to_string()] {
        assert_eq!(said(test.verify(&made_up.into(), "12345678").await), "code_expired");
    }
}

#[tokio::test]
async fn one_mailbox_is_one_person_however_it_is_written() {
    let test = TestServer::new().await;
    test.sign_in("j.doe+x@gmail.com").await.unwrap();
    let again = test.sign_in("jdoe@gmail.com").await.unwrap();
    assert_eq!((again.created, again.email.as_str()), (false, "jdoe@gmail.com"));
    test.sign_in("me+1@outlook.com").await.unwrap();
    assert!(!test.sign_in("me+2@outlook.com").await.unwrap().created);
    let mailboxes = [
        ("jdoe@gmail.com", "jdoe@gmail.com"),
        ("me@outlook.com", "me+2@outlook.com"),
    ];
    let mailboxes = mailboxes.map(|(mailbox, email)| (mailbox.to_owned(), email.to_owned()));
    assert_eq!(test.mailboxes().await, mailboxes);
}

#[tokio::test]
async fn an_address_that_would_reach_a_mailbox_under_another_name_is_refused() {
    let test = TestServer::new().await;
    for email in [
        "x<jdoe@gmail.com>",
        "jdoe@gmail.com,example.com",
        "jdoe@ｇmail.com",
        "jdoe",
        "jdoe@gmail.com.",
        ".jdoe@gmail.com",
    ] {
        assert_eq!(said(test.start(email).await), "invalid_email", "{email}");
    }
    assert!(test.outbox.sent().is_empty());
}

#[tokio::test]
async fn a_stranger_who_asks_for_codes_leaves_some_for_the_owner_and_nobody_gets_more_than_ten_an_hour() {
    let test = TestServer::new().await;
    // Another part of the same network is the same stranger.
    for count in 0..5 {
        let there = format!("2001:db8:0:{count}::/64");
        test.start_from(&there, "jdoe@gmail.com").await.unwrap();
    }
    let refusal = test
        .start_from("2001:db8:0:9::/64", "j.doe+x@gmail.com")
        .await
        .err()
        .unwrap();
    assert_eq!((refusal.status, refusal.code.as_str()), (429, "too_many_codes"));
    assert_eq!(
        refusal.message,
        "Too many codes were sent to this email. Try again in 60 minutes."
    );
    assert!(test.sign_in("jdoe@gmail.com").await.unwrap().created);
    for count in 0..4 {
        let there = format!("203.0.113.{}", 100 + count);
        test.start_from(&there, "jdoe@gmail.com").await.unwrap();
    }
    assert_eq!(test.outbox.sent().len(), 10);
    assert_eq!(
        said(test.start_from("203.0.113.200", "jdoe@gmail.com").await),
        "too_many_codes"
    );
    test.start_from("203.0.113.200", "john.roe@example.com").await.unwrap();
}

#[tokio::test]
async fn one_visitor_can_ask_for_20_codes_an_hour_and_bring_ten_new_people_a_day() {
    let test = TestServer::new().await;
    for count in 0..10 {
        test.sign_in(&format!("p{count}@gmail.com")).await.unwrap();
    }
    let Started { id, code } = test.start("p10@gmail.com").await.unwrap();
    assert_eq!(said(test.verify(&id, &code).await), "sign_up_limit");
    assert!(!test.sign_in("p0@gmail.com").await.unwrap().created);
    for count in 0..8 {
        test.start(&format!("q{count}@gmail.com")).await.unwrap();
    }
    assert_eq!(said(test.start("q8@gmail.com").await), "rate_limited");
    test.start_from("203.0.113.8", "q8@gmail.com").await.unwrap();
    assert_eq!(test.mailboxes().await.len(), 10);
}

#[tokio::test]
async fn one_network_brings_30_new_people_a_day_however_many_addresses_it_has() {
    let test = TestServer::new().await;
    for at in 0..30 {
        let (there, email) = (format!("2001:db8:0:{at}::/64"), format!("p{at}@gmail.com"));
        assert_eq!(test.arrive(&there, &email).await, "in", "{at}");
    }
    assert_eq!(
        test.arrive("2001:db8:0:99::/64", "p30@gmail.com").await,
        "sign_up_limit"
    );
    assert_eq!(test.arrive("2001:db8:1:0::/64", "p30@gmail.com").await, "in");
}

#[tokio::test]
async fn one_domain_brings_20_new_people_a_day_unless_everyone_has_theirs_there() {
    let test = TestServer::new().await;
    for at in 0..20 {
        let (there, email) = (format!("203.0.113.{at}"), format!("p{at}@example.com"));
        assert_eq!(test.arrive(&there, &email).await, "in", "{at}");
    }
    assert_eq!(test.arrive("203.0.113.30", "p20@example.com").await, "sign_up_limit");
    assert_eq!(test.arrive("203.0.113.30", "p0@example.com").await, "in", "here before");
    for at in 0..21 {
        let (there, email) = (format!("203.0.113.{at}"), format!("p{at}@yahoo.co.uk"));
        assert_eq!(test.arrive(&there, &email).await, "in", "{at}");
    }
}

#[tokio::test]
async fn so_many_codes_in_an_hour_go_out_in_all() {
    let test = TestServer::new().await;
    test.run("INSERT INTO rate_limits VALUES ('code_to_anyone:everyone', 999, now() + interval '20 minutes')")
        .await;
    test.start("jane.doe@example.com").await.unwrap();
    let refusal = test.start("john.roe@example.com").await.err().unwrap();
    assert_eq!(refusal.status, 429);
    assert_eq!(
        refusal.message,
        "Too many people are signing in right now. Try again in 20 minutes."
    );
}

#[tokio::test]
async fn a_day_has_room_for_500_new_people_and_for_everyone_who_has_been_here_before() {
    let test = TestServer::new().await;
    test.sign_in("jane.doe@example.com").await.unwrap();
    test.run(
        "INSERT INTO people (email, mailbox, terms_version) SELECT n, n, 'test' FROM generate_series(1, 499) AS n",
    )
    .await;
    heard();
    let Started { id, code } = test.start("john.roe@example.com").await.unwrap();
    let refusal = test.verify(&id, &code).await.err().unwrap();
    assert_eq!((refusal.status, refusal.code.as_str()), (429, "sign_up_limit"));
    assert_eq!(refusal.message, "Too many people signed up today. Try again tomorrow.");
    assert_eq!(heard()[0]["event"], "MANY_NEW_PEOPLE");
    assert!(!test.sign_in("jane.doe@example.com").await.unwrap().created);
    test.run("UPDATE people SET created_at = now() - interval '25 hours'")
        .await;
    assert!(test.verify(&id, &code).await.unwrap().created);
}

#[tokio::test]
async fn deleting_the_data_and_signing_in_again_gives_no_new_free_applications() {
    let test = TestServer::new().await;
    let first = test.sign_in("jane.doe@example.com").await.unwrap();
    test.run("UPDATE people SET spent = 25").await;
    let me = test.server.signed_in(&first.api_key).await.unwrap().unwrap();
    me.delete_data().await.unwrap();
    let again = test.sign_in("Jane.Doe@example.com").await.unwrap();
    assert!(!again.created);
    let me = test.server.signed_in(&again.api_key).await.unwrap().unwrap();
    let none = ApplicationsLeft {
        free: 0,
        paid: 0,
        total: 0,
    };
    assert_eq!(me.account().await.unwrap().applications_left, none);
}

#[tokio::test]
async fn an_email_that_does_not_go_out_is_tried_once_more_and_then_the_person_hears_it() {
    let test = TestServer::new().await;
    let email = "jane.doe@example.com";
    test.outbox.refuse(1, 500);
    test.start(email).await.unwrap();
    assert_eq!(test.outbox.sent().len(), 1);
    // One that is refused is not tried again.
    for (times, status) in [(2, 502), (1, 422)] {
        test.outbox.refuse(times, status);
        let refusal = test.start(email).await.err().unwrap();
        assert_eq!((refusal.status, refusal.code.as_str()), (503, "send_failed"));
        assert_eq!(
            refusal.message,
            "The email with your code did not go out. Try again in a minute."
        );
    }
    assert_eq!(test.outbox.sent().len(), 1);
    // The email company takes only so many in a second.
    test.outbox.refuse(1, 429);
    test.start(email).await.unwrap();
    assert_eq!(test.outbox.sent().len(), 2);
}

#[tokio::test]
async fn a_code_that_was_never_sent_is_not_counted() {
    let test = TestServer::new().await;
    for _ in 0..12 {
        test.outbox.refuse(1, 422);
        assert_eq!(said(test.start("jane.doe@example.com").await), "send_failed");
    }
    for _ in 0..5 {
        test.start("jane.doe@example.com").await.unwrap();
    }
    assert_eq!(said(test.start("jane.doe@example.com").await), "too_many_codes");
    assert_eq!(test.outbox.sent().len(), 5);
}

#[tokio::test]
async fn without_a_key_for_email_a_site_in_production_says_no_and_one_at_home_goes_on() {
    let visitor = from(HERE);
    for (production, goes_on) in [(false, true), (true, false)] {
        let test = TestServer::with(|settings| {
            settings.email.key = None;
            settings.production = production;
        });
        let test = test.await;
        let started = test.server.start_sign_in("jane.doe@example.com", &visitor).await;
        assert_eq!(started.is_ok(), goes_on);
        assert_eq!(
            started.map_err(|refusal| refusal.status).err(),
            production.then_some(503)
        );
        let logged = heard();
        let says_why = logged
            .iter()
            .any(|line| line["event"] == "EMAIL_API_KEY_OR_EMAIL_FROM_IS_MISSING");
        assert_eq!(says_why, production, "{logged:?}");
        assert!(test.outbox.sent().is_empty());
    }
}
