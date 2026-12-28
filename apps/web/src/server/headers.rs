//! What stands around every answer: the security headers, the content policy of a page with a nonce of its own, the look
//! of the person who asked, and that a change comes from one of our own pages.
use super::host::Background;
use super::session::{Session, invalid};
use super::{Site, api::too_large, page_at};
use crate::address::twice;
use crate::data::Refusal;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Json, Redirect, Response};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use contract::ApiError;
use dioxus::fullstack::AsStatusCode;
use dioxus::server::FullstackState;
use http_body::Frame;
use http_body_util::BodyExt;
use percent_encoding::{CONTROLS, utf8_percent_encode};
use std::sync::LazyLock;

/// What the content policy asks of each script and each style in one answer.
#[derive(Clone)]
pub struct Nonce(pub String);

/// Sent with every answer. The CDN sends them with the files, so `cargo xtask vercel` reads the same list.
static SECURITY: LazyLock<Vec<(HeaderName, HeaderValue)>> = LazyLock::new(|| {
    let list: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("../../headers.json")).expect("the list is JSON");
    let header = |(name, value): (String, serde_json::Value)| {
        let value = value
            .as_str()
            .expect("each is a text")
            .parse()
            .expect("a header has plain letters");
        (name.parse().expect("this is a name"), value)
    };
    list.into_iter().map(header).collect()
});

/// The hash of `display:none`, the one style attribute let in.
const DISPLAY_NONE: &str = "'sha256-aqNNdDLnnrDOnTNdkJpYlAxKVJtLt9CtFLklmInuUAE='";
/// Draws the logo of a company by its web address, and asks to be embedded: https://docs.context.dev/brand/logo-link
const LOGOS: &str = "https://logos.context.dev";

/// Nothing from anyone else's server but the logos of companies: no script, no font, no frame. `wasm-unsafe-eval` lets
/// WebAssembly be compiled and nothing else: `eval` stays forbidden.
fn content_policy(nonce: &str, path: &str, dev: bool) -> String {
    // The consent page answers with a redirect to the app that asked, which `form-action` would stop. The address it goes
    // to is checked there, against the ones that app registered.
    let forms = if path.starts_with("/oauth/") {
        ""
    } else {
        "form-action 'self'; "
    };
    // `dx serve` reloads a page over a socket, and shows its messages with styles of its own.
    let (styles, connect) = if dev {
        ("'unsafe-inline'".to_owned(), " ws:")
    } else {
        (
            format!("'nonce-{nonce}'; style-src-attr 'unsafe-hashes' {DISPLAY_NONE}"),
            "",
        )
    };
    format!(
        "default-src 'self'; script-src 'self' 'nonce-{nonce}' 'strict-dynamic' 'wasm-unsafe-eval'; style-src 'self' \
         {styles}; img-src 'self' data: blob: {LOGOS}; font-src 'self'; connect-src 'self'{connect}; object-src 'none'; \
         frame-src 'none'; base-uri 'none'; {forms}frame-ancestors 'none'"
    )
}

/// Everything but the API, the address for AI apps and files is a page, or something of one.
fn is_page(path: &str) -> bool {
    const FILES: [&str; 8] = [".svg", ".png", ".ico", ".webp", ".woff2", ".txt", ".xml", ".pdf"];
    let others = ["/api/", "/data/", "/assets/", "/mcp", "/.well-known"];
    !others.iter().any(|start| path.starts_with(start)) && !FILES.iter().any(|end| path.ends_with(end))
}

/// The scripts that Dioxus writes itself, as they begin. It has no way to give them a nonce, so they get it here. What a
/// person wrote cannot be mistaken for one: Dioxus writes their `<` as `&lt;`.
const SCRIPTS: [&str; 6] = [
    "<script>window.hydrate_queue=",
    "<script>window.initial_dioxus_hydration_data=\"",
    "<script>window.dx_hydrate([",
    "<script type=\"module\" async src=\"/",
    // With `strict-dynamic` a script that is only fetched early needs one as well.
    "<link rel=\"preload\" as=\"script\" href=\"/",
    // The program itself, which `cargo xtask` names in the page.
    "<link rel=\"preload\" as=\"fetch\" type=\"application/wasm\" href=\"/",
];

/// index.html is one file for everyone, and its first tag says how the page looks.
const PAGE: &str = "<html";

fn end_of(start: &str) -> &'static str {
    if start.starts_with("<link") { ">" } else { "</script>" }
}

/// Finishes a piece of a page. Each piece that Dioxus sends is a frame of its own, so a script never begins in one and
/// goes on in the next.
fn finish(piece: Bytes, nonce: &str, dark: bool, still: bool) -> Bytes {
    let Ok(text) = std::str::from_utf8(&piece) else {
        return piece;
    };
    let mut text = text.to_owned();
    if dark {
        text = text.replacen(PAGE, &format!("{PAGE} {}", ui::DARK_ROOT), 1);
    }
    for start in SCRIPTS {
        if still {
            while let Some(from) = text.find(start) {
                let end = end_of(start);
                let Some(length) = text[from..].find(end) else { break };
                text.replace_range(from..from + length + end.len(), "");
            }
        } else {
            let (tag, rest) = start.split_at(if start.starts_with("<link") { 5 } else { 7 });
            text = text.replace(start, &format!("{tag} nonce=\"{nonce}\"{rest}"));
        }
    }
    text.into()
}

/// What no route answers: a page, which may be the one that says there is none, or a file that is not there.
pub async fn page_or_nothing(State(pages): State<FullstackState>, request: Request) -> Response {
    if is_page(request.uri().path()) {
        FullstackState::render_handler(State(pages), request).await
    } else {
        (StatusCode::NOT_FOUND, "There is nothing here.").into_response()
    }
}

/// Where a page is that was asked for with a slash too much, so that each has one address. A browser reads two slashes, or
/// one and a `\`, as the start of another server, so neither is ever sent back.
fn one_address(asked: &Uri) -> Option<String> {
    let parts = asked.path().split(['/', '\\']).filter(|part| !part.is_empty());
    let right = format!("/{}", parts.collect::<Vec<_>>().join("/"));
    let query = asked.query().map(|query| format!("?{query}")).unwrap_or_default();
    (right != asked.path()).then(|| utf8_percent_encode(&(right + &query), CONTROLS).to_string())
}

pub async fn around(State(site): State<Site>, mut request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let mut answer = if let Some(right) = one_address(request.uri()) {
        Redirect::permanent(&right).into_response()
    } else if is_page(&path) {
        page(&site, request, next, &path).await
    } else {
        if path.starts_with("/data/") {
            let session = Session::of(&site, &request);
            request.extensions_mut().insert(session);
        }
        match next.run(request).await {
            // Dioxus itself, about an input it could not read. It quotes that.
            misread if path.starts_with("/data/") && misread.status() == StatusCode::INTERNAL_SERVER_ERROR => {
                refused(&invalid())
            }
            // Axum itself, about a body over the limit.
            large if large.status() == StatusCode::PAYLOAD_TOO_LARGE && is_a(large.headers(), "text/plain") => {
                refused(&too_large())
            }
            answer => answer,
        }
    };
    for (name, value) in SECURITY.iter() {
        answer.headers_mut().insert(name.clone(), value.clone());
    }
    if path.starts_with("/data/") {
        let headers = answer.headers_mut();
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(
            HeaderName::from_static("cross-origin-resource-policy"),
            HeaderValue::from_static("same-origin"),
        );
    }
    answer
}

/// Whoever asks which methods an address takes hears it, as from any other server.
pub async fn which_methods(request: Request, next: Next) -> Response {
    let asks = request.method() == Method::OPTIONS;
    let mut answer = next.run(request).await;
    if asks && answer.status() == StatusCode::METHOD_NOT_ALLOWED {
        let allowed = answer
            .headers()
            .get(header::ALLOW)
            .and_then(|methods| methods.to_str().ok());
        let mut methods: Vec<_> = allowed.unwrap_or_default().split(',').chain(["OPTIONS"]).collect();
        methods.sort_unstable();
        let methods = HeaderValue::from_str(&methods.join(", ")).expect("methods have plain letters");
        answer.headers_mut().insert(header::ALLOW, methods);
        *answer.status_mut() = StatusCode::NO_CONTENT;
    }
    answer
}

fn is_a(headers: &HeaderMap, kind: &str) -> bool {
    let sent = headers.get(header::CONTENT_TYPE);
    sent.is_some_and(|sent| sent.as_bytes().starts_with(kind.as_bytes()))
}

async fn page(site: &Site, mut request: Request, next: Next, path: &str) -> Response {
    let asked = request
        .uri()
        .path_and_query()
        .map(ToString::to_string)
        .unwrap_or_default();
    let right = twice(&asked);
    if let Some(right) = right.as_deref().and_then(|right| right.parse().ok()) {
        *request.uri_mut() = right;
    }
    let nonce = BASE64_STANDARD.encode(rand::random::<[u8; 16]>());
    let session = Session::of(site, &request);
    let dark = session.is_dark().await;
    let still = page_at(right.as_deref().unwrap_or(&asked)).is_some_and(|route| route.is_still());
    let extensions = request.extensions_mut();
    extensions.insert(session);
    extensions.insert(Nonce(nonce.clone()));

    let mut answer = next.run(request).await;
    let headers = answer.headers_mut();
    if !is_a(headers, "text/html") {
        return answer;
    }
    let dev = cfg!(debug_assertions) && dioxus::cli_config::is_cli_enabled();
    let policy = HeaderValue::from_str(&content_policy(&nonce, path, dev)).expect("a policy has plain letters");
    headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    // What is on a page belongs to who asked for it. One of words alone may be gone back to without asking again.
    let keep = if still {
        "private, no-cache"
    } else {
        "private, no-store"
    };
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(keep));
    headers.remove(header::AGE);
    answer.map(|body| {
        let finished = move |frame: Frame<Bytes>| frame.map_data(|piece| finish(piece, &nonce, dark, still));
        Body::new(body.map_frame(finished))
    })
}

/// A change is taken only from a page of this site.
pub async fn same_origin(request: Request, next: Next) -> Response {
    let is_change = !matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if request.uri().path().starts_with("/data/") && is_change && !is_ours(request.headers()) {
        let words = "Open AIHawk in its own tab and try again.";
        return refused(&ApiError::new(403, "other_site", words));
    }
    next.run(request).await
}

/// As a server function writes a refusal, so that the page reads it as one.
fn refused(refusal: &ApiError) -> Response {
    let body = serde_json::json!({ "message": refusal.message, "code": refusal.status, "data": refusal });
    (Refusal(refusal.clone()).as_status_code(), Json(body)).into_response()
}

pub fn is_ours(headers: &HeaderMap) -> bool {
    rules::origin::same_origin(|name| headers.get(name)?.to_str().ok())
}

/// The work of a request, for a host that has to hear when it is over, or else the server's.
pub fn background_of(site: &Site, request: &Request) -> Background {
    request.extensions().get().unwrap_or(&site.background).clone()
}
