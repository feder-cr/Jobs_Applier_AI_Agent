//! What is no page of the app: files for search engines, and the address of someone who was faster than the program.
use axum::body::Body;
use axum::extract::{Form, FromRequest, Request, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use dioxus::server::FullstackState;
use rules::links::SITE_URL;
use serde::Deserialize;

pub async fn robots() -> impl IntoResponse {
    format!("User-Agent: *\nDisallow: /api/\nDisallow: /data/\n\nSitemap: {SITE_URL}/sitemap.xml\n")
}

/// The pages that anyone can find.
pub async fn sitemap() -> impl IntoResponse {
    let pages = ["/", "/about", "/connect", "/terms", "/privacy"]
        .map(|path| format!("<url><loc>{SITE_URL}{path}</loc></url>\n"));
    let map = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n\
         {}</urlset>\n",
        pages.concat()
    );
    ([(header::CONTENT_TYPE, "application/xml")], map)
}

/// The address that someone typed to sign in before the program was there.
#[derive(Clone, Deserialize)]
pub struct Typed {
    pub email: String,
}

/// The page to sign in, with the address filled in. It comes in the body, so that it is in no address and no log.
pub async fn with_email(State(pages): State<FullstackState>, request: Request) -> Response {
    let (mut parts, body) = request.into_parts();
    let form = Form::from_request(Request::from_parts(parts.clone(), body), &()).await;
    if let Ok(Form(typed)) = form {
        parts.extensions.insert::<Typed>(typed);
    }
    FullstackState::render_handler(State(pages), Request::from_parts(parts, Body::empty())).await
}
