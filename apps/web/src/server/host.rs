//! Where the server runs. The same program serves plain HTTP (a laptop, a container) and Vercel's Rust runtime.
use axum::Router;
use axum::body::{Body, Bytes, HttpBody};
use axum::extract::Request;
use axum::serve::ListenerExt;
use http_body::{Frame, SizeHint};
use std::pin::Pin;
use std::sync::Mutex;
use std::task::{Context, Poll};
use store::later::{Later, Work};
use tokio::runtime::Handle;
use tokio_util::sync::{CancellationToken, DropGuard};
use tokio_util::task::TaskTracker;
use tower_http::compression::CompressionLayer;

pub type Failure = Box<dyn std::error::Error + Send + Sync>;

/// Work that nobody waits for. The host keeps the server awake until it is done.
#[derive(Clone)]
pub struct Background {
    tasks: TaskTracker,
    /// The runtime of the whole server. Dioxus draws each page and runs each server function on a thread with a small
    /// runtime of its own, and what is started there is cut off when the server stops.
    runtime: Handle,
}

tokio::task_local! {
    /// The work of the request that is being answered, on a host that has to be told when each one is over.
    static OF_THIS_REQUEST: Background;
}

impl Background {
    pub fn here() -> Self {
        Self {
            tasks: TaskTracker::new(),
            runtime: Handle::current(),
        }
    }

    /// Runs `work` for a request on the server's own runtime, where its connections are, to its end also when nobody waits
    /// for the answer any more. None when it panicked.
    pub async fn answer<T: Send + 'static>(&self, work: impl Future<Output = T> + Send + 'static) -> Option<T> {
        let work = OF_THIS_REQUEST.scope(self.clone(), work);
        self.tasks.spawn_on(work, &self.runtime).await.ok()
    }

    async fn done(&self) {
        self.tasks.close();
        self.tasks.wait().await;
    }
}

impl Later for Background {
    fn run(&self, work: Work) {
        let of_request = OF_THIS_REQUEST.try_with(Clone::clone).ok();
        let on = of_request.as_ref().unwrap_or(self);
        on.tasks.spawn_on(work, &on.runtime);
    }
}

/// Whether the files of the browser's part lie beside the program. On Vercel its CDN has them.
pub fn has_files() -> bool {
    let program = std::env::current_exe().ok();
    program.is_some_and(|program| program.with_file_name("public").join("assets").is_dir())
}

pub async fn run(app: Router, background: Background) -> Result<(), Failure> {
    match std::env::var_os("VERCEL_IPC_PATH") {
        Some(_) => vercel(app).await,
        None => plain(app, background).await,
    }
}

/// An ordinary server on `$IP:$PORT`. Asked to stop, it takes no more requests, and ends when the open ones and their work
/// are done.
async fn plain(app: Router, background: Background) -> Result<(), Failure> {
    let app = app.layer(CompressionLayer::new());
    let listener = tokio::net::TcpListener::bind(dioxus::cli_config::fullstack_address_or_localhost()).await?;
    store::log::log(
        "listening",
        serde_json::json!({ "on": listener.local_addr()?.to_string() }),
    );
    // A page comes in several small pieces, which would wait 40 ms for each other.
    let listener = listener.tap_io(|stream| _ = stream.set_nodelay(true));
    axum::serve(listener, app)
        .with_graceful_shutdown(asked_to_stop())
        .await?;
    background.done().await;
    Ok(())
}

async fn asked_to_stop() {
    use tokio::signal::unix::{SignalKind, signal};
    match signal(SignalKind::terminate()) {
        Ok(mut terminate) => tokio::select! { _ = terminate.recv() => {}, _ = tokio::signal::ctrl_c() => {} },
        Err(_) => drop(tokio::signal::ctrl_c().await),
    }
}

/// Vercel's Rust runtime. `vercel_runtime::axum::VercelLayer` is not used, for three reasons: it reads the whole request
/// before the site sees it, it holds back every answer that is not JSON or an event stream (so pages would not stream),
/// and it drops the state that `wait_until` is on.
async fn vercel(app: Router) -> Result<(), Failure> {
    use tower_service::Service;
    use vercel_runtime::{AppState, Response, ResponseBody, service_fn};

    vercel_runtime::run(service_fn(move |request: vercel_runtime::Request, state: AppState| {
        let mut app = app.clone();
        async move {
            let background = Background::here();
            let sent = CancellationToken::new();
            let (whole, work) = (sent.clone(), background.clone());
            // The request is over when its whole answer is out and the work it started is done.
            state.wait_until(async move {
                whole.cancelled().await;
                work.done().await;
            });
            let guard = sent.drop_guard();
            let mut request: Request = request.map(Body::new);
            request.extensions_mut().insert(background.clone());
            let Ok(answer) = OF_THIS_REQUEST.scope(background, app.call(request)).await;
            let (parts, body) = answer.into_parts();
            let body = Answer {
                body: Mutex::new(body),
                _sent: guard,
            };
            let body = ResponseBody(http_body_util::BodyExt::boxed(body));
            Ok::<_, Failure>(Response::from_parts(parts, body))
        }
    }))
    .await
}

/// The body of an answer as Vercel's crate wants it, which is `Sync`, and a guard that goes when the last byte is out or
/// the reader has left.
struct Answer {
    body: Mutex<Body>,
    _sent: DropGuard,
}

impl HttpBody for Answer {
    type Data = Bytes;
    type Error = Failure;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let body = self.body.get_mut().unwrap_or_else(|poisoned| poisoned.into_inner());
        Pin::new(body).poll_frame(cx).map_err(Into::into)
    }

    fn is_end_stream(&self) -> bool {
        self.body.lock().is_ok_and(|body| body.is_end_stream())
    }

    fn size_hint(&self) -> SizeHint {
        self.body.lock().map(|body| body.size_hint()).unwrap_or_default()
    }
}
