//! Runs the program that is deployed the two ways it is run: behind Vercel's bridge, whose part this test plays, and as an
//! ordinary server. Build it first: `cargo xtask vercel`.
use axum::extract::State;
use axum::http::StatusCode;
use serde_json::{Value, json};
use server::testing::invented_resume;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use store::testing::TestDatabase;

const PROGRAM: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/.vercel/output/functions/site.func/executable"
);
/// What the CDN has.
const FILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/.vercel/output/static");

struct Site {
    child: Child,
    port: u16,
    /// What the program tells Vercel.
    bridge: Option<BufReader<UnixStream>>,
    asked: AtomicU64,
}

struct Answer {
    status: u16,
    head: String,
    text: String,
}

/// Whoever sends the emails. It takes its time, so that one can see who waits for it.
struct Post {
    url: String,
    sent: Sent,
}

type Sent = Arc<Mutex<Vec<String>>>;

const SLOW: Duration = Duration::from_millis(700);

impl Post {
    fn open() -> Self {
        let sent = Sent::default();
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
        listener.set_nonblocking(true).expect("it can be waited for");
        let url = format!("http://{}", listener.local_addr().expect("it has an address"));
        let take = |State(sent): State<Sent>, email: String| async move {
            tokio::time::sleep(SLOW).await;
            sent.lock().unwrap_or_else(PoisonError::into_inner).push(email);
            (StatusCode::OK, r#"{"id":"1"}"#)
        };
        let app = axum::Router::new().fallback(take).with_state(sent.clone());
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            runtime.expect("a runtime starts").block_on(async {
                let listener = tokio::net::TcpListener::from_std(listener).expect("it is open");
                axum::serve(listener, app).await
            })
        });
        Self { url, sent }
    }

    fn count(&self) -> usize {
        self.sent.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// The code in the last email.
    fn code(&self) -> String {
        let sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        let email: Value = serde_json::from_str(sent.last().expect("one was sent")).expect("it is JSON");
        let text = email["text"].as_str().expect("it has a text");
        let mut words = text.split(|sign: char| !sign.is_ascii_digit());
        words.find(|word| word.len() == 8).expect("a code is in it").to_owned()
    }
}

impl Site {
    fn start(on_vercel: bool, database: &str, post: &Post) -> Self {
        assert!(
            std::path::Path::new(PROGRAM).exists(),
            "build it first: cargo xtask vercel"
        );
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|free| free.local_addr())
            .expect("a port")
            .port();
        let mut command = Command::new(PROGRAM);
        command.env_clear().current_dir("/").envs([
            ("DATABASE_URL", database),
            ("AIHAWK_SECRET", "s".repeat(40).as_str()),
            ("TSENTA_API_KEY", "sk_test"),
            ("TSENTA_API_URL", "http://127.0.0.1:9"),
            ("CRON_SECRET", "a-secret-for-the-tests"),
            ("EMAIL_API_URL", &post.url),
            ("EMAIL_API_KEY", "re_test"),
            ("EMAIL_FROM", "AIHawk <code@aihawk.example.com>"),
        ]);
        let begun = Instant::now();
        let (child, bridge) = if on_vercel {
            let path = std::env::temp_dir().join(format!("bridge-{port}.sock"));
            let listener = UnixListener::bind(&path).expect("a socket opens");
            command
                .env("VERCEL_IPC_PATH", &path)
                .env("VERCEL_DEV_PORT", port.to_string());
            let child = command.spawn().expect("it starts");
            let bridge = listener.accept().expect("it calls").0;
            std::fs::remove_file(path).expect("the socket is there");
            (child, Some(BufReader::new(bridge)))
        } else {
            let child = command.env("PORT", port.to_string()).env("IP", "127.0.0.1").spawn();
            (child.expect("it starts"), None)
        };
        let mut site = Self {
            child,
            port,
            bridge,
            asked: AtomicU64::new(1),
        };
        if on_vercel {
            let started = json!({ "type": "server-started", "payload": { "initDuration": 0, "httpPort": port } });
            assert_eq!(site.message(), started);
        }
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(begun.elapsed() < Duration::from_secs(10), "it never listens");
            std::thread::sleep(Duration::from_millis(2));
        }
        println!("ready {:?} after it was started", begun.elapsed());
        site
    }

    fn message(&mut self) -> Value {
        let mut bytes = Vec::new();
        let bridge = self.bridge.as_mut().expect("only Vercel hears it");
        bridge.read_until(0, &mut bytes).expect("it says something");
        assert_eq!(bytes.pop(), Some(0));
        serde_json::from_slice(&bytes).expect("it speaks JSON")
    }

    /// Sends a request and does not wait for the answer.
    fn send(&self, method: &str, path: &str, headers: &str, body: &[u8]) -> (TcpStream, u64) {
        let id = self.asked.fetch_add(1, Ordering::SeqCst);
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).expect("it listens");
        let head = format!(
            "{method} {path} HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\ncontent-length: {}\r\n\
             x-vercel-internal-invocation-id: inv{id}\r\nx-vercel-internal-request-id: {id}\r\n{headers}\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).expect("it takes the head");
        // It may hang up before it has all of a body that is too large.
        _ = stream.write_all(body);
        (stream, id)
    }

    /// Asks, and says how long it took until the bridge heard that the request is over, once the answer was out.
    fn ask(&mut self, method: &str, path: &str, headers: &str, body: &[u8]) -> (Answer, Duration) {
        let (mut stream, id) = self.send(method, path, headers, body);
        let mut all = Vec::new();
        _ = stream.read_to_end(&mut all);
        let begun = Instant::now();
        if self.bridge.is_some() {
            let over = json!({ "invocationId": format!("inv{id}"), "requestId": id });
            assert_eq!(
                self.message(),
                json!({ "type": "end", "payload": { "context": over, "error": null } })
            );
        }
        let all = String::from_utf8_lossy(&all).into_owned();
        let (head, text) = all.split_once("\r\n\r\n").expect("a whole head");
        let status = head[9..12].parse().expect("a status");
        (
            Answer {
                status,
                head: head.to_lowercase(),
                text: text.into(),
            },
            begun.elapsed(),
        )
    }

    /// Asks with a key for something that goes well.
    fn call(&mut self, method: &str, path: &str, key: &str, input: Value) -> Value {
        let headers = format!("content-type: application/json\r\n{}", with_key(key));
        let body = if input.is_null() {
            String::new()
        } else {
            input.to_string()
        };
        let (answer, _) = self.ask(method, path, &headers, body.as_bytes());
        assert!(
            (200..300).contains(&answer.status),
            "{path}: {} {}",
            answer.status,
            answer.text
        );
        serde_json::from_str(&answer.text).unwrap_or_default()
    }

    /// Asks it to stop as a host does, and waits until it has.
    fn stop(mut self) {
        let asked = Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status();
        assert!(asked.expect("kill is there").success());
        assert!(self.child.wait().expect("it ends").success());
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        _ = self.child.kill();
    }
}

/// The file of a stranger is read by this program, started once more for it.
fn reads_a_resume(site: &mut Site, key: &str) {
    let headers = format!(
        "content-type: application/pdf\r\nx-file-name: jane.pdf\r\n{}",
        with_key(key)
    );
    let (kept, _) = site.ask("PUT", "/api/v1/resume", &headers, &invented_resume().bytes);
    assert_eq!(kept.status, 200, "{}", kept.text);
    let read = site.call("POST", "/api/v1/resume/draft/read-upload", key, Value::Null);
    assert!(read.to_string().contains("Harborlight"), "{read}");
}

/// A computer that hangs up while it waits for work leaves the work to whoever asks next.
fn hangs_up(site: &mut Site, key: &str) {
    let started = site.call("POST", "/api/v1/link/start", "", json!({ "device": "A laptop" }));
    let form = format!(
        "content-type: application/x-www-form-urlencoded\r\norigin: http://localhost\r\ncookie: __Host-aihawk={key}\r\n"
    );
    let code = format!("code={}", started["code"].as_str().expect("a code"));
    let (linked, _) = site.ask("POST", "/api/v1/link/approve", &form, code.as_bytes());
    assert!(linked.head.contains("location: /link?linked"), "{}", linked.head);
    let secret = json!({ "secret": started["secret"] });
    let given = site.call("POST", "/api/v1/link/poll", "", secret);
    let computer = given["apiKey"].as_str().expect("a key");
    let hello = json!({ "tasksVersion": rules::ai_tasks::tasks_version(), "plan": "claude", "state": "ready" });
    site.call("POST", "/api/v1/link/hello", computer, hello);

    let (waiting, _) = site.send("GET", "/api/v1/link/next", &with_key(computer), b"");
    std::thread::sleep(Duration::from_millis(500));
    drop(waiting);
    let task = json!({ "kind": "score_jobs", "listingIds": ["job_austin"] });
    let begun = site.call("POST", "/api/v1/ai/tasks", key, task);
    std::thread::sleep(Duration::from_millis(1500));
    let same = format!("/api/v1/ai/tasks/{}", begun["taskId"].as_str().expect("an id"));
    let stands = site.call("GET", &same, key, Value::Null);
    assert_eq!(stands["state"], "waiting", "someone who had left took it");
}

fn with_key(secret: &str) -> String {
    format!("authorization: Bearer {secret}\r\n")
}

async fn everything(on_vercel: bool) {
    let database = TestDatabase::empty().await;
    let address = database.address();
    // The same program brings the tables.
    let migrate = |says: &str| {
        let done = Command::new(PROGRAM)
            .arg("migrate")
            .env_clear()
            .env("DATABASE_URL", &address)
            .output();
        let done = done.expect("it runs");
        let said = String::from_utf8_lossy(&done.stdout).into_owned();
        assert!(
            done.status.success() && said.contains(says),
            "{said}{}",
            String::from_utf8_lossy(&done.stderr)
        );
    };
    migrate("Applied 001_people");
    migrate("The database is up to date.");

    let post = Post::open();
    let mut site = Site::start(on_vercel, &address, &post);

    let (page, _) = site.ask("GET", "/about", "", b"");
    assert_eq!(page.status, 200);
    assert!(page.text.contains("You press send."));
    assert!(!page.text.contains("<script") && !page.text.contains(".wasm"));
    assert!(page.head.contains("content-security-policy:") && page.head.contains("x-frame-options: deny"));
    let (page, _) = site.ask("GET", "/sign-in", "", b"");
    // The files beside the program are found, or the page would never start.
    assert!(
        page.text.contains("/assets/site-dxh")
            && page.text.contains("/assets/site_bg-dxh")
            && page.text.contains("nonce=")
    );
    assert_eq!(site.ask("GET", "/nowhere", "", b"").0.status, 404);
    for path in ["/", "/about", "/terms", "/sign-in", "/nowhere"] {
        let page = site.ask("GET", path, "", b"").0.text;
        let files: Vec<_> = page
            .split("/assets/")
            .skip(1)
            .filter_map(|rest| rest.split(['"', ')', '\'']).next())
            .collect();
        assert!(files.len() > 3, "{path} names only {files:?}");
        for file in files {
            let there = std::path::Path::new(FILES).join("assets").join(file);
            assert!(there.is_file(), "{path} asks for {file}, which is nowhere");
        }
    }
    // Nobody is invented where people are real.
    assert!(
        !std::fs::read(PROGRAM)
            .expect("it is there")
            .windows(9)
            .any(|bytes| bytes == b"ahk_fake_")
    );

    // The answer comes at once, and the request is over when the email is out.
    let begun = Instant::now();
    let json = "content-type: application/json\r\n";
    let start = br#"{"email":"jane.doe@example.com"}"#;
    let (started, _) = site.ask("POST", "/api/v1/sign-in/start", json, start);
    assert_eq!(started.status, 202, "{}", started.text);
    if on_vercel {
        assert!(begun.elapsed() > SLOW, "it was over after {:?}", begun.elapsed());
        assert_eq!(post.count(), 1);
    }
    while post.count() == 0 {
        std::thread::sleep(Duration::from_millis(20));
    }
    let id: Value = serde_json::from_str(&started.text).expect("it is JSON");
    let proof = json!({ "signInId": id["signInId"], "code": post.code(), "acceptTerms": true, "device": "A test" });
    let signed_in = site.call("POST", "/api/v1/sign-in/verify", "", proof);
    let key = signed_in["apiKey"].as_str().expect("a key");
    reads_a_resume(&mut site, key);
    // Vercel's crate tells nobody that a caller has left, so there the request goes on until its wait is over.
    if !on_vercel {
        hangs_up(&mut site, key);
    }

    assert_eq!(site.ask("GET", "/api/cron/refresh", "", b"").0.status, 401);
    assert_eq!(
        site.ask("GET", "/api/cron/refresh", &with_key("another-secret-for-it"), b"")
            .0
            .status,
        401
    );

    let (refused, _) = site.ask("POST", "/api/v1/sign-in/start", json, &vec![b' '; 5_000_000]);
    assert_eq!(refused.status, 413);

    // Asked to stop, it finishes what it has begun.
    let sent = post.count();
    let (again, _) = site.ask(
        "POST",
        "/api/v1/sign-in/start",
        json,
        br#"{"email":"john.doe@example.com"}"#,
    );
    assert_eq!(again.status, 202);
    site.stop();
    assert!(post.count() > sent, "the email is lost");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs the program: cargo xtask vercel"]
async fn on_vercel() {
    everything(true).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs the program: cargo xtask vercel"]
async fn as_an_ordinary_server() {
    everything(false).await;
}

/// Every minute, on both.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs the program: cargo xtask vercel"]
async fn the_schedule_does_its_work() {
    let database = TestDatabase::new().await;
    let mut site = Site::start(true, &database.address(), &Post::open());
    let (ran, _) = site.ask("GET", "/api/cron/refresh", &with_key("a-secret-for-the-tests"), b"");
    assert_eq!(ran.status, 200, "{}", ran.text);
}
