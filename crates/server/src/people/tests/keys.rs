use chrono::{TimeDelta, Utc};
use contract::{ApiKey, DeviceKey, KeyId, PersonApi, PublicApi};

use crate::people::{Person, Scope, create_key, find_key, sweep_keys};
use crate::testing::TestServer;

impl TestServer {
    async fn opens(&self, key: &ApiKey) -> bool {
        self.server.signed_in(key).await.unwrap().is_some()
    }
}

fn a_moment_ago(key: &DeviceKey) -> bool {
    let used = key.last_used_at.as_ref().and_then(|at| at.utc());
    used.is_some_and(|used| Utc::now() - used < TimeDelta::seconds(10))
}

async fn used_seconds_ago(test: &TestServer, person: &Person, seconds: i32) {
    sqlx::query("UPDATE device_keys SET last_used_at = now() - make_interval(secs => $2) WHERE id = $1::uuid")
        .bind(person.key_id.as_str())
        .bind(seconds)
        .execute(&test.server.db)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_key_opens_the_account_it_was_made_for_and_is_stored_as_a_hash() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    test.signed_in("john.roe@example.com").await;
    let me = test.server.signed_in(&jane.api_key).await.unwrap().unwrap();
    assert_eq!((me.email(), me.key_id()), ("jane.doe@example.com", &jane.person.key_id));
    let stored: String = test
        .one("SELECT string_agg(device_keys::text, ' ') FROM device_keys")
        .await;
    assert!(stored.contains(&jane.person.id.to_string()));
    assert!(!stored.contains(&jane.api_key.secret()[4..20]));
}

#[tokio::test]
async fn anything_else_opens_nothing() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let key = jane.api_key.secret();
    for wrong in [
        "",
        "ahk_",
        &key[..key.len() - 1],
        &format!("{key}x"),
        &key.to_uppercase(),
        &format!("sk_{key}"),
        &format!("ahk_{}", "é".repeat(43)),
    ] {
        assert!(!test.opens(&ApiKey::new(wrong)).await, "{wrong}");
    }
}

#[tokio::test]
async fn a_linked_computers_key_opens_only_what_is_for_computers() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let computer = create_key(&test.server.db, jane.person.id, "AIHawk link", Scope::Computer)
        .await
        .unwrap();
    assert!(!test.opens(&computer.api_key).await);
    let found = find_key(&test.server, &computer.api_key, Scope::Computer)
        .await
        .unwrap();
    assert_eq!(found.unwrap().id, jane.person.id);
    assert_eq!(
        find_key(&test.server, &jane.api_key, Scope::Computer).await.unwrap(),
        None
    );
}

#[tokio::test]
async fn keys_are_listed_newest_first_with_this_one_marked_and_when_each_was_used() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let terminal = "AIHawk terminal on laptop";
    let added = create_key(&test.server.db, jane.person.id, terminal, Scope::Person)
        .await
        .unwrap();
    let keys = jane.api.keys().await.unwrap();
    let [newest, first] = &keys[..] else { panic!("two keys") };
    assert_eq!(
        (newest.device.as_str(), newest.current, &newest.key_id),
        (terminal, false, &added.key_id)
    );
    assert_eq!(newest.last_used_at, None);
    assert_eq!(
        (first.device.as_str(), first.current, &first.key_id),
        ("A test", true, &jane.person.key_id)
    );
    assert!(a_moment_ago(first));
}

#[tokio::test]
async fn when_a_key_was_used_is_written_at_most_once_a_minute() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    used_seconds_ago(&test, &jane.person, 50).await;
    let before = jane.api.keys().await.unwrap();
    assert!(test.opens(&jane.api_key).await);
    assert_eq!(jane.api.keys().await.unwrap(), before);
    used_seconds_ago(&test, &jane.person, 70).await;
    assert!(test.opens(&jane.api_key).await);
    assert!(a_moment_ago(&jane.api.keys().await.unwrap()[0]));
}

#[tokio::test]
async fn a_revoked_key_is_signed_out_at_once_and_nobody_revokes_someone_elses() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let john = test.signed_in("john.roe@example.com").await;
    let laptop = create_key(&test.server.db, jane.person.id, "Laptop", Scope::Person)
        .await
        .unwrap();
    for id in [laptop.key_id.clone(), "not-a-key".into()] {
        let refusal = john.api.revoke_key(&id).await.unwrap_err();
        assert_eq!((refusal.status, refusal.code.as_str()), (404, "key_not_found"));
    }
    assert!(test.opens(&laptop.api_key).await);
    jane.api.revoke_key(&laptop.key_id).await.unwrap();
    assert!(!test.opens(&laptop.api_key).await);
    jane.api.revoke_key(&KeyId::from(KeyId::CURRENT)).await.unwrap();
    assert!(!test.opens(&jane.api_key).await);
    assert!(test.opens(&john.api_key).await);
}

#[tokio::test]
async fn a_key_nobody_used_for_180_days_is_forgotten_and_a_linked_computer_is_not() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    for (device, scope) in [("Old laptop", Scope::Person), ("AIHawk link", Scope::Computer)] {
        create_key(&test.server.db, jane.person.id, device, scope)
            .await
            .unwrap();
    }
    test.run("UPDATE device_keys SET created_at = now() - interval '181 days'")
        .await;
    create_key(&test.server.db, jane.person.id, "New laptop", Scope::Person)
        .await
        .unwrap();
    sweep_keys(&test.server).await.unwrap();
    let mut kept: Vec<_> = jane
        .api
        .keys()
        .await
        .unwrap()
        .into_iter()
        .map(|key| key.device)
        .collect();
    kept.sort();
    // The first one is as old as the laptop, and was used just now.
    assert_eq!(kept, ["A test", "AIHawk link", "New laptop"]);
}

#[tokio::test]
async fn a_person_can_ask_300_times_a_minute_over_all_of_their_devices() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let john = test.signed_in("john.roe@example.com").await;
    let laptop = create_key(&test.server.db, jane.person.id, "Laptop", Scope::Person)
        .await
        .unwrap();
    for _ in 0..150 {
        assert!(test.opens(&jane.api_key).await && test.opens(&laptop.api_key).await);
    }
    let refusal = test.server.signed_in(&laptop.api_key).await.err().unwrap();
    assert_eq!((refusal.status, refusal.code.as_str()), (429, "rate_limited"));
    assert!(test.opens(&john.api_key).await);
}
