//! The addresses of the link over HTTP, for what only a connection shows, and for a program that is installed already.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use axum::{Router, serve};
use contract::{
    AiTask, ApiError, ApiKey, LinkHello, LinkPoll, LinkPolled, LinkStart, LinkStarted, Misfit, TaskId, Visitor,
};
use http::{HeaderMap, StatusCode, header};
use serde::Serialize;
use serde_json::Value;
use tokio::net::TcpListener;

use crate::ai::{computer_with, greet, next_task, place_of, poll_link, require_offered, start_link, take_result};
use crate::people::Person;
use crate::{Error, Result, Server, told};

struct Said(ApiError);

impl From<Error> for Said {
    fn from(error: Error) -> Self {
        Self(told::<()>("link", Err(error)).expect_err("an error stays one"))
    }
}

impl From<Misfit> for Said {
    fn from(misfit: Misfit) -> Self {
        Self(misfit.into())
    }
}

impl IntoResponse for Said {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.0.status).unwrap();
        let wait = self.0.extra.retry_after_seconds;
        let wait = wait.map(|seconds| [(header::RETRY_AFTER, seconds.to_string())]);
        (status, wait, Json(self.0.body())).into_response()
    }
}

type Answer<T> = std::result::Result<T, Said>;

fn json(body: &Bytes) -> Value {
    serde_json::from_slice(body).unwrap_or_default()
}

async fn whose(server: &Server, headers: &HeaderMap) -> Result<Person> {
    let key = headers.get(header::AUTHORIZATION);
    let key = key.and_then(|key| key.to_str().ok()?.strip_prefix("Bearer "));
    computer_with(server, key.map(ApiKey::new).as_ref()).await
}

async fn start(State(server): State<Server>, headers: HeaderMap, body: Bytes) -> Answer<Json<LinkStarted>> {
    require_offered(&server)?;
    let LinkStart { device } = contract::read(json(&body))?;
    let visitor = Visitor {
        ip: "203.0.113.7".into(),
        country: None,
    };
    let place = place_of(&headers);
    Ok(Json(start_link(&server, &device, place.as_deref(), &visitor).await?))
}

async fn poll(State(server): State<Server>, body: Bytes) -> Answer<Json<LinkPolled>> {
    require_offered(&server)?;
    let LinkPoll { secret } = contract::read(json(&body))?;
    Ok(Json(poll_link(&server, &secret).await?))
}

async fn hello(State(server): State<Server>, headers: HeaderMap, body: Bytes) -> Answer<StatusCode> {
    let person = whose(&server, &headers).await?;
    let hello: LinkHello = contract::read(json(&body))?;
    greet(&server, &person, hello).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn or_nothing(body: Option<impl Serialize>) -> Response {
    body.map_or_else(
        || StatusCode::NO_CONTENT.into_response(),
        |body| Json(body).into_response(),
    )
}

async fn next(State(server): State<Server>, headers: HeaderMap) -> Answer<Response> {
    let person = whose(&server, &headers).await?;
    Ok(or_nothing(next_task(&server, &person).await?))
}

async fn result(
    State(server): State<Server>,
    Path(task): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Answer<Json<AiTask>> {
    let person = whose(&server, &headers).await?;
    let task: TaskId = task.into();
    Ok(Json(
        take_result(&server, &person, &task, contract::read(json(&body))?).await?,
    ))
}

/// Answers from now on, and says where.
pub async fn open(server: &Server) -> String {
    let routes = Router::new()
        .route("/api/v1/link/start", post(start))
        .route("/api/v1/link/poll", post(poll))
        .route("/api/v1/link/hello", post(hello))
        .route("/api/v1/link/next", get(next))
        .route("/api/v1/link/tasks/{id}/result", post(result))
        .with_state(server.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async { serve(listener, routes).await });
    format!("http://{address}/api/v1")
}
