use super::fake::{DISCOVERY, FakeOpenAi, KEYS, REVOKE, Says, TOKEN, keys_of_someone_else, parts, visit};
use super::*;
use crate::wire::Said as Answers;
use serde_json::Value;
use std::collections::HashMap;
use tempfile::{TempDir, tempdir};
use tokio::sync::oneshot;

const NOT_FINISHED: &str = "ChatGPT did not finish the sign-in. Try again.";

fn none() -> (TempDir, FakeOpenAi, ChatGpt) {
    let (folder, openai) = (tempdir().unwrap(), FakeOpenAi::new());
    let account = openai.account(&folder);
    (folder, openai, account)
}

async fn signed_in() -> (TempDir, FakeOpenAi, ChatGpt) {
    let (folder, openai, account) = none();
    openai.sign_in(&account, false).await.1.unwrap();
    (folder, openai, account)
}

fn kept(folder: &TempDir) -> Value {
    serde_json::from_slice(&fs::read(folder.path().join("chatgpt.json")).unwrap()).unwrap()
}

fn change(folder: &TempDir, name: &str, value: Value) {
    let mut kept = kept(folder);
    kept[name] = value;
    fs::write(folder.path().join("chatgpt.json"), kept.to_string()).unwrap();
}

/// What the address shown for a sign-in asks for.
async fn asked(openai: &FakeOpenAi, account: &ChatGpt) -> HashMap<String, String> {
    let (address, signed_in) = openai.sign_in(account, false).await;
    signed_in.unwrap();
    parts(&address).1
}

#[tokio::test]
async fn a_sign_in_is_kept_in_one_file_that_only_its_owner_reads() {
    let (folder, openai, account) = none();
    assert!(!account.is_signed_in() && account.email().is_none());
    let (address, signed_in) = openai.sign_in(&account, false).await;
    signed_in.unwrap();
    assert!(account.is_signed_in() && account.email().unwrap() == "jane@example.com");
    #[cfg(unix)]
    {
        let mode = fs::metadata(folder.path().join("chatgpt.json")).unwrap().permissions();
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777, 0o600);
    }
    let token = account.access_token(None).await.unwrap();
    assert!(openai.state().access.contains(&token) && openai.grants() == ["authorization_code"]);
    // What is shown and opened holds none of it, and neither does any other file.
    assert!(!address.contains("secret"));
    let files = [folder.path().into(), folder.path().join("data")]
        .into_iter()
        .flat_map(|folder| fs::read_dir(folder).unwrap());
    let holds_it = |path: &PathBuf| fs::read_to_string(path).is_ok_and(|text| text.contains("secret"));
    let holding: Vec<PathBuf> = files.map(|file| file.unwrap().path()).filter(holds_it).collect();
    assert_eq!(holding, [folder.path().join("chatgpt.json")]);
    // It is the file that the version in Python wrote and reads, name by name.
    let names: Vec<String> = kept(&folder).as_object().unwrap().keys().cloned().collect();
    let theirs = [
        "host_id",
        "client_id",
        "subject",
        "email",
        "access_token",
        "refresh_token",
        "expires_at",
    ];
    assert_eq!(names, theirs);
}

#[tokio::test]
async fn the_next_sign_in_is_of_the_same_account_from_the_same_computer() {
    let (folder, openai, account) = none();
    let first = asked(&openai, &account).await;
    change(&folder, "model", json!("gpt-small"));
    account.sign_out().await.unwrap();
    let again = asked(&openai, &account).await;
    assert_eq!(
        [&first["client_id"], &first["agent_name_hint"]],
        ["dynamic_agent_client", "AIHawk"]
    );
    assert_eq!(
        [&again["client_id"], &again["login_hint"]],
        ["oaiapp_jane", "jane@example.com"]
    );
    assert_eq!(again["ext_agent_host_id"], first["ext_agent_host_id"]);
    assert_eq!(account.model().unwrap(), "gpt-small");
    // Each of these is good for one sign-in.
    assert!(
        ["state", "nonce", "code_challenge"]
            .iter()
            .all(|name| first[*name] != again[*name])
    );
}

#[tokio::test]
async fn someone_else_signs_in_only_when_that_was_asked_for() {
    let (folder, openai, account) = signed_in().await;
    change(&folder, "model", json!("gpt-small"));
    account.sign_out().await.unwrap();
    openai.state().person = "john";
    let error = openai.sign_in(&account, false).await.1.unwrap_err();
    assert!(error.words.starts_with("That is another ChatGPT account than before."));
    assert!(!account.is_signed_in() && account.email().unwrap() == "jane@example.com");
    openai.sign_in(&account, true).await.1.unwrap();
    assert!(account.is_signed_in() && account.email().unwrap() == "john@example.com" && account.model().is_none());
}

#[tokio::test]
async fn a_no_in_the_browser_signs_nobody_in() {
    let (_folder, openai, account) = none();
    openai.state().says = Says::No;
    let error = openai.sign_in(&account, false).await.1.unwrap_err();
    assert_eq!(
        error,
        super::failed("ChatGPT was not connected, because the answer in the browser was no.")
    );
    assert!(!account.is_signed_in() && openai.grants().is_empty());
}

#[tokio::test]
async fn a_sign_in_without_the_plan_is_none_and_is_asked_about_again() {
    let (folder, openai, account) = none();
    openai.state().says = Says::YesWithoutThePlan;
    let error = openai.sign_in(&account, false).await.1.unwrap_err();
    assert!(error.trouble == Trouble::NotAllowed && error.words.contains("was not allowed to use your plan"));
    assert!(!account.is_signed_in() && !kept(&folder).to_string().contains("secret"));
    openai.state().says = Says::Yes;
    assert_eq!(asked(&openai, &account).await["prompt"], "consent");
    account.sign_out().await.unwrap();
    assert!(!asked(&openai, &account).await.contains_key("prompt"));
}

#[tokio::test]
async fn who_signed_in_is_believed_only_when_openai_says_so_here_and_now() {
    const CLOCK: &str =
        "The clock of this computer is wrong, so the sign-in cannot be checked. Set the clock and try again.";
    let soon = now() as i64 + 1800;
    for (claims, words) in [
        (json!({ "iss": "https://example.com" }), NOT_FINISHED),
        (json!({ "aud": "oaiapp_someone" }), NOT_FINISHED),
        (json!({ "nonce": "another" }), NOT_FINISHED),
        (json!({ "sub": null }), NOT_FINISHED),
        (json!({ "exp": 1_600_000_000, "iat": 1_500_000_000 }), CLOCK),
        (json!({ "iat": soon }), CLOCK),
    ] {
        let (_folder, openai, account) = none();
        openai.state().claims = claims.clone();
        let error = openai.sign_in(&account, false).await.1.unwrap_err();
        assert_eq!(
            (error.words.as_ref(), account.is_signed_in()),
            (words, false),
            "{claims}"
        );
    }
}

#[tokio::test]
async fn a_signature_of_someone_else_is_not_believed() {
    let (_folder, openai, account) = none();
    openai.instead(KEYS, [keys_of_someone_else()]);
    let error = openai.sign_in(&account, false).await.1.unwrap_err();
    assert!(error.words == NOT_FINISHED && !account.is_signed_in());
}

/// Begins a sign-in, and gives the address that is shown.
async fn begun(account: &ChatGpt) -> (String, tokio::task::JoinHandle<Result<(), PlanError>>) {
    let (show, shown) = oneshot::channel();
    let account = account.clone();
    let signing_in = tokio::spawn(async move {
        let show = |address: &str| {
            show.send(address.to_owned()).unwrap();
            Ok(())
        };
        account.sign_in(show, false).await
    });
    (shown.await.unwrap(), signing_in)
}

#[tokio::test]
async fn the_door_closes_after_the_one_answer_it_waits_for() {
    let (_folder, openai, account) = none();
    let (address, signing_in) = begun(&account).await;
    let back = openai.callback(&address);
    let stolen = back.replace("code=", "code=stolen&code=");
    let again = back.clone();
    let seen = spawn_blocking(move || [visit("POST", &back), visit("GET", &stolen), visit("GET", &back)]);
    let seen = seen.await.unwrap().map(|page| page[9..12].to_owned());
    assert_eq!(seen, ["404", "404", "200"]);
    signing_in.await.unwrap().unwrap();
    assert!(account.is_signed_in() && visit("GET", &again).is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_door_closes_when_nobody_comes() {
    let (_folder, _openai, account) = none();
    let since = tokio::time::Instant::now();
    let (address, signing_in) = begun(&account).await;
    let error = signing_in.await.unwrap().unwrap_err();
    assert_eq!(error.words, "Nobody finished the sign-in in the browser. Try again.");
    assert_eq!(since.elapsed().as_secs(), 300);
    assert!(visit("GET", &parts(&address).1["redirect_uri"]).is_empty());
}

#[tokio::test]
async fn another_client_than_the_saved_one_is_refused() {
    let (_folder, openai, account) = signed_in().await;
    account.sign_out().await.unwrap();
    let (address, signing_in) = begun(&account).await;
    let back = format!("{}&client_id=oaiapp_other", openai.callback(&address));
    spawn_blocking(move || visit("GET", &back)).await.unwrap();
    assert_eq!(signing_in.await.unwrap().unwrap_err().words, NOT_FINISHED);
    assert_eq!(openai.grants(), ["authorization_code"]);
}

// Renewing.

#[tokio::test]
async fn a_token_that_runs_out_is_renewed_and_the_new_one_is_kept() {
    let (folder, openai, account) = signed_in().await;
    change(&folder, "model", json!("gpt-small"));
    let first = account.access_token(None).await.unwrap();
    change(&folder, "expires_at", json!(now() + 60.0));
    let second = account.access_token(None).await.unwrap();
    assert!(second != first && second == account.access_token(None).await.unwrap());
    assert_eq!(openai.grants(), ["authorization_code", "refresh_token"]);
    assert!(
        openai
            .state()
            .good
            .contains_key(kept(&folder)["refresh_token"].as_str().unwrap())
    );
    assert_eq!(
        [account.email().unwrap(), account.model().unwrap()],
        ["jane@example.com", "gpt-small"]
    );
}

#[tokio::test]
async fn a_refused_token_is_renewed_once_and_another_window_takes_what_the_first_got() {
    let (_folder, openai, account) = signed_in().await;
    let old = account.access_token(None).await.unwrap();
    let new = account.access_token(Some(&old)).await.unwrap();
    // The other window still has the old one in hand.
    assert!(new != old && account.access_token(Some(&old)).await.unwrap() == new);
    assert_eq!(openai.grants().len(), 2);
}

#[tokio::test]
async fn those_that_renew_at_the_same_moment_use_a_refresh_token_once() {
    let (folder, openai, _account) = signed_in().await;
    change(&folder, "expires_at", json!(0));
    // Each is a run of its own.
    let renew = || {
        let account = openai.account(&folder);
        tokio::spawn(async move { account.access_token(None).await.unwrap() })
    };
    let runs = [(); 4].map(|()| renew());
    let mut got = Vec::new();
    for run in runs {
        got.push(run.await.unwrap());
    }
    got.dedup();
    assert!(got.len() == 1 && openai.state().used.len() == 1);
}

#[tokio::test]
async fn a_renewal_that_has_begun_is_kept_also_when_nobody_waits_for_it_any_more() {
    let (folder, openai, account) = signed_in().await;
    change(&folder, "expires_at", json!(0));
    // Ctrl+C, right after the old token was given away.
    tokio::select! {
        biased;
        _ = account.access_token(None) => panic!("it is quicker than one look"),
        () = tokio::task::yield_now() => {}
    }
    account.is_settled().await;
    let state = openai.state();
    assert!(
        state.used.len() == 1
            && state
                .good
                .contains_key(kept(&folder)["refresh_token"].as_str().unwrap())
    );
}

#[tokio::test]
async fn a_sign_in_that_openai_ended_is_forgotten_and_said() {
    let (folder, openai, account) = signed_in().await;
    openai.state().good.clear();
    change(&folder, "expires_at", json!(0));
    let over = PlanError::new(
        Trouble::SignedOut,
        "This computer is not signed in to ChatGPT any more.",
    );
    assert_eq!(account.access_token(None).await, Err(over));
    assert!(!account.is_signed_in() && !kept(&folder).to_string().contains("secret"));
    assert_eq!(kept(&folder)["client_id"], "oaiapp_jane");
}

#[tokio::test]
async fn trouble_with_a_renewal_does_not_end_the_sign_in() {
    let ours = json!({ "error": "invalid_client" });
    for (trouble, kind) in [
        (Answers::text(503, ""), Trouble::Busy),
        (Answers::Nothing, Trouble::Busy),
        (Answers::json(400, &ours), Trouble::Failed),
        (Answers::text(200, "{}"), Trouble::Failed),
        // A redirect is not followed: the token goes to no other address.
        (Answers::text(307, "").with("location", "/elsewhere"), Trouble::Failed),
    ] {
        let (folder, openai, account) = signed_in().await;
        change(&folder, "expires_at", json!(0));
        openai.instead(TOKEN, [trouble.clone()]);
        let before = openai.state().calls.len();
        assert_eq!(
            account.access_token(None).await.unwrap_err().trouble,
            kind,
            "{trouble:?}"
        );
        assert!(account.is_signed_in() && openai.state().calls.len() == before + 1);
        let token = account.access_token(None).await.unwrap();
        assert!(openai.state().access.contains(&token));
    }
}

// Signing out.

#[tokio::test]
async fn signing_out_ends_it_at_openai_and_here() {
    let (folder, openai, account) = signed_in().await;
    let token = kept(&folder)["refresh_token"].clone();
    assert!(account.sign_out().await.unwrap());
    assert_eq!(json!(openai.state().revoked), json!([token]));
    assert!(!account.is_signed_in() && !kept(&folder).to_string().contains("secret"));
    assert_eq!(
        account.access_token(None).await.unwrap_err().trouble,
        Trouble::SignedOut
    );
    // Nothing to end the second time.
    assert!(account.sign_out().await.unwrap() && openai.state().revoked.len() == 1);
}

#[tokio::test]
async fn a_sign_out_that_openai_misses_at_first_is_tried_again_and_then_it_is_said() {
    let (_folder, openai, account) = signed_in().await;
    openai.instead(REVOKE, [Answers::text(503, "")]);
    assert!(account.sign_out().await.unwrap() && openai.state().revoked.len() == 1);
    openai.sign_in(&account, false).await.1.unwrap();
    openai.instead(DISCOVERY, [const { Answers::Nothing }; 3]);
    assert!(!account.sign_out().await.unwrap());
    assert!(!account.is_signed_in() && openai.state().revoked.len() == 1);
}

#[tokio::test]
async fn the_token_goes_to_no_other_address_than_openais() {
    for elsewhere in [
        json!("https://example.com/revoke"),
        json!("{issuer}.example.com/revoke"),
        Value::Null,
    ] {
        let (_folder, openai, account) = signed_in().await;
        let address = elsewhere.to_string().replace("{issuer}", &openai.issuer);
        let known = format!(
            r#"{{ "issuer": "{}", "revocation_endpoint": {address} }}"#,
            openai.issuer
        );
        openai.instead(DISCOVERY, [Answers::text(200, known)]);
        assert!(!account.sign_out().await.unwrap() && !account.is_signed_in());
        assert_eq!(openai.state().calls.last().unwrap().path, DISCOVERY);
    }
}
