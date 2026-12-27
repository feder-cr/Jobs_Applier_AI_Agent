//! Every reason the service documents has words of ours. The lists come from its crate, so a new version of it that
//! knows one more fails here.

use std::path::Path;
use std::process::Command;

use contract::ApplyRefusal;
use serde_json::Value;

use super::super::words::{Refusal, code_of, failure_words, refusal_of};
use crate::service::twin::refusal;
use crate::service::{Failure, FailureReason};

const UNKNOWN: &str = "This application was not taken, and nothing was sent.";

/// The codes an application can be refused with that no enum of the service has.
pub(super) const REFUSALS: &str = "already_applied application_held job_closed member_unavailable missing_fields \
    invalid_candidate invalid_resume unsupported_listing unsupported_job review_unsupported mailbox_not_configured \
    inbox_not_created inbox_address_mismatch application_deleted aihawk_unavailable";

/// The names an enum of the service's crate has.
pub(super) fn documented(name: &str) -> Vec<String> {
    let metadata = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version=1", "--locked"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        metadata.status.success(),
        "{}",
        String::from_utf8_lossy(&metadata.stderr)
    );
    let metadata: Value = serde_json::from_slice(&metadata.stdout).unwrap();
    // No other crate here has such a file.
    let types = metadata["packages"].as_array().unwrap().iter().find_map(|package| {
        let folder = Path::new(package["manifest_path"].as_str()?).parent()?;
        std::fs::read_to_string(folder.join("src/generated/types.rs")).ok()
    });
    let types = types.unwrap();
    let (_, names) = types.split_once(&format!("pub enum {name} {{")).unwrap();
    let (names, _) = names.split_once('}').unwrap();
    let written = names
        .lines()
        .filter_map(|line| line.split_once(" = \"")?.1.strip_suffix("\","));
    written.map(Into::into).collect()
}

fn plain(words: &str) {
    assert!(
        words.starts_with(|first: char| first.is_uppercase()) && words.ends_with('.'),
        "{words}"
    );
    assert!(!words.contains(['—', '!', '_']), "{words}");
}

#[test]
fn each_reason_a_sent_application_can_fail_for() {
    let reasons = documented("FailureReason");
    assert!(reasons.len() > 25);
    for reason in reasons {
        let failure = failure_words(&Failure {
            reason: FailureReason::from(reason.as_str()),
            ..Default::default()
        });
        plain(&failure.message);
        assert_eq!(
            failure.message.contains("did not say why"),
            reason == "submission_failed",
            "{reason}"
        );
        assert_eq!(failure.reason, reason);
    }
}

#[test]
fn a_reason_this_version_does_not_know_is_told_in_words_of_ours_too() {
    let failure = failure_words(&Failure {
        reason: "job_moved".into(),
        message: "Our worker could not go on.".into(),
        retryable: true,
        ..Default::default()
    });
    let words = "The company's site did not take this application and did not say why.";
    assert_eq!(
        (failure.reason.as_str(), failure.message.as_str()),
        ("job_moved", words)
    );
    assert!(failure.can_retry);
}

#[test]
fn what_the_form_asked_for_is_named() {
    let failure = failure_words(&Failure {
        reason: FailureReason::MissingCandidateFields,
        fields: Some(vec!["Notice period".into(), "Desired\u{1b}[31m salary".into()]),
        ..Default::default()
    });
    assert_eq!(
        failure.message,
        "The company's form asks for something your details do not say. It is about: Notice period, Desired[31m salary."
    );
    assert!(failure.can_retry);
}

#[test]
fn each_reason_an_application_is_not_taken_for() {
    let at_addresses = documented("JobUrlRefusal");
    assert!(at_addresses.len() > 8);
    for code in REFUSALS
        .split_whitespace()
        .chain(at_addresses.iter().map(String::as_str))
    {
        let refusal = refusal_of(Some(code));
        plain(refusal.message);
        assert_ne!(refusal.message, UNKNOWN, "{code}");
    }
    let unknown = Refusal {
        code: ApplyRefusal::Refused,
        message: UNKNOWN,
        every_job: false,
    };
    assert_eq!([refusal_of(Some("something_new")), refusal_of(None)], [unknown; 2]);
}

#[test]
fn trouble_with_our_own_account_has_one_name_whatever_it_was() {
    for (status, code) in [
        (401, "invalid_api_key"),
        (402, "out_of_credits"),
        (429, "jobs_quota_exceeded"),
    ] {
        assert_eq!(code_of(&refusal(status, code)), Some("aihawk_unavailable"));
    }
    assert_eq!(code_of(&refusal(410, "job_closed")), Some("job_closed"));
}
