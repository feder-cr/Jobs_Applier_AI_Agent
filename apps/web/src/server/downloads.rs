//! A person's own resume, shown by the browser and never kept by it.
use super::Site;
use super::api::as_a_file;
use super::session::Session;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Response};
use contract::{ApiError, File, PersonApi, Reply};
use std::sync::Arc;

type Me = Arc<dyn PersonApi>;

pub async fn resume(State(site): State<Site>, request: Request) -> Response {
    shown(Session::of(&site, &request), |me| async move { me.get_resume().await }).await
}

/// The version for one job. Once approved, the very file that is sent.
pub async fn resume_for(State(site): State<Site>, Path(listing): Path<String>, request: Request) -> Response {
    let read = |me: Me| async move {
        let mut made = me.resumes().tailored().await?.into_iter();
        let made = made.find(|one| one.listing_id.as_str() == listing);
        let made = made.ok_or_else(::server::resumes::not_there)?;
        Ok(File {
            bytes: me.resumes().render_tailored(&made.listing_id).await?,
            file_name: resume::file_name_for(&made.document),
        })
    };
    shown(Session::of(&site, &request), read).await
}

async fn shown<Read: Future<Output = Reply<File>>>(session: Session, read: impl FnOnce(Me) -> Read) -> Response {
    let me = match session.someone().await {
        Ok(Some(me)) => me,
        Ok(None) => return (StatusCode::UNAUTHORIZED, "Sign in to see your resume.").into_response(),
        Err(refusal) => return refused(refusal),
    };
    let File { bytes, file_name } = match read(me).await {
        Ok(file) => file,
        Err(refusal) => return refused(refusal),
    };
    let headers = [
        (header::CACHE_CONTROL, "no-store"),
        (HeaderName::from_static("cross-origin-resource-policy"), "same-origin"),
    ];
    (headers, as_a_file("inline", &file_name, bytes)).into_response()
}

fn refused(refusal: ApiError) -> Response {
    let status = if refusal.status >= 500 {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::NOT_FOUND
    };
    (status, refusal.message).into_response()
}
