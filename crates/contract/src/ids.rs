//! What things are called. Each kind of id is a type of its own, so that none is handed in where another belongs.

use garde::rules::length::chars::HasChars;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::borrow::Borrow;
use std::fmt;

macro_rules! ids {
    ($($(#[$about:meta])* $name:ident)*) => { $(
        $(#[$about])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
        #[serde(transparent)]
        #[schemars(inline, description = "")]
        pub struct $name(String);

        impl $name {
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }

            pub fn into_string(self) -> String {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
                to.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        /// So that a map by id can be asked with a text.
        impl Borrow<str> for $name {
            fn borrow(&self) -> &str {
                &self.0
            }
        }

        impl From<String> for $name {
            fn from(id: String) -> Self {
                Self(id)
            }
        }

        impl From<&str> for $name {
            fn from(id: &str) -> Self {
                Self(id.to_owned())
            }
        }

        impl HasChars for $name {
            fn num_chars(&self) -> usize {
                self.0.chars().count()
            }
        }
    )* };
}

ids! {
    /// One attempt to sign in. A UUID.
    SignInId
    /// A device or program that is signed in.
    KeyId
    /// An open job.
    ListingId
    /// The person's one yes to a set of jobs. A UUID they make, so that a repeat is known as one.
    RequestId
    ApplicationId
    /// Exactly one version of a filled-in form.
    ReviewId
    /// A line of the form in a review.
    FieldId
    /// A question the employer still asks outside a review.
    QuestionId
    MessageId
    PurchaseId
    /// A computer that is linked to do the thinking.
    ComputerId
    TaskId
}

impl KeyId {
    /// This device, whichever it is.
    pub const CURRENT: &str = "current";
}

/// The key a program signs in with. It is as good as a password, so it does not show itself in a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(inline, description = "")]
pub struct ApiKey(String);

impl ApiKey {
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// The key itself, for the one header or file it belongs in.
    pub fn secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str("ApiKey(…)")
    }
}
