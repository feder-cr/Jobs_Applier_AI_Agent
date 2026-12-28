//! The whole site in memory, with invented people, so that every page works without a server, a database or a key.
//! For development, tests and the people who review an app before a store takes it. Never part of the site people use.
//!
//! It answers through the traits of `contract`, as the server does, and plays along with these:
//!
//! | What you do                                              | What happens                                               |
//! | -------------------------------------------------------- | ---------------------------------------------------------- |
//! | Sign in with the code `12345678`                         | You are Ada Rossi, with applications in every state        |
//! | Sign in with an address that starts with `new`           | You are someone with nothing set up                        |
//! | Sign in with one that starts with `buyer`                | You are Ada with two packs, one of them partly refunded    |
//! | Sign in with one that starts with `nopacks`              | One application is left, on a site that sells no packs     |
//! | Use the code `00000000`, or any other                    | It has expired, or it is wrong and one try fewer is left   |
//! | Sign in as `many@` anything                              | Too many codes were asked for                              |
//! | Look for jobs in Atlantis or Narnia                      | The place is not known                                     |
//! | Look for jobs called `many` without signing in           | You searched too much, unless you sign in                  |
//! | Add any resume without signing in                        | It is read as Ada's, and each job says how it fits         |
//! | Approve the form of Tessera                              | The company changed its form, once                         |
//! | Approve the form of Oakline                              | It does not say whether it went, and is looked up          |
//! | Type letters as a salary                                 | The company's form does not take the answer                |
//! | Prepare a job at Fennel, Quill and Post or Ostrava Works | It cannot be reviewed, is closed, or should be tried later |
//! | Pay for a pack                                           | It is paid after a few seconds                             |
//! | Open the resume for `lst_005`                            | Ada's AI has proposed a resume for that job                |
//! | Write a name in Chinese on the resume                    | No template can print it, and the page names the letters   |
//! | Ask an AI for something without a resume                 | It says that there is none                                 |
//! | Sign in with an address that does not start with `new`   | Ada's laptop (ChatGPT) works, her desktop (Claude) is away |
//!
//! Time moves only when somebody looks: there is no timer. Everything is forgotten when the program ends.

mod ai;
mod applications;
mod forms;
mod jobs;
mod matches;
mod outside;
mod people;
mod person;
mod resumes;
mod reviews;
mod search;
mod seeds;

pub use outside::{Outside, Pretend};

use async_trait::async_trait;
use contract::{
    ApiError, ApiKey, Dollars, Extra, File, JobDetail, JobPage, JobSearch, ListingId, Offer, Offered, PersonApi,
    PublicApi, Reply, ResumeFacts, SignInId, SignInStarted, SignInVerifyInput, SignedIn, Visitor, WayOut,
};
use matches::{adas_facts, compare};
use person::Person;
use rules::links::SITE_URL;
use rules::offer::{FREE_APPLICATIONS, PRICE_CENTS, TERMS_VERSION, packs};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The site, as anyone sees it.
pub struct Invented {
    world: Arc<World>,
    people: Mutex<HashMap<String, Arc<Person>>>,
    /// Whoever looks around without signing in.
    visitor: Person,
    sign_ins: Mutex<HashMap<SignInId, SignIn>>,
}

/// What all of its people share.
struct World {
    outside: Box<dyn Outside>,
    /// The plans this site takes work from.
    offered: Offered,
}

struct SignIn {
    email: String,
    tries_left: i64,
}

const KEY: &str = "ahk_fake_";

fn refuse(status: u16, code: &str, message: &str) -> ApiError {
    ApiError::new(status, code, message)
}

/// Nothing here is half done when it panics, so what a broken test left behind can still be read.
fn open<T>(kept: &Mutex<T>) -> MutexGuard<'_, T> {
    kept.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Invented {
    pub fn new(outside: impl Outside + 'static, offered: Offered) -> Self {
        let outside = Box::new(outside);
        let world = Arc::new(World { outside, offered });
        Self {
            visitor: Person::new("new", world.clone()),
            world,
            people: Mutex::default(),
            sign_ins: Mutex::default(),
        }
    }

    fn person(&self, email: &str) -> Arc<Person> {
        let mut people = open(&self.people);
        let made = || Arc::new(Person::new(email, self.world.clone()));
        people.entry(email.to_owned()).or_insert_with(made).clone()
    }
}

/// The key carries the address, so that a browser stays signed in when the program starts again.
fn key_for(email: &str) -> ApiKey {
    let address: String = email.bytes().map(|byte| format!("{byte:02x}")).collect();
    ApiKey::new(format!("{KEY}{address}"))
}

fn email_in(key: &ApiKey) -> Option<String> {
    let address = key.secret().strip_prefix(KEY).filter(|address| !address.is_empty())?;
    let bytes = address.as_bytes().chunks(2).map(|two| {
        let two = std::str::from_utf8(two).ok()?;
        u8::from_str_radix(two, 16).ok()
    });
    String::from_utf8(bytes.collect::<Option<_>>()?).ok()
}

fn is_address(email: &str) -> bool {
    let has_dot = |site: &str| {
        site.split_once('.')
            .is_some_and(|(name, end)| !name.is_empty() && !end.is_empty())
    };
    let parts = email.split_once('@').filter(|(name, _)| !name.is_empty());
    !email.contains(char::is_whitespace) && parts.is_some_and(|(_, site)| has_dot(site))
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl PublicApi for Invented {
    async fn offer(&self) -> Reply<Offer> {
        Ok(Offer {
            free_applications: FREE_APPLICATIONS,
            price_cents: PRICE_CENTS,
            currency: Dollars::Usd,
            packs: packs(),
            packs_on_sale: true,
            terms_version: TERMS_VERSION.into(),
            terms_url: format!("{SITE_URL}/terms"),
            privacy_url: format!("{SITE_URL}/privacy"),
        })
    }

    async fn start_sign_in(&self, email: &str, _: &Visitor) -> Reply<SignInStarted> {
        if !is_address(email) {
            let words = "That does not look like an email address.";
            return Err(refuse(400, "invalid_email", words));
        }
        if email.starts_with("many@") {
            let words = "We sent several codes to this address already. Try again in an hour.";
            return Err(refuse(429, "too_many_codes", words));
        }
        let mut sign_ins = open(&self.sign_ins);
        let sign_in_id = SignInId::new(format!("00000000-0000-4000-8000-{:012}", sign_ins.len() + 1));
        let started = SignIn {
            email: email.into(),
            tries_left: 5,
        };
        sign_ins.insert(sign_in_id.clone(), started);
        let (name, site) = email.split_once('@').unwrap_or_default();
        Ok(SignInStarted {
            sign_in_id,
            sent_to: format!("{}***@{site}", name.chars().next().unwrap_or_default()),
            expires_in_seconds: 600,
        })
    }

    async fn verify_sign_in(&self, input: SignInVerifyInput, _: &Visitor) -> Reply<SignedIn> {
        let mut sign_ins = open(&self.sign_ins);
        let started = sign_ins
            .get_mut(&input.sign_in_id)
            .filter(|started| started.tries_left > 0);
        let Some(started) = started.filter(|_| *input.code != *"00000000") else {
            let words = "This code has expired. Ask for a new one.";
            return Err(refuse(410, "code_expired", words));
        };
        if *input.code != *"12345678" {
            started.tries_left -= 1;
            return Err(refuse(400, "wrong_code", "That is not the code we sent.").with(Extra {
                tries_left: Some(started.tries_left),
                ..Extra::default()
            }));
        }
        // It works once.
        started.tries_left = 0;
        let email = started.email.clone();
        let created = !open(&self.people).contains_key(&email);
        Ok(SignedIn {
            api_key: key_for(&email),
            key_id: self.person(&email).key_id().clone(),
            email,
            created,
        })
    }

    async fn signed_in(&self, key: &ApiKey) -> Reply<Option<Arc<dyn PersonApi>>> {
        Ok(email_in(key).map(|email| self.person(&email) as _))
    }

    async fn look_for_jobs(&self, search: JobSearch, resume: Option<ResumeFacts>, _: &Visitor) -> Reply<JobPage> {
        if search.title.iter().flatten().any(|title| **title == *"many") {
            let words = "You searched a lot in a short time. Try again in 60 seconds, or sign in to go on now.";
            return Err(refuse(429, "rate_limited", words).with(Extra {
                retry_after_seconds: Some(60),
                ..Extra::default()
            }));
        }
        let mut page = self.visitor.state().search_jobs(search);
        if let Some(resume) = resume {
            compare(&resume, &mut page.jobs);
        }
        Ok(page)
    }

    async fn look_at_job(&self, id: &ListingId, resume: Option<ResumeFacts>, _: &Visitor) -> Reply<JobDetail> {
        let mut detail = self.visitor.state().job(id)?;
        if let Some(resume) = resume {
            compare(&resume, [&mut detail.job]);
        }
        Ok(detail)
    }

    async fn look_elsewhere(&self, search: JobSearch, _: &Visitor) -> Reply<Vec<WayOut>> {
        Ok(self.visitor.state().ways_out(&search))
    }

    async fn read_resume(&self, file: File, _: &Visitor) -> Reply<ResumeFacts> {
        // Refused as an upload is, and then forgotten.
        Person::new("new", self.world.clone()).state().put_resume(file)?;
        Ok(adas_facts())
    }
}
