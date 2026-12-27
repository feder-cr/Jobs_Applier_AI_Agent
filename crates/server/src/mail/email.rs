//! The emails AIHawk sends: a few lines of text each, through Resend.
//! <https://resend.com/docs/api-reference/emails/send-email.md>

use std::time::Duration;

use reqwest::{RequestBuilder, Response, StatusCode, header};
use serde::Deserialize;
use serde_json::json;
use store::log::{Facts, Failure, facts, log};
use uuid::Uuid;

use crate::Server;

#[derive(Debug, Clone, Copy)]
pub struct Email<'a> {
    pub to: &'a str,
    pub subject: &'a str,
    pub text: &'a str,
    /// The same for an email that is sent again because nobody knows whether it went out. It then arrives once.
    pub key: Option<&'a str>,
}

#[derive(Debug, thiserror::Error)]
pub enum EmailError {
    /// Its message is left out, because it can quote the address.
    #[error("the email was not taken: {status} {}", code.as_deref().unwrap_or_default())]
    Refused { status: u16, code: Option<String> },
    #[error("nobody answered whether the email was taken")]
    NoAnswer(#[source] reqwest::Error),
    #[error("there is no way to send email")]
    NoWay,
}

impl Failure for EmailError {
    fn facts(&self) -> Facts {
        match self {
            Self::Refused { status, code } => facts([
                ("error", Some("email_refused".into())),
                ("status", Some((*status).into())),
                ("code", code.as_deref().map(Into::into)),
            ]),
            Self::NoAnswer(error) => facts([
                ("error", Some("email_got_no_answer".into())),
                ("timeout", Some(error.is_timeout().into())),
            ]),
            Self::NoWay => facts([("error", Some("no_way_to_send_email".into()))]),
        }
    }
}

pub async fn send_email(server: &Server, email: Email<'_>) -> Result<(), EmailError> {
    let settings = &server.settings.email;
    let (Some(api_key), Some(from)) = (&settings.key, &settings.from) else {
        if server.settings.production {
            log("EMAIL_API_KEY_OR_EMAIL_FROM_IS_MISSING", json!({}));
            return Err(EmailError::NoWay);
        }
        let Email { to, subject, text, .. } = email;
        println!("An email to {to}, not sent without EMAIL_API_KEY and EMAIL_FROM.\n{subject}\n\n{text}");
        return Ok(());
    };
    let key = email.key.map_or_else(|| Uuid::new_v4().to_string(), str::to_owned);
    let url = settings
        .url
        .join("/emails")
        .expect("a path of ours fits any web address");
    let request = || {
        server
            .outside
            .post(url.clone())
            .bearer_auth(api_key.reveal())
            .header("Idempotency-Key", &key) // the second try below is the same email
            .timeout(Duration::from_secs(8))
            .json(&json!({ "from": from, "to": [email.to], "subject": email.subject, "text": email.text }))
    };
    let answer = twice(request).await.map_err(EmailError::NoAnswer)?;
    if answer.status().is_success() {
        return Ok(());
    }
    #[derive(Deserialize)]
    struct Refused {
        name: Option<String>,
    }
    Err(EmailError::Refused {
        status: answer.status().as_u16(),
        code: answer.json::<Refused>().await.ok().and_then(|refused| refused.name),
    })
}

/// Sends it, and once more when nobody knows whether it was taken.
async fn twice(request: impl Fn() -> RequestBuilder) -> reqwest::Result<Response> {
    let wait = match request().send().await {
        // Its limit is one of requests in a second. Whoever waits for a code can wait for two.
        Ok(answer) if answer.status() == StatusCode::TOO_MANY_REQUESTS => {
            let asked = answer.headers().get(header::RETRY_AFTER);
            let asked = asked.and_then(|value| value.to_str().ok()?.parse::<u64>().ok());
            asked.filter(|seconds| *seconds > 0).unwrap_or(1).min(2)
        }
        Ok(answer) if !answer.status().is_server_error() => return Ok(answer),
        _ => 0,
    };
    tokio::time::sleep(Duration::from_secs(wait)).await;
    request().send().await
}
