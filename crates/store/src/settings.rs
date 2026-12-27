//! The server's settings, listed in `.env.example`. Read once and checked together, so that a wrong deployment stops
//! at its start and says why.
use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use url::Url;

use crate::seal::Secret;

/// A key or a password. It never shows in a log.
#[derive(Clone, PartialEq, Eq)]
pub struct Hidden(String);

impl Hidden {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Named so that whoever reads a call of it looks twice at where the value goes.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Hidden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Hidden(..)")
    }
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub database_url: Hidden,
    pub secret: Secret,
    pub service: Service,
    pub site_url: Url,
    /// Without it the schedule is refused.
    pub cron_secret: Option<Hidden>,
    pub chatgpt_plan_link: bool,
    pub claude_plan_link: bool,
    pub logos_client_id: Option<String>,
    pub email: Email,
    pub payments: Payments,
    /// Whether real people are here. At home an email is printed when there is no way to send it.
    pub production: bool,
}

/// Where jobs come from and applications go to.
#[derive(Debug, Clone)]
pub struct Service {
    pub key: Hidden,
    pub url: Url,
}

#[derive(Debug, Clone)]
pub struct Email {
    pub url: Url,
    pub key: Option<Hidden>,
    pub from: Option<String>,
}

/// Each may be missing alone: a site that sells no more packs still hears of refunds.
#[derive(Debug, Clone)]
pub struct Payments {
    pub url: Url,
    pub key: Option<Hidden>,
    pub product: Option<String>,
    pub webhook_secret: Option<Hidden>,
}

impl Payments {
    /// A site without a payment account works, and sells nothing.
    pub fn on_sale(&self) -> bool {
        self.key.is_some() && self.product.is_some() && self.webhook_secret.is_some()
    }
}

/// Names and rules only: a value here can be a secret.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("The server's settings are wrong. {}.", .0.join(". "))]
pub struct WrongSettings(Vec<String>);

impl Settings {
    pub fn from_env() -> Result<Self, WrongSettings> {
        // An optimised build is what runs in production, as NODE_ENV says it of the other version.
        Self::read(|name| std::env::var(name).ok(), !cfg!(debug_assertions))
    }

    pub fn read(find: impl Fn(&str) -> Option<String>, production: bool) -> Result<Self, WrongSettings> {
        let mut from = Reader {
            find,
            wrong: Vec::new(),
        };
        let settings = Self {
            database_url: Hidden(from.needed("DATABASE_URL", 1)),
            secret: Secret::new(from.needed("AIHAWK_SECRET", 32)),
            service: Service {
                key: Hidden(from.needed("TSENTA_API_KEY", 1)),
                url: from.address("TSENTA_API_URL", "https://api.tsenta.com/api/v1/partner"),
            },
            site_url: from.address("SITE_URL", "https://aihawk.app"),
            cron_secret: from.optional("CRON_SECRET", 16).map(Hidden),
            chatgpt_plan_link: from.switch("CHATGPT_PLAN_LINK"),
            claude_plan_link: from.switch("CLAUDE_PLAN_LINK"),
            logos_client_id: from.optional("LOGOS_CLIENT_ID", 1),
            email: Email {
                url: from.address("EMAIL_API_URL", "https://api.resend.com"),
                key: from.optional("EMAIL_API_KEY", 1).map(Hidden),
                from: from.optional("EMAIL_FROM", 3),
            },
            payments: Payments {
                url: from.address("PAYMENTS_API_URL", "https://live.dodopayments.com"),
                key: from.optional("PAYMENTS_API_KEY", 1).map(Hidden),
                product: from.optional("PAYMENTS_PRODUCT_ID", 1),
                webhook_secret: from.webhook_secret("PAYMENTS_WEBHOOK_SECRET").map(Hidden),
            },
            production,
        };
        if from.wrong.is_empty() {
            Ok(settings)
        } else {
            Err(WrongSettings(from.wrong))
        }
    }
}

/// Reads on after a mistake, so that all of them are named at once.
struct Reader<Find> {
    find: Find,
    wrong: Vec<String>,
}

impl<Find: Fn(&str) -> Option<String>> Reader<Find> {
    fn needed(&mut self, name: &str, bytes: usize) -> String {
        self.optional(name, bytes).unwrap_or_else(|| {
            if (self.find)(name).is_none() {
                self.wrong.push(format!("{name} is missing"));
            }
            String::new()
        })
    }

    fn optional(&mut self, name: &str, bytes: usize) -> Option<String> {
        let value = (self.find)(name)?;
        if value.len() >= bytes {
            return Some(value);
        }
        self.wrong.push(match bytes {
            1 => format!("{name} is empty"),
            _ => format!("{name} needs {bytes} bytes or more"),
        });
        None
    }

    /// Without its `http://`, `localhost:3000` is an address too, of the kind that `mailto:` is.
    fn address(&mut self, name: &str, usual: &str) -> Url {
        let web = |text: &str| {
            let address = Url::parse(text).ok();
            address.filter(|address| matches!(address.scheme(), "http" | "https"))
        };
        let given = (self.find)(name);
        web(given.as_deref().unwrap_or(usual)).unwrap_or_else(|| {
            self.wrong.push(format!("{name} is not a web address"));
            web(usual).expect("the addresses above are addresses")
        })
    }

    /// With one that cannot be read every refund and every dispute would be turned away, and nobody would know.
    fn webhook_secret(&mut self, name: &str) -> Option<String> {
        let secret = self.optional(name, 1)?;
        let key = STANDARD.decode(secret.strip_prefix("whsec_").unwrap_or(&secret));
        if key.is_ok_and(|key| !key.is_empty()) {
            return Some(secret);
        }
        self.wrong.push(format!("{name} is not the secret of a webhook"));
        None
    }

    fn switch(&mut self, name: &str) -> bool {
        match (self.find)(name).as_deref() {
            None | Some("on") => true,
            Some("off") => false,
            Some(_) => {
                self.wrong.push(format!("{name} is on or off"));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(given: &[(&str, &str)]) -> Result<Settings, WrongSettings> {
        Settings::read(
            |name| {
                given
                    .iter()
                    .find(|(known, _)| *known == name)
                    .map(|(_, value)| (*value).into())
            },
            true,
        )
    }
    const SECRET: &str = "ssssssssssssssssssssssssssssssss";

    #[test]
    fn the_three_settings_are_enough_and_the_rest_has_defaults() {
        let settings = read(&[
            ("DATABASE_URL", "postgres://db"),
            ("AIHAWK_SECRET", SECRET),
            ("TSENTA_API_KEY", "sk_1"),
        ])
        .unwrap();
        assert_eq!(settings.site_url.as_str(), "https://aihawk.app/");
        assert_eq!(settings.email.url.as_str(), "https://api.resend.com/");
        assert_eq!(settings.service.url.scheme(), "https");
        assert!(settings.chatgpt_plan_link && settings.claude_plan_link);
        assert_eq!((settings.cron_secret.clone(), settings.email.key.clone()), (None, None));
        assert!(!settings.payments.on_sale());
        assert!(!format!("{settings:?}").contains("sk_1"));
    }

    #[test]
    fn what_is_missing_or_wrong_is_named_all_of_it_at_once_and_no_value_is_shown() {
        let wrong = read(&[
            ("AIHAWK_SECRET", "too-short-secret"),
            ("TSENTA_API_KEY", ""),
            ("SITE_URL", "nowhere"),
            ("CRON_SECRET", "short"),
            ("CLAUDE_PLAN_LINK", "maybe"),
            ("EMAIL_API_URL", "localhost:3000"),
            ("PAYMENTS_WEBHOOK_SECRET", "whsec_no secret"),
        ]);
        assert_eq!(
            wrong.unwrap_err().to_string(),
            "The server's settings are wrong. DATABASE_URL is missing. AIHAWK_SECRET needs 32 bytes or more. \
             TSENTA_API_KEY is empty. SITE_URL is not a web address. CRON_SECRET needs 16 bytes or more. \
             CLAUDE_PLAN_LINK is on or off. EMAIL_API_URL is not a web address. \
             PAYMENTS_WEBHOOK_SECRET is not the secret of a webhook."
        );
    }
}
