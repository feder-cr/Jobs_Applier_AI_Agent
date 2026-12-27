//! What the site's server does around its pages, as far as these need it: the content policy with a nonce of its own for
//! every answer, and the look in the first line of the page.
use axum::body::{Body, Bytes};
use axum::extract::Request;
use axum::http::{HeaderValue, header};
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use dioxus::fullstack::FullstackContext;
use dioxus::server::{DioxusRouterExt, ServeConfig};
use std::sync::atomic::{AtomicU64, Ordering};
use tower_http::compression::CompressionLayer;
use ui::DARK_ROOT;

const DARK_COOKIE: &str = "__Host-aihawk-dark";

#[derive(Clone)]
struct Nonce(String);

pub fn run() {
    let runtime = tokio::runtime::Runtime::new().expect("a computer that can start a thread");
    runtime.block_on(async {
        let router = axum::Router::new()
            .serve_dioxus_application(ServeConfig::new(), crate::App)
            .layer(from_fn(secure))
            .layer(CompressionLayer::new());
        let address = dioxus::cli_config::fullstack_address_or_localhost();
        let listener = tokio::net::TcpListener::bind(address)
            .await
            .expect("an address that is free");
        axum::serve(listener, router).await.expect("a server that runs");
    });
}

/// Whether this browser wants dark, and the nonce of this answer.
pub fn asked() -> (bool, Option<String>) {
    let Some(context) = FullstackContext::current() else {
        return (false, None);
    };
    let nonce = context.extension::<Nonce>().map(|nonce| nonce.0);
    (wants_dark(&context.parts_mut().headers), nonce)
}

fn wants_dark(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get(header::COOKIE)
        .and_then(|line| line.to_str().ok())
        .is_some_and(|line| line.contains(&format!("{DARK_COOKIE}=1")))
}

pub fn keep_look(on: bool) {
    let (value, age) = if on { ("1", 31_536_000) } else { ("", 0) };
    let cookie = format!("{DARK_COOKIE}={value}; Path=/; Max-Age={age}; HttpOnly; Secure; SameSite=Lax");
    if let (Some(context), Ok(cookie)) = (FullstackContext::current(), HeaderValue::from_str(&cookie)) {
        context.add_response_header(header::SET_COOKIE, cookie);
    }
}

/// The scripts that Dioxus writes itself, as they begin. It has no way to give them a nonce.
const SCRIPTS: [&str; 5] = [
    "<script>window.hydrate_queue=",
    "<script>window.initial_dioxus_hydration_data=\"",
    "<script>window.dx_hydrate([",
    "<script type=\"module\" async src=\"/",
    "<link rel=\"preload\" as=\"script\" href=\"/",
];

async fn secure(mut request: Request, next: Next) -> Response {
    static COUNT: AtomicU64 = AtomicU64::new(1);
    let nonce = format!("gallery{}", COUNT.fetch_add(1, Ordering::Relaxed));
    let dark = wants_dark(request.headers());
    request.extensions_mut().insert(Nonce(nonce.clone()));
    let mut response = next.run(request).await;
    if !response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|kind| kind.as_bytes().starts_with(b"text/html"))
    {
        return response;
    }
    let policy = format!(
        "default-src 'self'; script-src 'self' 'nonce-{nonce}' 'strict-dynamic' 'wasm-unsafe-eval'; style-src 'self' \
         'nonce-{nonce}'; style-src-attr 'unsafe-hashes' 'sha256-aqNNdDLnnrDOnTNdkJpYlAxKVJtLt9CtFLklmInuUAE='; \
         img-src 'self' data: blob: https://logos.context.dev; font-src 'self'; connect-src 'self'; object-src 'none'; \
         frame-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
    );
    let policy = HeaderValue::from_str(&policy).expect("a policy is plain letters");
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, policy);
    let (head, body) = response.into_parts();
    let page = axum::body::to_bytes(body, usize::MAX).await.unwrap_or_default();
    Response::from_parts(head, Body::from(with_nonce(&page, &nonce, dark)))
}

fn with_nonce(page: &Bytes, nonce: &str, dark: bool) -> String {
    let mut page = String::from_utf8_lossy(page).into_owned();
    if dark {
        page = page.replacen("<html lang=\"en\"", &format!("<html lang=\"en\" {DARK_ROOT}"), 1);
    }
    for start in SCRIPTS {
        let (tag, rest) = start.split_at(if start.starts_with("<link") { 5 } else { 7 });
        page = page.replace(start, &format!("{tag} nonce=\"{nonce}\"{rest}"));
    }
    page
}
