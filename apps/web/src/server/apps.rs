//! AI apps that a person lets in: the addresses such an app calls by itself, and the person's yes or no.
use super::Site;
use super::api::{Refused, form_of, real};
use super::headers::{background_of, is_ours};
use super::session::Session;
use ::server::agents::{self, LONGEST_MESSAGE, LONGEST_REQUEST};
use ::server::told;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{CACHE_CONTROL, LOCATION};
use axum::http::{Response as Answer, StatusCode};
use axum::response::{IntoResponse, Response};
use contract::ApiError;
use http_body_util::BodyExt;
use url::form_urlencoded::{Serializer, parse};

/// What one of [`agents::ADDRESSES`] answers. A tool that has begun something ends it, also when the app has left.
pub async fn asked(State(site): State<Site>, request: Request) -> Result<Response, Refused> {
    let server = real(&site)?.clone();
    let background = background_of(&site, &request);
    let answer = background.answer(async move {
        let (parts, body) = request.into_parts();
        let body = whole(body).await;
        agents::answer(&server, Request::from_parts(parts, body)).await
    });
    let broken = || {
        ApiError::new(
            503,
            "unavailable",
            "AIHawk cannot do this right now. Try again in a minute.",
        )
    };
    let answer: Answer<Vec<u8>> = answer.await.ok_or_else(broken)?;
    Ok(answer.map(Body::from))
}

/// A message, or so much of it that it is refused for its length.
async fn whole(mut body: Body) -> Vec<u8> {
    let mut read = Vec::new();
    while read.len() <= LONGEST_MESSAGE
        && let Some(Ok(frame)) = body.frame().await
    {
        read.extend_from_slice(frame.data_ref().map_or(&[], |piece| piece));
    }
    read
}

/// The yes or no from the page at `/oauth/authorize`. Everything the app asked for is checked again, not taken from it.
pub async fn decided(State(site): State<Site>, request: Request) -> Result<Response, Refused> {
    let server = real(&site)?;
    if !is_ours(request.headers()) {
        return Ok((StatusCode::FORBIDDEN, "Open AIHawk in its own tab and try again.").into_response());
    }
    let session = Session::of(&site, &request);
    let form = form_of(request.into_body(), 4 * LONGEST_REQUEST).await?;
    let sent = |name: &str| form.iter().find(|(one, _)| one == name).map_or("", |(_, value)| value);
    let query = Serializer::new(String::new())
        .extend_pairs(parse(sent("request").as_bytes()))
        .finish();
    let to = async {
        let person = session.person_here().await?;
        let asked = match told("read_request", agents::read_request(server, &query).await)? {
            agents::Request::Asked(asked) => asked,
            agents::Request::Wrong(answer) => return Ok(answer),
        };
        if sent("answer") == "allow" {
            told("let_in", agents::let_in(server, person.id, &asked).await)
        } else {
            Ok(agents::turn_away(server, &asked))
        }
    };
    let to = match to.await {
        Ok(to) => to,
        Err(broken) if broken.status >= 500 => return Err(broken.into()),
        // Back to the page, which says what is wrong, or sends them to sign in and back.
        Err(_) => format!("/oauth/authorize?{query}"),
    };
    Ok((StatusCode::SEE_OTHER, [(LOCATION, &*to), (CACHE_CONTROL, "no-store")]).into_response())
}
