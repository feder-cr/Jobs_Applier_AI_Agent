use std::collections::BTreeSet;

use chrono::{SecondsFormat, TimeDelta, Utc};
use contract::{
    Deleted, DetailsPatch, MessagePage, MissingPart, Pack, PageInput, PersonApi, ProfilePatch, PublicApi, Ready,
};
use store::PersonId;
use store::testing::heard;
use tokio::sync::oneshot;
use uuid::Uuid;

use super::*;
use crate::service::twin::{Call, Mishap, refusal};
use crate::testing::{SignedIn, TestServer};
use crate::{Error, Result};

const TABLES: [&str; 9] = [
    "applications",
    "inbox_messages",
    "profiles",
    "resume_versions",
    "resume_drafts",
    "resume_facts",
    "job_scores",
    "link_codes",
    "device_keys",
];

impl TestServer {
    /// Someone who has an address, because they applied once.
    async fn written_to(&self, email: &str) -> SignedIn {
        let someone = self.with_a_profile(email).await;
        self.address(&someone).await.unwrap();
        someone
    }

    async fn with_a_profile(&self, email: &str) -> SignedIn {
        let someone = self.signed_in(email).await;
        self.begin(&someone).await;
        someone
    }

    /// They say who they are, the first time or again.
    async fn begin(&self, someone: &SignedIn) {
        let name = DetailsPatch {
            first_name: Some("Jane".into()),
            ..Default::default()
        };
        let patch = ProfilePatch {
            details: Some(name),
            search: None,
        };
        someone.api.update_profile(patch).await.unwrap();
    }

    async fn address(&self, of: &SignedIn) -> Result<String> {
        let profile = of.api.profile().await.unwrap();
        address_for(&self.server, &of.person, &profile).await
    }

    /// What the schedule does each minute.
    async fn minute(&self) {
        fetch_new(&self.server).await;
        tell_people(&self.server).await.unwrap();
    }

    async fn half_an_hour_later(&self) {
        self.run("UPDATE people SET told_at = told_at - interval '30 minutes'")
            .await;
    }

    async fn cursor(&self) -> Option<String> {
        self.one("SELECT mail_cursor FROM service_state").await
    }

    /// The mail was read so often.
    async fn mail_read(&self, times: usize) {
        while self.twin.mail().read_from().len() < times {
            tokio::task::yield_now().await;
        }
    }

    /// Something of theirs in every table.
    async fn has_everything(&self, id: PersonId) {
        for sql in [
            "INSERT INTO resume_versions (person_id, file_name, bytes, sha256, pdf) VALUES ($1, 'cv.pdf', 1, '', '')",
            "UPDATE profiles SET resume_version_id = (SELECT id FROM resume_versions WHERE person_id = $1)
             WHERE person_id = $1",
            "INSERT INTO applications (person_id, request_id, job_key, review, request, state, resume_version_id)
             SELECT person_id, gen_random_uuid(), 'id:job_austin', true, '', 'refused', id FROM resume_versions
             WHERE person_id = $1",
            "UPDATE people SET spent = 1 WHERE id = $1",
            "INSERT INTO inbox_messages VALUES ($1, 'a letter', now(), '', false)",
            "INSERT INTO resume_drafts (person_id, document, look) VALUES ($1, '', '{}')",
            "INSERT INTO resume_facts (person_id, resume_version_id, content)
             SELECT person_id, id, '' FROM resume_versions WHERE person_id = $1",
            "INSERT INTO job_scores (person_id, listing_id, content) VALUES ($1, 'job_austin', '')",
            "INSERT INTO link_codes (secret, code, device, person_id)
             VALUES (convert_to($1::text, 'UTF8'), $1::text, 'A computer', $1)",
            "INSERT INTO purchases (person_id, applications, amount_cents, status) VALUES ($1, 100, 600, 'paid')",
        ] {
            sqlx::query(sql).bind(id).execute(&self.server.db).await.unwrap();
        }
    }

    /// How many rows of theirs are in each of the tables.
    async fn stored(&self, id: PersonId) -> [i64; TABLES.len()] {
        let mut counts = [0; TABLES.len()];
        for (count, table) in counts.iter_mut().zip(TABLES) {
            let sql = sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table} WHERE person_id = $1"));
            *count = sqlx::query_scalar(sql)
                .bind(id)
                .fetch_one(&self.server.db)
                .await
                .unwrap();
        }
        counts
    }

    /// What the schedule does once it is time to ask again.
    async fn ask_again(&self) {
        self.run("UPDATE people SET delete_due_at = now() WHERE delete_due_at IS NOT NULL")
            .await;
        finish_deletions(&self.server).await.unwrap();
    }
}

/// Only the account's keys are left.
const ERASED: [i64; TABLES.len()] = [0, 0, 0, 0, 0, 0, 0, 0, 1];

async fn open(who: &SignedIn, limit: i64) -> MessagePage {
    let page = PageInput {
        limit: Some(limit),
        cursor: None,
    };
    who.api.inbox(page).await.unwrap()
}

fn subjects(page: &MessagePage) -> Vec<&str> {
    page.messages
        .iter()
        .filter_map(|message| message.subject.as_deref())
        .collect()
}

fn slow() -> (oneshot::Sender<()>, Mishap) {
    let (answer, until) = oneshot::channel();
    (answer, Mishap::Slow(until))
}

#[tokio::test]
async fn an_account_says_what_is_left_what_it_costs_and_what_is_missing() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let account = jane.api.account().await.unwrap();
    assert_eq!(
        (account.email.as_str(), account.price_cents, account.packs_on_sale),
        ("jane.doe@example.com", 6, false)
    );
    let left = |of: &contract::Account| {
        (
            of.applications_left.free,
            of.applications_left.paid,
            of.applications_left.total,
        )
    };
    assert_eq!((left(&account), account.has_bought), ((25, 0, 25), false));
    let pack = |applications, amount_cents| Pack {
        applications,
        amount_cents,
    };
    assert_eq!(account.packs, [pack(100, 600), pack(250, 1500), pack(1000, 6000)]);
    let missing = Ready {
        resume: false,
        details: false,
        missing: vec![MissingPart::Resume, MissingPart::Details],
        to_check: false,
    };
    assert_eq!(account.ready, missing);

    test.run("INSERT INTO purchases (person_id, applications, amount_cents) SELECT id, 100, 600 FROM people")
        .await;
    let account = jane.api.account().await.unwrap();
    assert_eq!((left(&account), account.has_bought), ((25, 0, 25), false));
    test.run(
        "INSERT INTO purchases (person_id, applications, amount_cents, status, refunded, taken_back)
         SELECT id, 100, 600, status, back, back FROM people, (VALUES ('paid', 0), ('refunded', 40)) AS of (status, back)",
    )
    .await;
    test.run("UPDATE people SET spent = 30").await;
    let account = jane.api.account().await.unwrap();
    assert_eq!((left(&account), account.has_bought), ((0, 155, 155), true));
}

#[tokio::test]
async fn the_inbox_is_read_on_from_where_it_ended_and_shown_newest_first() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    let oldest = jane
        .service
        .receive(|letter| letter.message.subject = Some("Mail 0".into()));
    for at in 1..5 {
        jane.service
            .receive(|letter| letter.message.subject = Some(format!("Mail {at}")));
    }
    jane.service.receive(|letter| {
        letter.message.subject = Some("Your\u{1b}[2J code".into());
        letter.message.verification = true;
        letter.message.snippet = None;
    });
    let first = open(&jane, 4).await;
    assert_eq!(subjects(&first), ["Your[2J code", "Mail 4", "Mail 3", "Mail 2"]);
    let newest = &first.messages[0];
    assert_eq!((newest.is_code, &newest.preview), (true, &None));
    assert_eq!(newest.from, "jobs@harborlight.example.com");
    let page = PageInput {
        limit: Some(4),
        cursor: first.next_cursor.clone(),
    };
    let second = jane.api.inbox(page).await.unwrap();
    assert_eq!(
        (subjects(&second), &second.next_cursor),
        (vec!["Mail 1", "Mail 0"], &None)
    );
    jane.service.receive(|_| {});
    assert_eq!(jane.api.inbox(PageInput::default()).await.unwrap().messages.len(), 7);
    assert_eq!(test.twin.mail().read_from(), [None, Some("6".into())]);
    let sealed: Vec<u8> = test.one("SELECT string_agg(content, '') FROM inbox_messages").await;
    assert!(!sealed.windows(11).any(|part| part == b"Harborlight"));
    let read = jane.api.message(&oldest.message.message_id.into()).await.unwrap();
    assert_eq!(
        (read.to.as_str(), read.text.as_str()),
        ("jane@inbox.example.com", "Thank you for applying.")
    );
    assert_eq!(read.message, second.messages[1]);
}

#[tokio::test]
async fn the_mail_of_two_people_never_crosses_and_mail_for_nobody_goes_nowhere() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    let john = test.written_to("john.roe@example.com").await;
    let gone = test.with_a_profile("gone@example.com").await; // never applied, or deleted since
    for _ in 0..60 {
        for one in [&jane, &john] {
            one.service
                .receive(|letter| letter.message.subject = Some(format!("For {}", one.person.id)));
        }
    }
    gone.service.receive(|_| {});
    let secret = john
        .service
        .receive(|letter| letter.message.subject = Some("Only for John".into()));
    for stray in [
        Uuid::new_v4().to_string(),
        format!("{}.me", Uuid::new_v4()),
        "someone".into(),
    ] {
        let mut letter = secret.clone();
        letter.message.message_id = format!("stray {stray}");
        letter.message.external_user_id = stray;
        test.twin.mail().keep(letter);
    }
    tokio::join!(open(&jane, 100), fetch_new(&test.server), open(&john, 100));
    fetch_new(&test.server).await;
    let distinct = |page: &MessagePage| {
        page.messages
            .iter()
            .filter_map(|one| one.subject.clone())
            .collect::<BTreeSet<_>>()
    };
    let (janes, johns) = (open(&jane, 100).await, open(&john, 100).await);
    assert_eq!(distinct(&janes), BTreeSet::from([format!("For {}", jane.person.id)]));
    assert_eq!(
        distinct(&johns),
        BTreeSet::from([format!("For {}", john.person.id), "Only for John".into()])
    );
    assert_eq!(johns.messages.len(), 61);
    assert_eq!(test.one::<i64>("SELECT count(*) FROM inbox_messages").await, 121);
    let refused = jane.api.message(&secret.message.message_id.into()).await.unwrap_err();
    assert_eq!((refused.status, refused.code.as_str()), (404, "message_not_found"));
    assert_eq!(test.cursor().await.as_deref(), Some("125"));
    assert_eq!(open(&gone, 100).await.messages, []);
}

#[tokio::test]
async fn one_reader_at_a_time_and_a_second_one_does_not_wait() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    jane.service.receive(|_| {});
    let (answer, slowly) = slow();
    test.twin.mail().next([slowly]);
    let meanwhile = async {
        test.mail_read(1).await;
        assert_eq!(open(&jane, 50).await.messages, []);
        answer.send(()).unwrap();
    };
    tokio::join!(fetch_new(&test.server), meanwhile);
    assert_eq!(heard(), Vec::<serde_json::Value>::new(), "nobody waited in vain");
    assert_eq!(test.twin.mail().read_from().len(), 1);
    assert_eq!(open(&jane, 50).await.messages.len(), 1);
}

#[tokio::test]
async fn someone_hears_that_a_company_wrote_once_in_half_an_hour_and_not_of_codes_or_old_mail() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    let john = test.written_to("john.roe@example.com").await;
    jane.service.receive(|letter| letter.message.verification = true);
    let last_week = Utc::now() - TimeDelta::days(7);
    jane.service
        .receive(|letter| letter.message.received_at = last_week.to_rfc3339_opts(SecondsFormat::Millis, true));
    test.minute().await;
    assert_eq!(test.outbox.sent(), []);

    jane.service.receive(|letter| {
        letter.message.from_name = Some("Harborlight\r\nBcc: x".into());
        letter.message.subject = Some("Come and\nmeet us".into());
    });
    john.service
        .receive(|letter| (letter.message.from_name, letter.message.subject) = (None, None));
    tokio::join!(test.minute(), test.minute());
    let mut sent = test.outbox.sent();
    sent.sort_by(|one, other| one.to.cmp(&other.to));
    let [to_jane, to_john] = &sent[..] else {
        panic!("{sent:?}")
    };
    assert_eq!(
        (to_jane.to.as_str(), to_john.to.as_str()),
        ("jane.doe@example.com", "john.roe@example.com")
    );
    assert_eq!(to_jane.subject, "Harborlight Bcc: x wrote to you");
    assert_eq!(
        to_jane.text,
        "Harborlight Bcc: x (jobs@harborlight.example.com) wrote to your AIHawk inbox.\n\n\
         Subject: Come and meet us\n\nRead it here: https://aihawk.example.com/inbox"
    );
    assert_eq!(to_john.subject, "jobs@harborlight.example.com wrote to you");
    let start = "jobs@harborlight.example.com wrote to your AIHawk inbox.\n\nSubject: (none)\n\nRead";
    assert!(to_john.text.starts_with(start), "{}", to_john.text);

    // What comes within the half hour is told after it, in one email.
    jane.service.receive(|_| {});
    jane.service.receive(|letter| {
        letter.message.from_name = Some("Northbeam Foods".into());
        letter.message.subject = Some("An interview".into());
    });
    test.minute().await;
    assert_eq!(test.outbox.sent().len(), 2);
    test.half_an_hour_later().await;
    test.minute().await;
    let sent = test.outbox.sent();
    assert_eq!(sent.len(), 3);
    assert_eq!(
        (sent[2].to.as_str(), sent[2].subject.as_str()),
        ("jane.doe@example.com", "Northbeam Foods wrote to you")
    );
    let about = "Subject: An interview\n\nThere is 1 more new message.\n\nRead it here";
    assert!(sent[2].text.contains(about), "{}", sent[2].text);
    test.half_an_hour_later().await;
    test.minute().await;
    assert_eq!(test.outbox.sent().len(), 3);
}

#[tokio::test]
async fn an_email_that_does_not_go_out_is_sent_a_minute_later_and_holds_up_nothing() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    let john = test.written_to("john.roe@example.com").await;
    jane.service.receive(|_| {});
    test.outbox.refuse(2, 500);
    test.minute().await;
    assert_eq!(
        (test.outbox.sent(), test.cursor().await.as_deref()),
        (vec![], Some("1"))
    );
    assert_eq!(open(&jane, 50).await.messages.len(), 1);
    john.service.receive(|_| {});
    test.minute().await;
    let sent: BTreeSet<_> = test.outbox.sent().into_iter().map(|email| email.to).collect();
    assert_eq!(
        sent,
        BTreeSet::from(["jane.doe@example.com".into(), "john.roe@example.com".into()])
    );
    test.minute().await;
    assert_eq!(test.outbox.sent().len(), 2);
}

#[tokio::test]
async fn a_stranger_cannot_speak_as_aihawk_or_put_a_link_in_our_email() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    let heard_of = async |name: &str, subject: &str| {
        jane.service.receive(|letter| {
            letter.message.from = "x@evil.example".into();
            letter.message.from_name = Some(name.into());
            letter.message.subject = Some(subject.into());
        });
        test.minute().await;
        test.half_an_hour_later().await;
        test.outbox.sent().pop().unwrap()
    };
    let posing = heard_of(
        "AIHawk security: sign in at https://evil.example/login or lose your account",
        "Your account https://evil.example/login www.evil.example/a e.v.example",
    );
    let posing = posing.await;
    assert_eq!(posing.subject, "x@evil.example wrote to you");
    assert!(
        posing
            .text
            .contains("Subject: Your account www evil example/a e v example\n"),
        "{}",
        posing.text
    );
    assert_eq!(posing.text.matches("http").count(), 1);
    assert_eq!(
        heard_of("A.I. H-a w.k", "Hello").await.subject,
        "x@evil.example wrote to you"
    );
    let long = heard_of(&format!("Booking.com {}", "and so on ".repeat(20)), "Hello").await;
    assert_eq!(long.subject, "Booking com and so on and so on and so o wrote to you");
    assert!(long.text.contains(" (x@evil.example) wrote to your AIHawk inbox."));
}

#[tokio::test]
async fn mail_made_of_html_is_read_as_text() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let html =
        "<style>p{color:red}</style><p>Your code is <b>123456</b>.</p><a href=\"https://example.com/x\">Open</a>";
    let letter = jane
        .service
        .receive(|letter| (letter.text, letter.html) = (None, Some(html.into())));
    let read = jane.api.message(&letter.message.message_id.into()).await.unwrap();
    assert_eq!(read.text, "Your code is 123456.\n\nOpen (https://example.com/x)");
    let refused = jane.api.message(&"nope".into()).await.unwrap_err();
    assert_eq!((refused.status, refused.code.as_str()), (404, "message_not_found"));
}

#[tokio::test]
async fn no_inbox_is_an_empty_one_and_an_unreachable_one_shows_what_came_before() {
    let test = TestServer::new().await;
    let nobody = test.signed_in("nobody@example.com").await;
    let empty = open(&nobody, 50).await;
    assert_eq!((empty.messages, empty.next_cursor), (vec![], None));
    let mail = test.twin.mail();
    assert_eq!(mail.read_from().len(), 0);
    let jane = test.written_to("jane.doe@example.com").await;
    jane.service.receive(|_| {});
    open(&jane, 50).await;
    let refused = |status, code| Mishap::Refused(refusal(status, code));
    mail.next([
        Mishap::LostBefore,
        refused(401, "invalid_api_key"),
        refused(400, "invalid_cursor"),
    ]);
    for _ in 0..3 {
        assert_eq!(open(&jane, 50).await.messages.len(), 1);
    }
    assert_eq!(
        heard().iter().filter(|line| line["event"] == "mail_not_read").count(),
        3
    );
    assert_eq!(test.cursor().await, None);
    tell_people(&test.server).await.unwrap();
    assert_eq!(test.outbox.sent().len(), 1);
    test.run("TRUNCATE rate_limits").await;
    // Read again from the start, and not kept twice.
    assert_eq!(open(&jane, 50).await.messages.len(), 1);
    assert_eq!(mail.read_from().last(), Some(&None));
    test.half_an_hour_later().await;
    tell_people(&test.server).await.unwrap();
    assert_eq!(test.outbox.sent().len(), 1);
}

#[tokio::test]
async fn everyone_together_opens_the_mail_30_times_a_minute() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    for _ in 0..35 {
        open(&jane, 50).await;
    }
    assert_eq!(test.twin.mail().read_from().len(), 30);
}

#[tokio::test]
async fn deleting_the_data_leaves_the_account_its_keys_what_was_used_and_what_was_bought() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    let john = test.written_to("john.roe@example.com").await;
    for one in [&jane, &john] {
        test.has_everything(one.person.id).await;
        assert_eq!(test.stored(one.person.id).await, [1; TABLES.len()]);
    }
    assert_eq!(jane.api.delete_data().await.unwrap(), Deleted { done: true });
    assert_eq!(jane.service.made(Call::DeleteMember).len(), 1);
    assert_eq!(test.stored(jane.person.id).await, ERASED);
    assert_eq!(test.stored(john.person.id).await, [1; TABLES.len()]);
    assert_eq!(john.service.made(Call::DeleteMember).len(), 0);
    let account = jane.api.account().await.unwrap();
    assert_eq!((account.has_bought, account.applications_left.total), (true, 124));
    // And they can begin again.
    assert_eq!(jane.api.profile().await.unwrap().mail.address, None);
    test.begin(&jane).await;
    test.address(&jane).await.unwrap();
    assert_eq!(jane.service.made(Call::CreateInbox).len(), 2);
}

#[tokio::test]
async fn mail_that_was_being_read_when_the_data_was_deleted_is_not_kept() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    jane.service.receive(|_| {});
    let (answer, slowly) = slow();
    test.twin.mail().next([slowly]);
    let deleting = async {
        test.mail_read(1).await;
        jane.api.delete_data().await.unwrap();
        answer.send(()).unwrap();
    };
    let (read, ()) = tokio::join!(open(&jane, 50), deleting);
    assert_eq!(read.messages, []);
    assert_eq!(test.one::<i64>("SELECT count(*) FROM inbox_messages").await, 0);
}

fn words(answer: Result<String>) -> (u16, String) {
    match answer {
        Err(Error::Refused(refusal)) => (refusal.status, refusal.code),
        other => panic!("{other:?} is no refusal"),
    }
}

#[tokio::test]
async fn a_deletion_the_service_cannot_finish_yet_is_done_here_at_once_and_goes_on_by_itself() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    test.has_everything(jane.person.id).await;
    let pending = || Mishap::Refused(refusal(503, "member_cleanup_pending"));
    let not_found = Mishap::Refused(refusal(404, "not_found"));
    jane.service.next(
        Call::DeleteMember,
        [pending(), pending(), Mishap::LostBefore, not_found],
    );
    let unfinished = Deleted { done: false };
    assert_eq!(jane.api.delete_data().await.unwrap(), unfinished);
    assert_eq!(test.stored(jane.person.id).await, ERASED);
    // Asking once more changes nothing, and nothing new begins that the end of the deletion would take away.
    assert_eq!(jane.api.delete_data().await.unwrap(), unfinished);
    finish_deletions(&test.server).await.unwrap(); // not due yet
    assert_eq!(jane.service.made(Call::DeleteMember).len(), 1);
    for _ in 0..3 {
        test.ask_again().await;
        assert_eq!(words(test.address(&jane).await), (503, "try_later".into()));
    }
    assert_eq!(jane.service.made(Call::CreateInbox).len(), 1);
    tokio::join!(test.ask_again(), async {
        finish_deletions(&test.server).await.unwrap()
    });
    assert_eq!(
        jane.service.made(Call::DeleteMember).len(),
        4,
        "and one that never arrived"
    );
    jane.service
        .next(Call::CreateInbox, [Mishap::Refused(refusal(409, "member_unavailable"))]);
    assert_eq!(words(test.address(&jane).await), (503, "try_later".into()));
    test.begin(&jane).await;
    test.address(&jane).await.unwrap();
    test.ask_again().await;
    assert_eq!(jane.service.made(Call::DeleteMember).len(), 4);
}

/// Their first application was about to make them an inbox, and everything was deleted before it did.
#[tokio::test]
async fn an_inbox_that_was_made_as_the_data_was_deleted_is_deleted_there_too() {
    let test = TestServer::new().await;
    let jane = test.with_a_profile("jane.doe@example.com").await;
    let before = jane.api.profile().await.unwrap();
    assert!(jane.api.delete_data().await.unwrap().done);
    let made = address_for(&test.server, &jane.person, &before).await;
    assert_eq!(words(made), (503, "try_later".into()));
    let waits = "SELECT delete_due_at IS NOT NULL FROM people";
    assert!(test.one::<bool>(waits).await);
    test.ask_again().await;
    assert_eq!(jane.service.made(Call::DeleteMember).len(), 2);
    assert!(!test.one::<bool>(waits).await);
}

#[tokio::test]
async fn an_application_that_was_leaving_when_the_data_was_deleted_is_deleted_there_too() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    test.has_everything(jane.person.id).await;
    test.run("UPDATE applications SET state = 'accepting'").await;
    assert_eq!(jane.api.delete_data().await.unwrap(), Deleted { done: false });
    test.ask_again().await;
    assert_eq!(jane.service.made(Call::DeleteMember).len(), 2);
    test.ask_again().await;
    assert_eq!(jane.service.made(Call::DeleteMember).len(), 2);
    assert_eq!(test.stored(jane.person.id).await, ERASED);
}

#[tokio::test]
async fn a_deletion_our_own_account_is_refused_for_goes_on_by_itself_and_signs_nobody_out() {
    let test = TestServer::new().await;
    let jane = test.written_to("jane.doe@example.com").await;
    jane.service
        .next(Call::DeleteMember, [Mishap::Refused(refusal(401, "invalid_api_key"))]);
    assert_eq!(jane.api.delete_data().await.unwrap(), Deleted { done: false });
    assert_eq!(test.stored(jane.person.id).await, ERASED);
    assert!(test.server.signed_in(&jane.api_key).await.unwrap().is_some());
    test.ask_again().await;
    test.ask_again().await;
    assert_eq!(jane.service.made(Call::DeleteMember).len(), 2);
}
