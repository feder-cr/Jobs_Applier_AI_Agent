//! Where a person's computer asks for work and brings what came of it: `docs/link-protocol.md`. The yes to it is given
//! on the page at `/link`.
use super::asked::{Sent, form_of, key_in};
use super::refused::Refused;
use super::{Answer, Answered, for_us::real};
use crate::server::Site;
use crate::server::headers::is_ours;
use crate::server::session::Session;
use ::server::people::Person;
use ::server::{Server, ai, told};
use axum::extract::{FromRequestParts, Path, Request, State};
use axum::http::header::LOCATION;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use contract::{AiTask, ApiError, LinkHello, LinkPoll, LinkPolled, LinkStart, LinkStarted, TaskResult};
use rules::ai_tasks::tasks_version;
use store::limits::visitor_of;

const LONGEST_FORM: usize = 1000;

/// The server, as long as the site takes work from anyone's computer.
pub struct Offered(Server);

impl FromRequestParts<Site> for Offered {
    type Rejection = Refused;

    async fn from_request_parts(_: &mut Parts, site: &Site) -> Result<Self, Refused> {
        let server = real(site)?;
        told("link", ai::require_offered(server))?;
        Ok(Self(server.clone()))
    }
}

/// Whoever comes with the key of a linked computer, which opens nothing else.
pub struct Computer(Server, Person);

impl FromRequestParts<Site> for Computer {
    type Rejection = Refused;

    async fn from_request_parts(parts: &mut Parts, site: &Site) -> Result<Self, Refused> {
        let Offered(server) = Offered::from_request_parts(parts, site).await?;
        let person = ai::computer_with(&server, key_in(parts).as_ref()).await;
        let person = told("link", person)?;
        Ok(Self(server, person))
    }
}

pub async fn start(Offered(server): Offered, headers: HeaderMap, Sent(input): Sent<LinkStart>) -> Answer<LinkStarted> {
    let (device, place) = (input?.device, ai::place_of(&headers));
    let started = ai::start_link(&server, &device, place.as_deref(), &visitor_of(&headers)).await;
    Ok(Json(told("start_link", started)?))
}

pub async fn poll(Offered(server): Offered, Sent(input): Sent<LinkPoll>) -> Answer<LinkPolled> {
    Ok(Json(told("poll_link", ai::poll_link(&server, &input?.secret).await)?))
}

/// The yes from the page at `/link`. A browser sends it as a form, and goes back to that page, which says what is wrong
/// or sends them to sign in.
pub async fn approve(Offered(server): Offered, State(site): State<Site>, request: Request) -> Answered {
    if !is_ours(request.headers()) {
        return Err(ApiError::new(403, "other_site", "Open AIHawk in its own tab and try again.").into());
    }
    let session = Session::of(&site, &request);
    let form = form_of(request.into_body(), LONGEST_FORM).await?;
    let code = form
        .iter()
        .find(|(name, _)| name == "code")
        .map_or("", |(_, code)| code);
    let linked = async {
        let person = session.person_here().await?;
        told("approve_link", ai::approve_link(&server, &person, code).await)
    };
    let to = match linked.await {
        Ok(true) => "/link?linked",
        Err(broken) if broken.status >= 500 => return Err(broken.into()),
        Ok(false) | Err(_) => "/link?late",
    };
    Ok((StatusCode::SEE_OTHER, [(LOCATION, to)]).into_response())
}

pub async fn hello(Computer(server, person): Computer, Sent(input): Sent<LinkHello>) -> Answered {
    match told("greet", ai::greet(&server, &person, input?).await) {
        Ok(()) => Ok(StatusCode::NO_CONTENT.into_response()),
        // It also hears which version it would have to be.
        Err(refusal) if refusal.code == "update_needed" => {
            let mut body = refusal.body();
            body["tasksVersion"] = tasks_version().into();
            Ok((StatusCode::CONFLICT, Json(body)).into_response())
        }
        Err(refusal) => Err(refusal.into()),
    }
}

/// Nothing, when there was nothing to do for a while. The computer then asks again.
pub async fn next(Computer(server, person): Computer) -> Answered {
    let task = told("next_task", ai::next_task(&server, &person).await)?;
    Ok(task.map_or_else(
        || StatusCode::NO_CONTENT.into_response(),
        |task| Json(task).into_response(),
    ))
}

pub async fn result(
    Computer(server, person): Computer,
    Path(task): Path<String>,
    Sent(input): Sent<TaskResult>,
) -> Answer<AiTask> {
    let taken = ai::take_result(&server, &person, &task.into(), input?).await;
    Ok(Json(told("take_result", taken)?))
}
