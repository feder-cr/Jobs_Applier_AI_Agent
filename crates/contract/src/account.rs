//! The offer, signing in, the account, and packs.

use crate::ids::{ApiKey, KeyId, PurchaseId, SignInId};
use crate::shape::{names, shape};
use crate::text::Typed;
use crate::time::Time;
use crate::values::Yes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

names! {
    /// Money is in one currency.
    Dollars { Usd = "usd" }
    /// What a person has to add before the first application.
    MissingPart { Resume = "resume", Details = "details" }
    PurchaseStatus { Pending = "pending", Paid = "paid", Refunded = "refunded" }
}

shape! {
    Pack { applications: i64, amount_cents: i64 }

    Offer {
        free_applications: i64,
        price_cents: i64,
        currency: Dollars,
        packs: Vec<Pack>,
        /// False while this site has no checkout.
        packs_on_sale: bool,
        terms_version: String,
        terms_url: String,
        privacy_url: String,
    }

    SignInStart { #[garde(dive)] email: Typed<3, 254> }

    SignInStarted { sign_in_id: SignInId, sent_to: String, expires_in_seconds: i64 }

    SignInVerifyInput {
        #[garde(custom(crate::values::uuid))]
        #[schemars(extend("format" = "uuid"))]
        sign_in_id: SignInId,
        #[garde(dive)]
        code: Typed<4, 12>,
        accept_terms: Yes,
        /// What the person reads in the list of their devices.
        #[garde(dive)]
        device: Typed<1, 60>,
    }

    SignedIn { api_key: ApiKey, key_id: KeyId, email: String, created: bool }

    Ready {
        resume: bool,
        details: bool,
        missing: Vec<MissingPart>,
        /// The work and education in an uploaded PDF. Forms get them in fields of their own once the person has looked at them,
        /// and applying does not wait for that. A server from before says nothing of it.
        #[serde(default)]
        #[schemars(!default)]
        to_check: bool,
    }

    ApplicationsLeft { free: i64, paid: i64, total: i64 }

    Account {
        email: String,
        applications_left: ApplicationsLeft,
        has_bought: bool,
        price_cents: i64,
        packs: Vec<Pack>,
        packs_on_sale: bool,
        ready: Ready,
    }

    DeviceKey { key_id: KeyId, device: String, created_at: Time, last_used_at: Time | null, current: bool }

    /// `done` is false while something of theirs is still being sent. The rest is deleted right after, by itself.
    Deleted { done: bool }

    PurchaseInput { applications: PackSize }

    Purchase {
        purchase_id: PurchaseId,
        status: PurchaseStatus,
        applications: i64,
        /// How many of them a refund took off the account. It takes none that were used already.
        taken_back: i64,
        amount_cents: i64,
        created_at: Time,
        paid_at: Time | null,
    }

    StartedPurchase { #[serde(flatten)] purchase: Purchase, checkout_url: String }
}

/// How many applications a pack has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "i64", into = "i64")]
#[schemars(with = "i64", description = "")]
pub enum PackSize {
    Hundred,
    TwoHundredFifty,
    Thousand,
}

impl PackSize {
    pub const ALL: [Self; 3] = [Self::Hundred, Self::TwoHundredFifty, Self::Thousand];

    pub fn applications(self) -> i64 {
        match self {
            Self::Hundred => 100,
            Self::TwoHundredFifty => 250,
            Self::Thousand => 1000,
        }
    }
}

impl From<PackSize> for i64 {
    fn from(size: PackSize) -> Self {
        size.applications()
    }
}

impl TryFrom<i64> for PackSize {
    type Error = &'static str;

    fn try_from(applications: i64) -> Result<Self, Self::Error> {
        let known = Self::ALL.into_iter().find(|size| size.applications() == applications);
        known.ok_or("There is no pack of this size.")
    }
}
