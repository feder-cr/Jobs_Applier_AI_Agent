//! What Claude Code writes while it works, a line of JSON for each event, and what its result means for the person.

use super::{LIMIT, NO_ANSWER, SIGNED_OUT, failed};
use crate::plans::{PlanError, Trouble};
use client::read_json;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};

/// In bytes, of one line and of all of it. An answer of the website's is up to 256 KB.
const LONGEST_LINE: u64 = 1024 * 1024;
const LONGEST: usize = 4 * 1024 * 1024;
/// How it says that the plan is used up for now. A stop for another limit, of turns for one, is not that, and neither is a
/// short limit of Anthropic's, which it calls "not your usage limit".
const PLAN_LIMIT_WORDS: [&str; 2] = ["usage limit", "hit your limit"];
const NOT_THE_PLANS: &str = "not your usage limit";
const SIGN_IN_WORDS: [&str; 3] = ["login", "log in", "failed to authenticate"];

const NOT_ALLOWED: &str = "This Claude account cannot use a Claude plan here now. See its plan at \
     https://claude.ai/settings/billing, then try again.";
const TROUBLE: &str = "Claude has a problem on its side. Try again in a few minutes.";

#[derive(Debug, Default)]
pub struct Said {
    /// The event that ends it, or None when it ended without one.
    pub result: Option<Value>,
    /// The plan said no for its limit.
    pub is_limit: bool,
    /// Paid extra usage was used.
    pub is_overage: bool,
    /// When the plan's limit ends, in seconds since 1970.
    pub resets_at: Option<i64>,
    /// Of its answers, such as "authentication_failed".
    errors: Vec<String>,
}

pub async fn read(output: impl AsyncRead + Unpin) -> Result<Said, PlanError> {
    let (mut output, mut size, mut said) = (BufReader::new(output), 0, Said::default());
    loop {
        let mut line = Vec::new();
        let one = (&mut output).take(LONGEST_LINE + 1).read_until(b'\n', &mut line).await;
        let read = one.map_err(|_| failed())?;
        size += read;
        if read == 0 {
            return Ok(said);
        }
        if size > LONGEST || read as u64 > LONGEST_LINE {
            return Err(failed());
        }
        let Some(event) = read_json(&line) else { continue };
        match event["type"].as_str() {
            // It says so before it asks Anthropic anything: this would bill a key.
            Some("system") if !matches!(event["apiKeySource"].as_str(), None | Some("none")) => {
                return Err(PlanError::new(Trouble::SignedOut, SIGNED_OUT));
            }
            Some("rate_limit_event") => said.hear_of_the_limit(&event["rate_limit_info"]),
            Some("assistant") => said.errors.extend(event["error"].as_str().map(str::to_owned)),
            Some("result") => {
                said.result = Some(event);
                return Ok(said);
            }
            _ => {}
        }
    }
}

impl Said {
    fn hear_of_the_limit(&mut self, info: &Value) {
        let resets_at = info["resetsAt"].as_f64();
        // A short limit of Anthropic's is "rejected" too, but names no limit of the plan and no time it ends.
        self.is_limit |= info["status"] == "rejected" && (info["rateLimitType"].is_string() || resets_at.is_some());
        self.is_overage |= info["isUsingOverage"] == true;
        self.resets_at = resets_at.map(|at| at as i64).or(self.resets_at);
    }

    fn has(&self, error: &str) -> bool {
        self.errors.iter().any(|one| one == error)
    }

    /// What the result holds, or what went wrong. Claude Code's own words stay out: they are written for programmers.
    pub fn answer(&self, result: &Value) -> Result<Value, PlanError> {
        if result["is_error"] != true && result["subtype"] == "success" {
            return Ok(result["structured_output"].clone());
        }
        let words = result["result"].as_str().unwrap_or_default().to_lowercase();
        let has_one_of = |words: &str, some: &[&str]| some.iter().any(|one| words.contains(one));
        let status = result["api_error_status"].as_u64().unwrap_or_default();
        let is_limit = self.is_limit || has_one_of(&words.replace(NOT_THE_PLANS, ""), &PLAN_LIMIT_WORDS);
        let is_signed_out = status == 401 || self.has("authentication_failed") || has_one_of(&words, &SIGN_IN_WORDS);
        let is_busy = status == 429 || status >= 500 || self.has("rate_limit");
        Err(match status {
            _ if is_limit => PlanError::new(Trouble::Limit, LIMIT),
            // The plan ended, or a payment is due.
            403 => PlanError::new(Trouble::NotAllowed, NOT_ALLOWED),
            _ if is_signed_out => PlanError::new(Trouble::SignedOut, SIGNED_OUT),
            _ if is_busy => PlanError::new(Trouble::Busy, TROUBLE),
            _ => PlanError::new(Trouble::Failed, NO_ANSWER),
        })
    }
}
