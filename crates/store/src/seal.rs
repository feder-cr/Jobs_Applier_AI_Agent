//! Sealing: what one version of the site seals or hashes, the other opens and finds.
//!
//! A sealed value is one byte for the way of sealing, 12 bytes of nonce, 16 bytes of tag, and then the data, encrypted
//! with AES-256-GCM.
use std::fmt;
use std::sync::LazyLock;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use regex::Regex;
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::db::PersonId;

const VERSION: u8 = 1; // so that the way of sealing can change one day
const NONCE: usize = 12;
const TAG: usize = 16;

/// What a value is sealed as. Each purpose has a key of its own, so one never opens as another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Details,
    Resume,
    /// The last event of an application.
    Event,
    /// The body an application is sent with.
    Request,
    /// The form as it was approved or sent, in words.
    Answers,
    /// Edits of a form, and the form they were made on.
    Review,
    Inbox,
    ResumeDraft,
    BuiltResume,
    /// What the resume in use says that jobs are compared with.
    ResumeFacts,
    TailoredResume,
    TailoredPdf,
    Score,
    AnswerDraft,
    JobsCursor,
    OauthClient,
}

impl Purpose {
    const fn name(self) -> &'static str {
        match self {
            Self::Details => "details",
            Self::Resume => "resume",
            Self::Event => "event",
            Self::Request => "request",
            Self::Answers => "answers",
            Self::Review => "review",
            Self::Inbox => "inbox",
            Self::ResumeDraft => "resume-draft",
            Self::BuiltResume => "built-resume",
            Self::ResumeFacts => "resume-facts",
            Self::TailoredResume => "tailored-resume",
            Self::TailoredPdf => "tailored-pdf",
            Self::Score => "score",
            Self::AnswerDraft => "answer-draft",
            Self::JobsCursor => "jobs-cursor",
            Self::OauthClient => "oauth-client",
        }
    }
}

/// Whom a sealed value belongs to. Copied into another person's row it is worthless.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Person(PersonId),
    /// For what is about no person, like the name of an app.
    Nobody,
}

impl From<PersonId> for Owner {
    fn from(person: PersonId) -> Self {
        Self::Person(person)
    }
}

impl Owner {
    fn name(self) -> String {
        match self {
            Self::Person(person) => person.to_string(),
            Self::Nobody => String::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("This is not a sealed value.")]
    NotSealed,
    #[error("This was changed, sealed for something or someone else, or sealed with another AIHAWK_SECRET.")]
    DoesNotOpen,
    #[error("What was sealed is not what was looked for.")]
    Strange(#[from] serde_json::Error),
}

/// `AIHAWK_SECRET`. It never shows in a log.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl Secret {
    pub fn new(secret: impl Into<String>) -> Self {
        Self(Zeroizing::new(secret.into()))
    }

    fn key_for(&self, purpose: &str) -> Zeroizing<[u8; 32]> {
        let mut key = Zeroizing::new([0; 32]);
        hkdf::Hkdf::<Sha256>::new(None, self.0.as_bytes())
            .expand(format!("aihawk/{VERSION}/{purpose}").as_bytes(), &mut *key)
            .expect("32 bytes are fewer than the 8,160 one secret gives");
        key
    }

    fn cipher_for(&self, purpose: Purpose) -> Aes256Gcm {
        Aes256Gcm::new_from_slice(&*self.key_for(purpose.name())).expect("the key has 32 bytes")
    }

    /// Encrypts something for the one it belongs to. It opens only with the same purpose and the same owner.
    pub fn seal(&self, purpose: Purpose, owner: impl Into<Owner>, plain: impl AsRef<[u8]>) -> Vec<u8> {
        let nonce: [u8; NONCE] = rand::random();
        let owner = owner.into().name();
        let mut sealed = self
            .cipher_for(purpose)
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: plain.as_ref(),
                    aad: owner.as_bytes(),
                },
            )
            .expect("nothing here is as long as the 64 GB one nonce is good for");
        // The library puts the tag at the end, and our format has it before the data.
        let tag = sealed.split_off(sealed.len() - TAG);
        [&[VERSION][..], &nonce, &tag, &sealed].concat()
    }

    pub fn open(&self, purpose: Purpose, owner: impl Into<Owner>, sealed: &[u8]) -> Result<Vec<u8>, OpenError> {
        let Some((&[VERSION], rest)) = sealed.split_first_chunk() else {
            return Err(OpenError::NotSealed);
        };
        let (nonce, rest) = rest.split_first_chunk::<NONCE>().ok_or(OpenError::NotSealed)?;
        let (tag, data) = rest.split_first_chunk::<TAG>().ok_or(OpenError::NotSealed)?;
        let owner = owner.into().name();
        self.cipher_for(purpose)
            .decrypt(
                &Nonce::from(*nonce),
                Payload {
                    msg: &[data, tag].concat(),
                    aad: owner.as_bytes(),
                },
            )
            .map_err(|_| OpenError::DoesNotOpen)
    }

    pub fn seal_json(&self, purpose: Purpose, owner: impl Into<Owner>, value: &impl Serialize) -> Vec<u8> {
        let json = serde_json::to_vec(value).expect("our own types have only names as keys, and nothing that fails");
        self.seal(purpose, owner, json)
    }

    pub fn open_json<T: DeserializeOwned>(
        &self,
        purpose: Purpose,
        owner: impl Into<Owner>,
        sealed: &[u8],
    ) -> Result<T, OpenError> {
        let json = self.open(purpose, owner, sealed)?;
        Ok(serde_json::from_slice(&json).or_else(|_| serde_json::from_str(&whole_letters(&json)))?)
    }

    /// For an emailed code. Eight digits can be guessed: without the secret a copy of the database does not tell them.
    pub fn sign_in_hash(&self, value: &str) -> [u8; 32] {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&*self.key_for("sign-in")).expect("any length will do");
        mac.update(value.as_bytes());
        mac.finalize().into_bytes().into()
    }
}

/// JavaScript cuts a text also through the middle of a letter, and writes the half that stays as an escape. Rust has no
/// such text, so the half goes too. Neither version writes a whole letter that way.
fn whole_letters(json: &[u8]) -> String {
    static HALF: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(\\\\)|\\ud[89a-f][0-9a-f]{2}").expect("the pattern is a constant"));
    HALF.replace_all(&String::from_utf8_lossy(json), "$1").into_owned()
}

/// 256 random bits in letters that fit a header and an address.
pub fn random_secret() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

/// For secrets made by `random_secret`: nobody can guess 256 random bits, so a slow password hash would add nothing.
pub fn hash_secret(secret: impl AsRef<[u8]>) -> [u8; 32] {
    Sha256::digest(secret).into()
}

/// Compares two secrets in a time that says nothing about where they differ, nor how long they are.
pub fn same_secret(one: &str, other: &str) -> bool {
    hash_secret(one).ct_eq(&hash_secret(other)).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn jane() -> PersonId {
        PersonId(Uuid::from_u128(1))
    }
    fn secret() -> Secret {
        Secret::new(random_secret())
    }

    #[test]
    fn what_was_sealed_opens_again_text_and_bytes() {
        let secret = secret();
        let pdf: Vec<u8> = (0..50_000).map(|_| rand::random()).collect();
        for plain in ["Zoë, 東京".as_bytes(), b"", &pdf] {
            assert_eq!(
                secret
                    .open(Purpose::Resume, jane(), &secret.seal(Purpose::Resume, jane(), plain))
                    .unwrap(),
                plain
            );
        }
        let names = secret.seal_json(Purpose::OauthClient, Owner::Nobody, &["App", "https://a.example"]);
        let opened: Vec<String> = secret.open_json(Purpose::OauthClient, Owner::Nobody, &names).unwrap();
        assert_eq!(opened, ["App", "https://a.example"]);
        assert!(matches!(
            secret.open_json::<u8>(Purpose::OauthClient, Owner::Nobody, &names),
            Err(OpenError::Strange(_))
        ));
    }

    /// `{"reason":"Good \ud83e...","other":"\udd85 \\ud83e 🦅 \ud800"}`, as the site sealed it before it was in Rust, under 32
    /// times `s`.
    #[test]
    fn half_a_letter_that_javascript_cut_does_not_keep_the_rest_from_opening() {
        let sealed = "AdjM/f/1U7Adf/jaWP4Wf9cTDTUWRBZQTgLu9yVptDRgYW+gxEoQUFOZgs2nO9VIkgIjck92rQ5nx5UGZ6KeVSCg4sPcKm9FEEoFOtJ\
            c3mFrZwouzVKmA8z1H5Bv";
        let sealed = base64::engine::general_purpose::STANDARD.decode(sealed).unwrap();
        let opened: serde_json::Value = Secret::new("s".repeat(32))
            .open_json(Purpose::Score, jane(), &sealed)
            .unwrap();
        assert_eq!(
            opened,
            serde_json::json!({ "reason": "Good ...", "other": r" \ud83e 🦅 " })
        );
    }

    /// Each was sealed by the site before it was in Rust, under a secret of 32 times `s`, and holds its purpose's name.
    #[test]
    fn what_was_sealed_before_opens_whatever_it_is() {
        let secret = Secret::new("s".repeat(32));
        for (purpose, owner, name, sealed) in [
            (
                Purpose::Details,
                jane().into(),
                "details",
                "ASe-YrDZQ1SmKVotPGlA8pwNbmMw8hPBUnznfTHqpRJMomB4",
            ),
            (
                Purpose::Resume,
                jane().into(),
                "resume",
                "Af0wxLlQRPWzQZ8YscQFoRnoO_GIYyOCG0YqU7UA9V_3Ixw",
            ),
            (
                Purpose::Event,
                jane().into(),
                "event",
                "AQxLJxOiheXa-6H1p1K4KFF22MrLSlVjmBqhRA-vA843wA",
            ),
            (
                Purpose::Request,
                jane().into(),
                "request",
                "ATRGrSC8Zqdnx7QwY1nTg339298rx4D7cWEHcfC-0ALhWqah",
            ),
            (
                Purpose::Answers,
                jane().into(),
                "answers",
                "Aaf4-3Z7RaHN-Q9NHMV8iA-0tP1_rkDB1F5gjG10C1PwqlPj",
            ),
            (
                Purpose::Review,
                jane().into(),
                "review",
                "AYrhlvHHeVP4D4B7iJ5QRDlViiUwb8SY2zI8V2jMhJIlXXE",
            ),
            (
                Purpose::Inbox,
                jane().into(),
                "inbox",
                "AaBauMi_l-0QRqpvgRcW9uZpbUxv2C77uj0sy9y5WAmX2w",
            ),
            (
                Purpose::ResumeDraft,
                jane().into(),
                "resume-draft",
                "AQhl21sL3sK72c_ABVmONhouDLaf19JZYkYxHh-mRPndefHHxVdCNuY",
            ),
            (
                Purpose::BuiltResume,
                jane().into(),
                "built-resume",
                "AbTcT4a5DrXhAuiFL2Rj5ya_Iz8-YcQRSfZBrRzQYy_6h8Geb39bkoE",
            ),
            (
                Purpose::TailoredResume,
                jane().into(),
                "tailored-resume",
                "AV8zvBuBFO7Nndi7p97KvzWrOkQTWZi1UuRAo6_C5ye41qdQTge02k8ROkg",
            ),
            (
                Purpose::TailoredPdf,
                jane().into(),
                "tailored-pdf",
                "AeSyjVu92YM9z9z4CtYaXW0aLigeuDdTPnCBQ7OS4SFGMyOqOmefUVg",
            ),
            (
                Purpose::Score,
                jane().into(),
                "score",
                "AawbmYpLjh0ofiECGt8MTGR47EURIhwtLpA9BxuNikiAzg",
            ),
            (
                Purpose::AnswerDraft,
                jane().into(),
                "answer-draft",
                "AaOoEjHTpwqWpXHbWTyyH3XYF0LvJUVK2pk39X_ChkuHcS7Z4ZkFUog",
            ),
            (
                Purpose::JobsCursor,
                jane().into(),
                "jobs-cursor",
                "AQZc3xS4O2796j_foHSuxsj2ffibFgenUWTt9ZB8dvDRy7zuYMOXOQ",
            ),
            (
                Purpose::OauthClient,
                Owner::Nobody,
                "oauth-client",
                "AVurv_4vSpMtPx_7Lhyop2NaZk6Yka5L-joIQ_R6m-Wgz_wbuphcsPo",
            ),
        ] {
            let sealed = URL_SAFE_NO_PAD.decode(sealed).unwrap();
            assert_eq!(secret.open(purpose, owner, &sealed).unwrap(), name.as_bytes());
        }
        let known = |hash: [u8; 32]| URL_SAFE_NO_PAD.encode(hash);
        assert_eq!(
            known(secret.sign_in_hash("12345678")),
            "pvXF_RukSifyBQiofO8LNePe11j9gHYGKQki6Lj0Qdo"
        );
        assert_eq!(
            known(hash_secret("ah_test")),
            "-dXuIs3cOlMRCQmNDAZcT9O5V0SUJ4BABJ3SvFxEaF4"
        );
    }

    #[test]
    fn it_opens_for_its_owner_and_its_purpose_only() {
        let secret = secret();
        let sealed = secret.seal(Purpose::Details, jane(), "secret");
        let john = PersonId(Uuid::from_u128(2));
        assert!(matches!(
            secret.open(Purpose::Details, john, &sealed),
            Err(OpenError::DoesNotOpen)
        ));
        assert!(matches!(
            secret.open(Purpose::Details, Owner::Nobody, &sealed),
            Err(OpenError::DoesNotOpen)
        ));
        assert!(matches!(
            secret.open(Purpose::Resume, jane(), &sealed),
            Err(OpenError::DoesNotOpen)
        ));
    }

    #[test]
    fn a_change_to_any_part_of_it_is_noticed() {
        let secret = secret();
        let sealed = secret.seal(Purpose::Details, jane(), "secret");
        for at in 0..sealed.len() {
            let mut changed = sealed.clone();
            changed[at] ^= 1;
            assert!(secret.open(Purpose::Details, jane(), &changed).is_err(), "byte {at}");
        }
        for short in [0, 1, 20] {
            assert!(matches!(
                secret.open(Purpose::Details, jane(), &sealed[..short]),
                Err(OpenError::NotSealed)
            ));
        }
    }

    #[test]
    fn the_same_text_never_seals_to_the_same_bytes_and_shows_nowhere_in_them() {
        let secret = secret();
        let [one, other] = [(); 2].map(|()| secret.seal(Purpose::Details, jane(), "secret"));
        assert_ne!(one, other);
        assert!(!one.windows(6).any(|bytes| bytes == b"secret"));
    }

    #[test]
    fn another_secret_opens_nothing() {
        let sealed = secret().seal(Purpose::Details, jane(), "secret");
        assert!(matches!(
            secret().open(Purpose::Details, jane(), &sealed),
            Err(OpenError::DoesNotOpen)
        ));
    }

    #[test]
    fn secrets_of_any_length_can_be_compared() {
        assert!(same_secret("abc", "abc"));
        for (one, other) in [("abc", "abd"), ("abc", "abcd"), ("", "abc")] {
            assert!(!same_secret(one, other) && !same_secret(other, one));
        }
    }

    #[test]
    fn the_secret_never_shows_in_a_log() {
        assert_eq!(format!("{:?}", Secret::new("s".repeat(32))), "Secret(..)");
    }
}
