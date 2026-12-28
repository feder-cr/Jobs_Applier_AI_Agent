//! AIHawk's site as the tests see it: one invented person, invented jobs and an invented company's form, all in memory. It
//! answers in the shapes of the contract and keeps every call.

use crate::wire::{Asked, Said, serve};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

pub const KEY: &str = "ahk_test_abcdefgh1234";
pub const LINK_KEY: &str = "ahk_link_abcdefgh1234";
pub const CODE: &str = "12345678";
pub const PDF: &[u8] = b"%PDF-1.4\n%invented\n";
pub const ADDRESS: &str = "jane.doe@inbox.example.com";
const NOW: &str = "2026-12-23T10:00:00.000Z";
const LATER: &str = "2026-12-30T10:00:00.000Z";
const COMPANIES: [&str; 8] = [
    "Northwind Robotics",
    "Harbor Analytics",
    "Juniper Labs",
    "Cobalt Freight",
    "Maple Health",
    "Quarry Bank",
    "Tidewater Energy",
    "Lantern Media",
];
const ROLES: [&str; 5] = [
    "Backend Engineer",
    "Platform Engineer",
    "Data Engineer",
    "Software Engineer, Payments",
    "Site Reliability Engineer",
];

/// What the site does once in place of what it would.
#[derive(Clone)]
pub enum Instead {
    Lost,
    /// The call is done all the same, and only its answer is lost.
    DoneAndLost,
    Says(Said),
}

pub struct Call {
    pub method: String,
    pub path: String,
    pub query: String,
    pub body: Vec<u8>,
}

impl Call {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }
}

pub struct State {
    pub calls: Vec<Call>,
    /// The key that is good.
    pub key: String,
    pub left: i64,
    pub on_sale: bool,
    pub details: Value,
    pub search: Value,
    pub resume: Value,
    pub pdf: Vec<u8>,
    /// Where companies write to: made with the first application.
    pub address: Value,
    pub jobs: Vec<Value>,
    pub unknown_places: Value,
    pub applications: Vec<Value>,
    requests: HashMap<String, Value>,
    pub forms: HashMap<String, Value>,
    /// What a job is refused with, by its id.
    pub refused: HashMap<String, String>,
    pub messages: Vec<Value>,
    pub purchases: Vec<Value>,
    /// How many looks at a purchase before the person has paid in their browser.
    pub looks: i64,
    pub instead: HashMap<String, VecDeque<Instead>>,
    /// What applying meets once some of a long list was taken.
    pub after_the_first_part: Vec<Instead>,
    pub is_linked: bool,
    /// How often a linked computer asks before the person types its code.
    pub polls: i64,
    /// The plans and states of each hello.
    pub greeted: Vec<(String, String)>,
    pub offered: Vec<&'static str>,
    pub tasks: VecDeque<Value>,
    in_hand: BTreeMap<String, Value>,
    pub results: BTreeMap<String, Value>,
}

pub struct Site {
    pub base: String,
    state: Arc<Mutex<State>>,
}

impl Site {
    /// Of a person who has all that an application needs.
    pub fn new() -> Self {
        let state = Arc::new(Mutex::new(State::new()));
        let kept = Arc::clone(&state);
        let base = serve(move |asked| kept.lock().unwrap().hear(asked));
        Self {
            base: format!("{base}/api/v1"),
            state,
        }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn page(&self) -> &str {
        self.base.trim_end_matches("/api/v1")
    }

    pub fn instead(&self, call: &str, what: impl IntoIterator<Item = Instead>) {
        self.state().instead.insert(call.into(), what.into_iter().collect());
    }

    /// The bodies of the calls to one address.
    pub fn called(&self, method: &str, path: &str) -> Vec<Value> {
        let state = self.state();
        let calls = state
            .calls
            .iter()
            .filter(|call| call.method == method && call.path == path);
        calls.map(Call::json).collect()
    }

    /// An application of the person's, wherever it was started.
    pub fn add(&self, job: &str, status: &str) {
        let mut state = self.state();
        let about = state.job(job);
        state.add(json!(job), &about, status, true);
    }
}

pub fn refusal(status: u16, code: &str, message: &str, extra: Value) -> Said {
    let mut body = json!({ "code": code, "message": message });
    if let (Some(body), Value::Object(extra)) = (body.as_object_mut(), extra) {
        body.extend(extra);
    }
    Said::json(status, &body)
}

fn ok(body: Value) -> Said {
    Said::json(200, &body)
}

fn missing(code: &str, message: &str) -> Said {
    refusal(404, code, message, Value::Null)
}

pub fn field(id: &str, label: &str, kind: &str, changes: Value) -> Value {
    let mut field = json!({
        "fieldId": id, "section": "Application questions", "label": label, "kind": kind, "value": null, "shown": null,
        "options": null, "required": true, "editable": true, "needsAnswer": false, "fileName": null, "removable": false,
        "links": [], "draft": null,
    });
    if let (Some(field), Value::Object(changes)) = (field.as_object_mut(), changes) {
        field.extend(changes);
    }
    field
}

fn options(labels: &[&str]) -> Value {
    let one = |label: &&str| json!({ "label": label, "value": label.to_lowercase().replace(' ', "_") });
    labels.iter().map(one).collect()
}

/// A company's form as it comes back filled in, with one of each thing a person can meet in it.
fn form() -> Vec<Value> {
    let links = json!([{ "label": "Privacy notice", "url": "https://jobs.example.com/privacy" }]);
    let when = options(&["Right away", "In one month", "Later"]);
    vec![
        field(
            "name",
            "Full name",
            "text",
            json!({ "value": "Jane Doe", "section": "About you" }),
        ),
        field(
            "email",
            "Email",
            "email",
            json!({ "value": ADDRESS, "section": "About you", "editable": false }),
        ),
        field(
            "resume",
            "Resume",
            "file",
            json!({ "fileName": "Jane-Doe.pdf", "section": "About you", "editable": false }),
        ),
        field(
            "letter",
            "Cover letter",
            "file",
            json!({ "fileName": "Letter.pdf", "section": "About you", "removable": true, "required": false }),
        ),
        field(
            "start",
            "When can you start?",
            "single_select",
            json!({ "options": when, "needsAnswer": true }),
        ),
        field(
            "salary",
            "Salary you expect",
            "text",
            json!({ "required": false, "draft": { "value": "85000", "basis": "from your last answer" } }),
        ),
        field(
            "tools",
            "Which of these do you use?",
            "multi_select",
            json!({ "value": ["python"], "options": options(&["Python", "Go", "Rust"]) }),
        ),
        field("relocate", "Would you relocate?", "boolean", json!({ "value": false })),
        field(
            "why",
            "Why this company?",
            "textarea",
            json!({ "value": "I like robots.\nAnd warehouses." }),
        ),
        field(
            "terms",
            "I have read the privacy notice",
            "checkbox",
            json!({ "value": true, "links": links }),
        ),
    ]
}

pub fn job(number: usize) -> Value {
    let (company, title) = (COMPANIES[number % COMPANIES.len()], ROLES[number % ROLES.len()]);
    json!({
        "listingId": format!("lst_{number}"), "title": title, "company": company, "logo": null,
        "locations": ["Berlin, Germany"], "workplace": "hybrid", "employment": "full_time", "salary": null,
        "postedAt": "2026-12-20T08:00:00.000Z", "url": format!("https://jobs.example.com/{number}"),
        "application": null, "score": null, "fit": null,
    })
}

pub fn message(number: usize, changes: Value) -> Value {
    let mut message = json!({
        "messageId": format!("msg_{number}"), "from": "jobs@northwind.example.com", "fromName": "Northwind Robotics",
        "subject": "Your application", "preview": "Thank you", "receivedAt": NOW, "isCode": false, "to": ADDRESS,
        "text": "Thank you for applying.\n\nWe read every application.",
    });
    if let (Some(message), Value::Object(changes)) = (message.as_object_mut(), changes) {
        message.extend(changes);
    }
    message
}

fn without(item: &Value, names: &[&str]) -> Value {
    let mut item = item.clone();
    if let Some(item) = item.as_object_mut() {
        item.retain(|name, _| !names.contains(&name.as_str()));
    }
    item
}

fn merge(into: &mut Value, given: &Value) {
    if let (Some(into), Some(given)) = (into.as_object_mut(), given.as_object()) {
        into.extend(given.clone());
    }
}

fn one<'a>(items: &'a mut [Value], name: &str, id: &str) -> Option<&'a mut Value> {
    items.iter_mut().find(|item| item[name] == id)
}

impl State {
    fn new() -> Self {
        Self {
            calls: Vec::new(),
            key: KEY.into(),
            left: 25,
            on_sale: true,
            details: json!({
                "firstName": "Jane", "lastName": "Doe", "email": "jane@example.com", "phone": "+13125550142", "country": "US",
                "postalCode": "60601", "street": null, "city": "Chicago", "state": "IL", "linkedin": null, "github": null, "website": null,
                "workAuthorizations": [{ "country": "US", "authorized": true, "needsSponsorship": false }],
            }),
            search: json!({
                "titles": ["Backend Engineer"], "places": ["Berlin"], "remote": true, "exclude": [], "postedWithinDays": 14,
                "workplace": [], "level": [], "employment": [], "field": [], "payFrom": 0, "payCurrency": "USD",
                "company": [], "excludeCompany": [], "visa": false, "noClearance": false,
            }),
            resume: json!({ "fileName": "Jane-Doe.pdf", "bytes": PDF.len(), "uploadedAt": NOW }),
            pdf: PDF.into(),
            address: json!(ADDRESS),
            jobs: (0..8).map(job).collect(),
            unknown_places: json!([]),
            applications: Vec::new(),
            requests: HashMap::new(),
            forms: HashMap::new(),
            refused: HashMap::new(),
            messages: Vec::new(),
            purchases: Vec::new(),
            looks: 1,
            instead: HashMap::new(),
            after_the_first_part: Vec::new(),
            is_linked: false,
            polls: 0,
            greeted: Vec::new(),
            offered: vec!["chatgpt", "claude"],
            tasks: VecDeque::new(),
            in_hand: BTreeMap::new(),
            results: BTreeMap::new(),
        }
    }

    fn hear(&mut self, asked: &Asked) -> Said {
        let path = asked.path.strip_prefix("/api/v1").unwrap_or(&asked.path);
        let path = if path.is_empty() { "/" } else { path };
        self.calls.push(Call {
            method: asked.method.clone(),
            path: path.into(),
            query: asked.query.clone(),
            body: asked.body.clone(),
        });
        let planned = self.instead.get_mut(&format!("{} {path}", asked.method));
        match planned.and_then(VecDeque::pop_front) {
            Some(Instead::Lost) => Said::Nothing,
            Some(Instead::DoneAndLost) => {
                self.answer(asked, path);
                Said::Nothing
            }
            Some(Instead::Says(said)) => said,
            None => self.answer(asked, path),
        }
    }

    fn answer(&mut self, asked: &Asked, path: &str) -> Said {
        let has = |key: &str| {
            asked
                .headers
                .get("authorization")
                .is_some_and(|given| *given == format!("Bearer {key}"))
        };
        let is_public = matches!(path, "/" | "/link/start" | "/link/poll") || path.starts_with("/sign-in/");
        if path.starts_with("/link/") && !is_public {
            // The key of a linked computer opens these, and these alone.
            if !self.is_linked || !has(LINK_KEY) {
                return refusal(
                    401,
                    "signed_out",
                    "This computer is not linked any more. Run aihawk link again.",
                    Value::Null,
                );
            }
        } else if !is_public && !has(&self.key) {
            return refusal(401, "signed_out", "You are signed out. Sign in again.", Value::Null);
        }
        let query: HashMap<String, String> = url::form_urlencoded::parse(asked.query.as_bytes())
            .into_owned()
            .collect();
        let body = asked.json();
        let parts: Vec<&str> = path.split('/').skip(1).collect();
        match (asked.method.as_str(), parts.as_slice()) {
            ("GET", [""]) => ok(json!({
                "freeApplications": 25, "priceCents": 6, "currency": "usd", "packs": packs(), "packsOnSale": self.on_sale,
                "termsVersion": "1", "termsUrl": "https://example.com/terms", "privacyUrl": "https://example.com/privacy",
            })),
            ("POST", ["sign-in", "start"]) => {
                let email = body["email"].as_str().unwrap();
                if !email.contains('@') {
                    let words = "That is not an email address. Check it and try again.";
                    return refusal(400, "invalid_email", words, Value::Null);
                }
                let sent_to = format!("{}***@example.com", &email[..1]);
                Said::json(
                    202,
                    &json!({ "signInId": "sgn_1", "sentTo": sent_to, "expiresInSeconds": 600 }),
                )
            }
            ("POST", ["sign-in", "verify"]) => {
                assert!(
                    body["acceptTerms"] == true && (1..=60).contains(&body["device"].as_str().unwrap().chars().count())
                );
                assert_eq!(body["signInId"], "sgn_1");
                if body["code"] != CODE {
                    return refusal(400, "wrong_code", "That code is not right.", json!({ "triesLeft": 4 }));
                }
                ok(json!({ "apiKey": self.key, "keyId": "key_1", "email": "jane@example.com", "created": true }))
            }
            ("DELETE", ["keys", "current"]) => Said::text(204, ""),
            ("GET", ["account"]) => ok(self.account()),
            ("GET", ["profile"]) => ok(self.profile()),
            ("PATCH", ["profile"]) => self.patch(&body),
            ("PUT", ["resume"]) => {
                assert_eq!(asked.headers["content-type"], "application/pdf");
                self.pdf.clone_from(&asked.body);
                let name = percent_encoding::percent_decode_str(&asked.headers["x-file-name"])
                    .decode_utf8()
                    .unwrap();
                self.resume = json!({ "fileName": name, "bytes": asked.body.len(), "uploadedAt": NOW });
                ok(json!({ "resume": self.resume, "suggestions": {} }))
            }
            ("GET", ["jobs"]) => self.list_jobs(&query),
            ("GET", ["jobs", id]) => match self.jobs.iter().find(|job| job["listingId"] == *id) {
                None => missing("job_not_found", "This job is no longer listed."),
                Some(job) => {
                    let (company, title) = (job["company"].as_str().unwrap(), job["title"].as_str().unwrap());
                    let mut job = job.clone();
                    let words = format!("{company} looks for a {title}.\n\n- Python\n- Postgres");
                    merge(&mut job, &json!({ "description": words, "tailoredResume": null }));
                    ok(job)
                }
            },
            ("POST", ["applications"]) => self.apply(&body),
            ("GET", ["applications"]) => self.list_applications(&query),
            ("GET", ["applications", id]) => match one(&mut self.applications, "applicationId", id) {
                None => missing("application_not_found", "There is no such application."),
                Some(item) => ok(item.clone()),
            },
            (_, ["applications", id, "review", ..]) if self.status(id) != "needs_review" => not_waiting(),
            ("GET", ["applications", id, "review"]) => {
                let (form, item) = (&self.forms[*id], self.application(id));
                ok(json!({
                    "application": item, "reviewId": form["reviewId"], "fields": form["fields"], "edits": form["edits"],
                    "expiresAt": LATER, "sentWithIt": { "name": "Jane Doe", "email": ADDRESS, "phone": "+13125550142",
                    "place": "Chicago, IL", "resumeFileName": "Jane-Doe.pdf", "tailored": false },
                }))
            }
            (_, ["applications", id, "review", _]) if body["reviewId"] != self.forms[*id]["reviewId"] => refusal(
                409,
                "form_changed",
                "The company's form has changed since you read it.",
                Value::Null,
            ),
            ("PUT", ["applications", id, "review", "draft"]) => {
                self.form(id)["edits"] = body["edits"].clone();
                Said::text(204, "")
            }
            ("POST", ["applications", id, "review", "approve"]) => {
                self.turn(id, "sending");
                ok(self.application(id).clone())
            }
            ("POST", ["applications", id, "review", "reject"]) => {
                self.turn(id, "failed");
                let item = one(&mut self.applications, "applicationId", id).unwrap();
                item["failure"] =
                    json!({ "reason": "rejected", "message": "You chose not to send it.", "canRetry": true });
                ok(item.clone())
            }
            ("POST", ["applications", id, "answers"]) => {
                if self.status(id) != "needs_answers" {
                    return not_waiting();
                }
                self.turn(id, "sending");
                ok(self.application(id).clone())
            }
            ("GET", ["inbox"]) => {
                let messages: Value = self
                    .messages
                    .iter()
                    .map(|item| without(item, &["to", "text"]))
                    .collect();
                ok(json!({ "messages": messages, "nextCursor": null }))
            }
            ("GET", ["inbox", id]) => match one(&mut self.messages, "messageId", id) {
                None => missing("message_not_found", "There is no such message."),
                Some(message) => ok(message.clone()),
            },
            ("POST", ["purchases"]) => self.buy(&body),
            ("GET", ["purchases", id]) => {
                self.looks -= 1;
                let is_paid = self.looks < 0;
                let purchase = one(&mut self.purchases, "purchaseId", id).unwrap();
                if is_paid && purchase["status"] == "pending" {
                    merge(purchase, &json!({ "status": "paid", "paidAt": NOW }));
                    self.left += purchase["applications"].as_i64().unwrap();
                }
                ok(purchase.clone())
            }
            ("POST", ["link", "start"]) => ok(json!({
                "secret": "poll-secret-1", "code": "K7M4QXR", "url": "https://elsewhere.example.com/link",
                "expiresInSeconds": 600, "askAgainAfterSeconds": 0,
            })),
            ("POST", ["link", "poll"]) => {
                assert_eq!(body, json!({ "secret": "poll-secret-1" }));
                self.polls -= 1;
                if self.polls >= 0 {
                    return ok(json!({ "state": "waiting" }));
                }
                self.is_linked = true;
                ok(json!({ "state": "linked", "apiKey": LINK_KEY, "email": "jane@example.com" }))
            }
            ("POST", ["link", "hello"]) => self.greet(&body),
            ("GET", ["link", "next"]) if self.greeted.is_empty() => {
                refusal(409, "say_hello", "Say hello first.", Value::Null)
            }
            ("GET", ["link", "next"]) => match self.tasks.pop_front() {
                None => Said::text(204, ""),
                Some(task) => {
                    self.in_hand
                        .insert(task["taskId"].as_str().unwrap().into(), task.clone());
                    ok(task)
                }
            },
            ("POST", ["link", "tasks", id, "result"]) => {
                let Some(task) = self.in_hand.get(*id) else {
                    return missing("task_not_found", "This computer does not have this task.");
                };
                let state = if body.get("output").is_some() { "done" } else { "failed" };
                let told = json!({ "taskId": id, "kind": task["kind"], "state": state, "message": null });
                self.results.entry((*id).into()).or_insert(body);
                ok(told)
            }
            _ => missing("not_found", "There is nothing at this address."),
        }
    }

    fn missing(&self) -> Value {
        if self.resume.is_null() {
            json!(["resume"])
        } else {
            json!([])
        }
    }

    fn ready(&self) -> Value {
        json!({ "resume": !self.resume.is_null(), "details": true, "missing": self.missing() })
    }

    pub fn count(&self) -> Value {
        json!({ "free": self.left.min(25), "paid": (self.left - 25).max(0), "total": self.left })
    }

    pub fn account(&self) -> Value {
        json!({
            "email": "jane@example.com", "applicationsLeft": self.count(), "hasBought": false, "priceCents": 6,
            "packs": packs(), "packsOnSale": self.on_sale, "ready": self.ready(),
        })
    }

    pub fn profile(&self) -> Value {
        json!({
            "details": self.details, "resume": self.resume, "search": self.search, "mail": { "address": self.address },
            "ready": self.ready(),
        })
    }

    fn patch(&mut self, body: &Value) -> Said {
        if body["details"]["postalCode"]
            .as_str()
            .is_some_and(|code| code.contains('x'))
        {
            let fields = json!({ "fields": { "details.postalCode": "This is not a postal code of that country." } });
            return refusal(422, "invalid_details", "Some details are not right.", fields);
        }
        merge(&mut self.details, &body["details"]);
        merge(&mut self.search, &body["search"]);
        ok(self.profile())
    }

    fn list_jobs(&self, query: &HashMap<String, String>) -> Said {
        let page = |job: &Value| {
            let mut job = job.clone();
            if let Some(item) = self
                .applications
                .iter()
                .find(|item| item["listingId"] == job["listingId"])
            {
                job["application"] = json!({ "applicationId": item["applicationId"], "status": item["status"] });
            }
            job
        };
        let (jobs, next) = part(&self.jobs, query);
        let jobs: Value = jobs.iter().map(page).collect();
        ok(json!({ "jobs": jobs, "nextCursor": next, "unknownPlaces": self.unknown_places }))
    }

    fn job(&self, id: &str) -> Value {
        self.jobs
            .iter()
            .find(|job| job["listingId"] == id)
            .cloned()
            .unwrap_or_default()
    }

    fn application(&self, id: &str) -> &Value {
        self.applications
            .iter()
            .find(|item| item["applicationId"] == id)
            .unwrap()
    }

    pub fn status(&self, id: &str) -> &str {
        self.application(id)["status"].as_str().unwrap()
    }

    pub fn form(&mut self, id: &str) -> &mut Value {
        self.forms.get_mut(id).unwrap()
    }

    /// The company's form is another one from now on, with one question more.
    pub fn change_form(&mut self, id: &str) {
        let mut fields = form();
        fields.push(field(
            "visa",
            "Do you need a visa?",
            "boolean",
            json!({ "needsAnswer": true }),
        ));
        let review = format!("rev_{id}_1b");
        self.forms
            .insert(id.into(), json!({ "reviewId": review, "fields": fields, "edits": [] }));
    }

    fn add(&mut self, listing: Value, about: &Value, status: &str, review: bool) -> Value {
        let number = self.applications.len() + 1;
        let id = format!("app_{number}");
        self.applications.push(json!({
            "applicationId": id, "status": status, "listingId": listing, "title": about["title"], "company": about["company"],
            "url": about["url"], "createdAt": format!("2026-12-23T10:00:{number:02}.000Z"), "updatedAt": NOW, "sentAt": null,
            "confirmed": null, "failure": null, "charged": null, "questionCount": 0, "review": review, "reviewExpiresAt": null,
            "questions": [], "answers": [],
        }));
        self.turn(&id, status);
        self.application(&id).clone()
    }

    fn turn(&mut self, id: &str, status: &str) {
        let item = one(&mut self.applications, "applicationId", id).unwrap();
        item["status"] = json!(status);
        let changes = match status {
            "needs_review" => {
                let form = json!({ "reviewId": format!("rev_{id}_1"), "fields": form(), "edits": [] });
                self.forms.insert(id.into(), form);
                json!({ "questionCount": 1, "reviewExpiresAt": LATER })
            }
            "needs_answers" => json!({ "questionCount": 2, "questions": [
                { "questionId": "q1", "label": "Do you hold a driving licence?", "kind": "yes_no", "choices": null, "context": null },
                { "questionId": "q2", "label": "Notice period", "kind": "text", "choices": null, "context": "Your current job" },
            ] }),
            "sent" => json!({
                "sentAt": NOW, "confirmed": true, "charged": true, "answers": [{ "label": "Full name", "value": "Jane Doe" }],
            }),
            "failed" => json!({ "charged": false, "failure": {
                "reason": "job_closed", "message": "The company closed this job before the application was sent.", "canRetry": false,
            } }),
            _ => Value::Null,
        };
        merge(item, &changes);
    }

    fn apply(&mut self, body: &Value) -> Said {
        let request = body["requestId"].as_str().unwrap().to_owned();
        if let Some(answer) = self.requests.get(&request) {
            return ok(answer.clone());
        }
        if self.missing() != json!([]) {
            let missing = json!({ "missing": self.missing() });
            return refusal(409, "profile_incomplete", "Add your resume first.", missing);
        }
        if self.left == 0 {
            return refusal(
                402,
                "no_applications_left",
                "You have no applications left.",
                Value::Null,
            );
        }
        self.address = json!(ADDRESS);
        let review = body["review"] == true;
        let mut results = Vec::new();
        for asked in body["jobs"].as_array().unwrap() {
            let (listing, address) = (&asked["listingId"], &asked["jobUrl"]);
            let mut result = json!({ "listingId": listing, "jobUrl": address });
            let about = listing
                .as_str()
                .map_or_else(|| json!({ "url": address }), |id| self.job(id));
            let code = self
                .refused
                .get(listing.as_str().or(address.as_str()).unwrap())
                .cloned();
            let code = code.filter(|code| review || code != "not_reviewable");
            merge(
                &mut result,
                &match code {
                    Some(code) => {
                        let words = format!("This one cannot go: {}.", code.replace('_', " "));
                        json!({ "ok": false, "code": code, "message": words })
                    }
                    None => {
                        self.left -= 1;
                        let item = self.add(listing.clone(), &about, "sending", review);
                        json!({ "ok": true, "application": without(&item, &["questions", "answers"]) })
                    }
                },
            );
            results.push(result);
        }
        let answer = json!({ "results": results, "applicationsLeft": self.count() });
        self.requests.insert(request, answer.clone());
        if !self.after_the_first_part.is_empty() {
            let trouble = std::mem::take(&mut self.after_the_first_part);
            self.instead.insert("POST /applications".into(), trouble.into());
        }
        ok(answer)
    }

    fn list_applications(&self, query: &HashMap<String, String>) -> Said {
        let status = query.get("status");
        let items = self.applications.iter().rev();
        let items = items.filter(|item| status.is_none_or(|status| item["status"] == *status));
        let items: Vec<Value> = items.map(|item| without(item, &["questions", "answers"])).collect();
        let (page, next) = part(&items, query);
        let count = |some: &[&str]| {
            let is_one = |item: &&Value| some.contains(&item["status"].as_str().unwrap());
            self.applications.iter().filter(is_one).count()
        };
        ok(json!({
            "applications": page, "nextCursor": next, "counts": {
                "waiting": count(&["needs_review", "needs_answers"]), "sending": count(&["sending"]),
                "sent": count(&["sent", "not_confirmed"]), "failed": count(&["failed"]),
            },
        }))
    }

    fn buy(&mut self, body: &Value) -> Said {
        if !self.on_sale {
            return refusal(503, "not_on_sale", "Packs are not on sale yet.", Value::Null);
        }
        let packs = packs();
        let mut packs = packs.as_array().unwrap().iter();
        let pack = packs.find(|pack| pack["applications"] == body["applications"]).unwrap();
        let id = format!("pur_{}", self.purchases.len() + 1);
        let mut made = json!({
            "purchaseId": id, "status": "pending", "applications": pack["applications"], "amountCents": pack["amountCents"],
            "takenBack": 0, "createdAt": NOW, "paidAt": null,
        });
        self.purchases.push(made.clone());
        made["checkoutUrl"] = json!(format!("https://pay.example.com/{id}"));
        Said::json(201, &made)
    }

    fn greet(&mut self, body: &Value) -> Said {
        let (plan, state) = (body["plan"].as_str().unwrap(), body["state"].as_str().unwrap());
        assert!(["ready", "signed_out", "limit"].contains(&state) && body["tasksVersion"] == 1);
        let mut names: Vec<_> = body.as_object().unwrap().keys().map(String::as_str).collect();
        names.sort_unstable();
        // A computer with ChatGPT also says its state the way a site from before the Claude plan asks for it.
        let before = if plan == "chatgpt" { &["chatgpt"][..] } else { &[] };
        assert_eq!(names, [before, &["plan", "state", "tasksVersion"]].concat());
        assert!(before.is_empty() || body["chatgpt"] == state);
        if !self.offered.contains(&plan) {
            let words = "This website does not take work from your Claude plan yet.";
            return refusal(409, "plan_not_offered", words, Value::Null);
        }
        self.greeted.push((plan.into(), state.into()));
        Said::text(204, "")
    }
}

fn not_waiting() -> Said {
    refusal(
        409,
        "not_waiting",
        "This application is not waiting for you.",
        Value::Null,
    )
}

fn packs() -> Value {
    json!([
        { "applications": 100, "amountCents": 600 },
        { "applications": 250, "amountCents": 1500 },
        { "applications": 1000, "amountCents": 6000 },
    ])
}

/// The page that was asked for, and where the next one begins.
fn part<'a>(items: &'a [Value], query: &HashMap<String, String>) -> (&'a [Value], Value) {
    let number = |name: &str, usual: usize| query.get(name).map_or(usual, |text| text.parse().unwrap());
    let (start, size) = (number("cursor", 0), number("limit", 50));
    let end = (start + size).min(items.len());
    let next = if end < items.len() {
        json!(end.to_string())
    } else {
        Value::Null
    };
    (&items[start.min(end)..end], next)
}
