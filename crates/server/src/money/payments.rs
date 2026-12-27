//! The one place that talks to the payment company, Dodo Payments: its hosted checkout, its payments and its webhooks.
//!
//! One product is sold there, with the price left open ("pay what you want"): the checkout names it, and the buyer
//! cannot change it. Six cents times a quantity would not do, because a buyer can change the quantity of any product.
//! <https://docs.dodopayments.com/api-reference/introduction.md>

use std::time::Duration;

use http::HeaderMap;
use reqwest::{Client, RequestBuilder};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use standardwebhooks::Webhook;
use store::log::{Facts, Failure, facts};
use store::settings::Settings;
use url::Url;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum PaymentError {
    /// Its message is left out, because it can quote what we sent.
    #[error("the payment company refused: {status} {}", code.as_deref().unwrap_or("without a code"))]
    Refused { status: u16, code: Option<String> },
    #[error("the payment company did not answer")]
    NoAnswer(#[source] reqwest::Error),
    #[error("the payment company answered something else")]
    Strange(#[source] serde_json::Error),
    #[error("there is no payment account")]
    NoAccount,
}

impl Failure for PaymentError {
    fn facts(&self) -> Facts {
        let kind = |kind: &str| ("error", Some(Value::from(kind)));
        match self {
            Self::Refused { status, code } => facts([
                kind("payments_refused"),
                ("status", Some((*status).into())),
                ("code", code.as_deref().map(Into::into)),
            ]),
            Self::NoAnswer(error) => facts([
                kind("payments_did_not_answer"),
                ("timeout", Some(error.is_timeout().into())),
            ]),
            Self::Strange(error) => facts([kind("payments_answered_something_else")])
                .into_iter()
                .chain(error.facts())
                .collect(),
            Self::NoAccount => facts([kind("no_payment_account")]),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct Checkout {
    #[serde(rename = "session_id")]
    pub id: String,
    #[serde(rename = "checkout_url")]
    pub url: Url,
}

/// Only what we look at. The rest is about the buyer and their card, and stays out of this server.
#[derive(Debug, Deserialize)]
pub(super) struct Payment {
    pub payment_id: String,
    pub status: Option<String>,
    pub checkout_session_id: Option<String>,
    pub metadata: Metadata,
    pub product_cart: Option<Vec<Bought>>,
    pub currency: String,
    /// With tax, in the smallest unit of the currency.
    pub total_amount: u64,
    pub refund_status: Option<String>,
    pub refunds: Vec<Refund>,
    pub disputes: Vec<Dispute>,
}

#[derive(Debug, Deserialize)]
pub(super) struct Bought {
    pub product_id: String,
    pub quantity: u32,
}

#[derive(Debug, Deserialize)]
pub(super) struct Refund {
    pub status: String,
    pub amount: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub(super) struct Dispute {
    pub dispute_status: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct Metadata {
    /// Whoever sells other things in the same account may use the name in another way. That is none of ours, and no
    /// error.
    #[serde(default, deserialize_with = "if_it_is_one")]
    pub purchase_id: Option<Uuid>,
}

fn if_it_is_one<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Uuid>, D::Error> {
    let value = Value::deserialize(from)?;
    Ok(value.as_str().and_then(|text| Uuid::try_parse(text).ok()))
}

/// The payment company, with our settings for it.
pub(super) struct Payments<'a> {
    pub outside: &'a Client,
    pub settings: &'a Settings,
}

impl Payments<'_> {
    pub async fn open_checkout(&self, purchase: Uuid, email: &str, cents: i64) -> Result<Checkout, PaymentError> {
        let page = |path: &str| {
            self.settings
                .site_url
                .join(path)
                .expect("a path of ours fits any web address")
        };
        let order = json!({
            "product_cart": [{ "product_id": self.settings.payments.product, "quantity": 1, "amount": cents }],
            "customer": { "email": email },
            "metadata": { "purchase_id": purchase },
            "return_url": page(&format!("/packs/done?purchase={purchase}")),
            "cancel_url": page("/packs"),
            "session_expires_in_minutes": 60,
            // Dollars as on our pages, or a payment could not be held against the price of its pack.
            "billing_currency": "USD",
            "feature_flags": {
                "allow_currency_selection": false,
                "allow_discount_code": false,
                "allow_phone_number_collection": false,
                "redirect_immediately": true,
            },
        });
        self.ask(self.outside.post(self.at(&["checkouts"])).json(&order)).await
    }

    /// The payment that came of a checkout, or None while there is none that went through.
    pub async fn paid_in(&self, checkout: &str) -> Result<Option<String>, PaymentError> {
        #[derive(Deserialize)]
        struct Paid {
            payment_id: Option<String>,
            payment_status: Option<String>,
        }
        let paid: Paid = self.ask(self.outside.get(self.at(&["checkouts", checkout]))).await?;
        Ok(paid
            .payment_id
            .filter(|_| paid.payment_status.as_deref() == Some("succeeded")))
    }

    pub async fn payment(&self, id: &str) -> Result<Payment, PaymentError> {
        self.ask(self.outside.get(self.at(&["payments", id]))).await
    }

    /// Each part is one step of the path, whatever is in it.
    fn at(&self, parts: &[&str]) -> Url {
        let mut url = self.settings.payments.url.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.clear().extend(parts);
        }
        url
    }

    async fn ask<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T, PaymentError> {
        let key = self.settings.payments.key.as_ref().ok_or(PaymentError::NoAccount)?;
        let request = request.bearer_auth(key.reveal()).timeout(Duration::from_secs(10));
        let answer = request.send().await.map_err(PaymentError::NoAnswer)?;
        let status = answer.status();
        let body = answer.bytes().await.map_err(PaymentError::NoAnswer)?;
        if status.is_success() {
            return serde_json::from_slice(&body).map_err(PaymentError::Strange);
        }
        #[derive(Deserialize)]
        struct Refused {
            code: Option<String>,
        }
        Err(PaymentError::Refused {
            status: status.as_u16(),
            code: serde_json::from_slice::<Refused>(&body)
                .ok()
                .and_then(|refused| refused.code),
        })
    }

    /// Whether a webhook was signed with our secret, no more than five minutes ago. <https://www.standardwebhooks.com>
    pub fn is_signed(&self, headers: &HeaderMap, body: &[u8]) -> bool {
        let secret = self
            .settings
            .payments
            .webhook_secret
            .as_ref()
            .map(|secret| secret.reveal());
        secret
            .filter(|secret| !secret.trim_start_matches("whsec_").is_empty())
            .and_then(|secret| Webhook::new(secret).ok())
            .is_some_and(|webhook| webhook.verify(body, headers).is_ok())
    }
}
