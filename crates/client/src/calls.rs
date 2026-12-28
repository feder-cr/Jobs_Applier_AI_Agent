//! Every address of the API, once: what goes there, what comes back, and whether it may be asked twice.

use contract::*;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::marker::PhantomData;
use std::time::Duration;

/// Longer than any answer takes. A resume goes up over slow lines too.
const PATIENCE: Duration = Duration::from_secs(60);
const UPLOAD: Duration = Duration::from_secs(600);
/// The site holds this call for up to 25 seconds while there is no work.
const NEXT: Duration = Duration::from_secs(40);

/// A call whose answer is a `T`. `()` is an answer with nothing in it, and `Vec<u8>` a file.
#[derive(Debug, Clone)]
pub struct Call<T> {
    pub(crate) method: Method,
    pub(crate) path: String,
    pub(crate) query: Vec<(String, String)>,
    pub(crate) body: Body,
    pub(crate) is_repeatable: bool,
    /// It sends something to an employer or starts a payment.
    pub(crate) commits: bool,
    pub(crate) patience: Duration,
    answer: PhantomData<fn() -> T>,
}

#[derive(Debug, Clone)]
pub(crate) enum Body {
    Nothing,
    Json(Value),
    Pdf { bytes: Vec<u8>, name: String },
}

impl<T> Call<T> {
    fn new(method: Method, path: impl Into<String>) -> Self {
        Self {
            is_repeatable: method != Method::POST,
            method,
            path: path.into(),
            query: Vec::new(),
            body: Body::Nothing,
            commits: false,
            patience: PATIENCE,
            answer: PhantomData,
        }
    }

    fn get(path: impl Into<String>) -> Self {
        Self::new(Method::GET, path)
    }

    fn post(path: impl Into<String>, body: Value) -> Self {
        Self::new(Method::POST, path).with(body)
    }

    fn with(self, body: Value) -> Self {
        Self {
            body: Body::Json(body),
            ..self
        }
    }

    /// What is asked for stands in the address, and a list is its name once for each.
    fn asking(self, given: &impl Serialize) -> Self {
        let word = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        let mut query = Vec::new();
        for (name, value) in json!(given).as_object().into_iter().flatten() {
            match value {
                Value::Array(several) => query.extend(several.iter().map(|one| (name.clone(), word(one)))),
                one => query.push((name.clone(), word(one))),
            }
        }
        Self { query, ..self }
    }

    fn committing(self) -> Self {
        Self { commits: true, ..self }
    }
}

/// What JavaScript's `encodeURIComponent` leaves as it is and every server reads the same.
const PLAIN: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

fn encoded(text: &str) -> String {
    utf8_percent_encode(text, PLAIN).to_string()
}

/// An id may be whatever somebody typed: it cannot reach another address.
fn path(parts: &[&str]) -> String {
    let encoded = parts.iter().map(|part| match *part {
        // An address loses these two on its way, also when they are encoded.
        "." | ".." => "%20".into(),
        part => encoded(part),
    });
    encoded.map(|part| format!("/{part}")).collect()
}

/// A list on its own is never an answer: it stands in an object under its name.
#[derive(Debug, Clone, Deserialize)]
pub struct Keys {
    pub keys: Vec<DeviceKey>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Purchases {
    pub purchases: Vec<Purchase>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Tailored {
    pub tailored: Vec<TailoredResume>,
}

// Signing in, and the account.

pub fn offer() -> Call<Offer> {
    Call::get("")
}

pub fn start_sign_in(email: &str) -> Call<SignInStarted> {
    Call::post("/sign-in/start", json!({ "email": email }))
}

pub fn verify_sign_in(id: &SignInId, code: &str, device: &str) -> Call<SignedIn> {
    let body = json!({ "signInId": id, "code": code, "acceptTerms": true, "device": device });
    Call::post("/sign-in/verify", body)
}

pub fn account() -> Call<Account> {
    Call::get("/account")
}

pub fn keys() -> Call<Keys> {
    Call::get("/keys")
}

pub fn revoke_key(key: &KeyId) -> Call<()> {
    Call::new(Method::DELETE, path(&["keys", key.as_str()]))
}

/// Nothing comes back when all of it is gone.
pub fn delete_data() -> Call<Option<Deleted>> {
    Call::new(Method::DELETE, "/data")
}

// The person.

pub fn profile() -> Call<Profile> {
    Call::get("/profile")
}

pub fn update_profile(patch: &ProfilePatch) -> Call<Profile> {
    Call::new(Method::PATCH, "/profile").with(json!(patch))
}

pub fn put_resume(file: File) -> Call<ResumeUploaded> {
    Call {
        body: Body::Pdf {
            bytes: file.bytes,
            name: encoded(&file.file_name),
        },
        patience: UPLOAD,
        ..Call::new(Method::PUT, "/resume")
    }
}

pub fn resume() -> Call<Vec<u8>> {
    Call::get("/resume")
}

pub fn delete_resume() -> Call<()> {
    Call::new(Method::DELETE, "/resume")
}

pub fn draft() -> Call<ResumeDraft> {
    Call::get("/resume/draft")
}

pub fn read_upload() -> Call<ResumeDraft> {
    Call::new(Method::POST, "/resume/draft/read-upload")
}

pub fn save_draft(draft: &ResumeDraftInput) -> Call<ResumeDraft> {
    Call::new(Method::PUT, "/resume/draft").with(json!(draft))
}

pub fn render(draft: &ResumeDraftInput) -> Call<Vec<u8>> {
    Call::post("/resume/render", json!(draft))
}

pub fn use_draft() -> Call<ResumeUploaded> {
    Call::new(Method::POST, "/resume/draft/use")
}

pub fn tailored() -> Call<Tailored> {
    Call::get("/resume/tailored")
}

pub fn propose(listing: &ListingId, document: &ResumeDocument) -> Call<TailoredResume> {
    let path = path(&["resume", "tailored", listing.as_str()]);
    Call::new(Method::PUT, path).with(json!({ "document": document }))
}

pub fn approve_tailored(listing: &ListingId, document: &ResumeDocument) -> Call<TailoredResume> {
    let path = path(&["resume", "tailored", listing.as_str(), "approve"]);
    Call::post(path, json!({ "document": document }))
}

pub fn delete_tailored(listing: &ListingId) -> Call<()> {
    Call::new(Method::DELETE, path(&["resume", "tailored", listing.as_str()]))
}

pub fn render_tailored(listing: &ListingId) -> Call<Vec<u8>> {
    Call::get(path(&["resume", "tailored", listing.as_str(), "pdf"]))
}

// The jobs.

/// With nothing to look for it is the search the person saved, which is the site's to know.
pub fn jobs(search: &JobSearch) -> Call<JobPage> {
    Call::get("/jobs").asking(search)
}

pub fn job(listing: &ListingId) -> Call<JobDetail> {
    Call::get(path(&["jobs", listing.as_str()]))
}

pub fn save_scores(scores: &[JobScore]) -> Call<Saved> {
    Call::new(Method::PUT, "/scores").with(json!({ "scores": scores }))
}

// The applications.

/// The same request id again is the same applications, so this can be asked twice.
pub fn apply(input: &ApplyInput) -> Call<ApplyResult> {
    Call {
        is_repeatable: true,
        ..Call::post("/applications", json!(input)).committing()
    }
}

pub fn applications(list: &ApplicationList) -> Call<ApplicationPage> {
    Call::get("/applications").asking(list)
}

pub fn application(id: &ApplicationId) -> Call<ApplicationDetail> {
    Call::get(path(&["applications", id.as_str()]))
}

pub fn answer(id: &ApplicationId, input: &AnswersInput) -> Call<Application> {
    Call::post(path(&["applications", id.as_str(), "answers"]), json!(input)).committing()
}

pub fn review(id: &ApplicationId) -> Call<Review> {
    Call::get(path(&["applications", id.as_str(), "review"]))
}

pub fn save_review_draft(id: &ApplicationId, input: &ReviewDraftInput) -> Call<()> {
    Call::new(Method::PUT, path(&["applications", id.as_str(), "review", "draft"])).with(json!(input))
}

/// Sends the application. `input` names the form the person read: another one is refused.
pub fn approve(id: &ApplicationId, input: &ReviewDraftInput) -> Call<Application> {
    Call::post(path(&["applications", id.as_str(), "review", "approve"]), json!(input)).committing()
}

pub fn reject(id: &ApplicationId, review: &ReviewId) -> Call<Application> {
    let path = path(&["applications", id.as_str(), "review", "reject"]);
    Call::post(path, json!({ "reviewId": review })).committing()
}

pub fn save_answer_drafts(id: &ApplicationId, drafts: &[ProposedAnswer]) -> Call<Saved> {
    Call::new(Method::PUT, path(&["applications", id.as_str(), "drafts"])).with(json!({ "drafts": drafts }))
}

// The mail, and the packs.

pub fn inbox(page: &PageInput) -> Call<MessagePage> {
    Call::get("/inbox").asking(page)
}

pub fn message(id: &MessageId) -> Call<MessageDetail> {
    Call::get(path(&["inbox", id.as_str()]))
}

pub fn start_purchase(input: &PurchaseInput) -> Call<StartedPurchase> {
    Call::post("/purchases", json!(input)).committing()
}

pub fn purchase(id: &PurchaseId) -> Call<Purchase> {
    Call::get(path(&["purchases", id.as_str()]))
}

pub fn purchases() -> Call<Purchases> {
    Call::get("/purchases")
}

// The person's own AI.

pub fn ai() -> Call<AiStatus> {
    Call::get("/ai")
}

pub fn forget_computer(id: &ComputerId) -> Call<AiStatus> {
    Call::new(Method::DELETE, path(&["ai", "computers", id.as_str()]))
}

pub fn start_task(input: &AiTaskInput) -> Call<AiTask> {
    Call::post("/ai/tasks", json!(input))
}

pub fn task(id: &TaskId) -> Call<AiTask> {
    Call::get(path(&["ai", "tasks", id.as_str()]))
}

// The work of a linked computer. Each is made once: whoever makes them goes on trying for as long as the person wants, and
// not for a few seconds.

pub fn start_link(device: &str) -> Call<LinkStarted> {
    Call::post("/link/start", json!({ "device": device }))
}

pub fn poll_link(secret: &LinkSecret) -> Call<LinkPolled> {
    Call::post("/link/poll", json!({ "secret": secret }))
}

pub fn greet_link(hello: &LinkHello) -> Call<()> {
    let mut body = json!(hello);
    if hello.plan == AiPlan::Chatgpt {
        // A site from before there were two plans asks for this shape, and a newer one leaves it.
        body["chatgpt"] = json!(hello.state);
    }
    Call::post("/link/hello", body)
}

/// Work for this computer, or null when none came. It may be of a kind that this program does not know: the id is read
/// first, so that such a task can be given back.
pub fn next_task() -> Call<Value> {
    Call {
        is_repeatable: false,
        patience: NEXT,
        ..Call::get("/link/next")
    }
}

pub fn finish_task(id: &TaskId, result: &TaskResult) -> Call<AiTask> {
    Call::post(path(&["link", "tasks", id.as_str(), "result"]), json!(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resume_has_time_to_go_up_a_slow_line_and_work_is_waited_for_longer_than_the_site_holds_it() {
        let resume = File {
            bytes: vec![0; MAX_RESUME_BYTES],
            file_name: "a.pdf".into(),
        };
        // 4 MB at 100 kbit/s.
        assert!(put_resume(resume).patience > Duration::from_secs(336));
        assert!(next_task().patience > Duration::from_secs(25 + 5));
        assert_eq!(account().patience, PATIENCE);
    }
}
