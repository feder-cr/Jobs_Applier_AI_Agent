//! The API for programs, under `/api/v1`: today's paths, today's JSON. What every route shares is in [`asked`] and
//! [`refused`]. There are no CORS headers on purpose: the clients are terminals, servers and this site's own pages.
mod asked;
mod for_us;
mod link;
mod pdf;
mod refused;

pub use asked::{form_of, too_large};
pub use for_us::real;
pub use pdf::as_a_file;
pub use refused::Refused;

use super::Site;
use asked::{Asked, Guest, Me, Raw, Sent, read_bytes};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{Next, from_fn, from_fn_with_state, map_response};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{delete, get, post, put};
use contract::*;
use garde::Validate;
use refused::unexpected;
use serde::Deserialize;
use serde_json::{Value, json};

/// Asking for work may wait for as long as a request may take, so whoever hangs up there ends it.
const WAITS: &str = "/api/v1/link/next";

type Answer<T> = Result<Json<T>, Refused>;
/// Where the answer is a file, or not always the same.
type Answered = Result<Response, Refused>;

/// Everything under `/api`.
pub fn router(site: Site) -> Router<dioxus::server::FullstackState> {
    let v1 = Router::new()
        .route("/", get(offer))
        .route("/sign-in/start", post(start_sign_in))
        .route("/sign-in/verify", post(verify_sign_in))
        .route("/account", get(account))
        .route("/keys", get(keys))
        .route("/keys/{key}", delete(revoke_key))
        .route("/data", delete(delete_data))
        .route("/profile", get(profile).patch(update_profile))
        .route("/resume", get(resume).put(put_resume).delete(delete_resume))
        .route("/resume/draft", get(draft).put(save_draft))
        .route("/resume/draft/read-upload", post(read_upload))
        .route("/resume/draft/use", post(use_draft))
        .route("/resume/render", post(render))
        .route("/resume/tailored", get(all_tailored))
        .route(
            "/resume/tailored/{listing}",
            get(tailored).put(propose).delete(delete_tailored),
        )
        .route("/resume/tailored/{listing}/approve", post(approve_tailored))
        .route("/resume/tailored/{listing}/pdf", get(render_tailored))
        .route("/jobs", get(search_jobs))
        .route("/jobs/{listing}", get(job))
        .route("/scores", put(save_scores))
        .route("/applications", get(applications).post(apply))
        .route("/applications/{id}", get(application))
        .route("/applications/{id}/answers", post(answer))
        .route("/applications/{id}/drafts", put(save_answer_drafts))
        .route("/applications/{id}/review", get(review))
        .route("/applications/{id}/review/draft", put(save_review_draft))
        .route("/applications/{id}/review/approve", post(approve))
        .route("/applications/{id}/review/reject", post(reject))
        .route("/inbox", get(inbox))
        .route("/inbox/{id}", get(message))
        .route("/purchases", get(purchases).post(start_purchase))
        .route("/purchases/{id}", get(purchase))
        .route("/ai", get(ai))
        .route("/ai/computers/{id}", delete(forget_computer))
        .route("/ai/tasks", post(start_task))
        .route("/ai/tasks/{id}", get(task))
        .route("/link/start", post(link::start))
        .route("/link/poll", post(link::poll))
        .route("/link/approve", post(link::approve))
        .route("/link/hello", post(link::hello))
        .route("/link/next", get(link::next))
        .route("/link/tasks/{id}/result", post(link::result));
    Router::new()
        .nest("/v1", v1)
        .route("/cron/refresh", get(for_us::refresh))
        .route("/payments", post(for_us::payments))
        .fallback(nothing_here)
        .layer(from_fn_with_state(site.clone(), unexpected))
        .layer(from_fn(which_methods))
        .layer(map_response(not_kept))
        .with_state(site)
}

/// Whoever asks what an address takes hears that, as from any other server.
pub async fn which_methods(request: Request, next: Next) -> Response {
    let asks = request.method() == Method::OPTIONS;
    let answer = next.run(request).await;
    match answer
        .headers()
        .get(header::ALLOW)
        .and_then(|methods| methods.to_str().ok())
    {
        Some(methods) if asks && answer.status() == StatusCode::METHOD_NOT_ALLOWED => {
            let mut methods: Vec<_> = methods.split(',').chain(["OPTIONS"]).collect();
            methods.sort_unstable();
            (StatusCode::NO_CONTENT, [(header::ALLOW, methods.join(", "))]).into_response()
        }
        _ => answer,
    }
}

async fn not_kept(mut answer: Response) -> Response {
    let headers = answer.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    answer
}

async fn nothing_here() -> Refused {
    ApiError::new(404, "not_found", "There is nothing at this address.").into()
}

async fn offer(State(site): State<Site>) -> Answer<Offer> {
    Ok(Json(site.api.offer().await?))
}

async fn start_sign_in(
    State(site): State<Site>,
    Guest(visitor): Guest,
    Sent(input): Sent<SignInStart>,
) -> Result<(StatusCode, Json<SignInStarted>), Refused> {
    let input = input.map_err(|misfit| {
        let words = "This does not look like an email address. Check it and try again.";
        ApiError {
            code: "invalid_email".into(),
            message: words.into(),
            ..misfit.into()
        }
    })?;
    let started = site.api.start_sign_in(&input.email, &visitor).await?;
    Ok((StatusCode::ACCEPTED, Json(started)))
}

async fn verify_sign_in(State(site): State<Site>, Guest(visitor): Guest, Raw(mut input): Raw) -> Answer<SignedIn> {
    // Whoever has not said yes hears that, and not that a field is missing. What else is wrong is said first.
    let accepts = match input.get("acceptTerms") {
        None | Some(Value::Bool(false)) => false,
        Some(_) => true,
    };
    if let Value::Object(fields) = &mut input
        && !accepts
    {
        fields.insert("acceptTerms".into(), true.into());
    }
    let input: SignInVerifyInput = contract::read(input)?;
    if !accepts {
        return Err(ApiError::new(400, "terms_not_accepted", "Accept the terms to go on.").into());
    }
    Ok(Json(site.api.verify_sign_in(input, &visitor).await?))
}

async fn account(Me(me): Me) -> Answer<Account> {
    Ok(Json(me.account().await?))
}

async fn keys(Me(me): Me) -> Answer<Value> {
    Ok(Json(json!({ "keys": me.keys().await? })))
}

async fn revoke_key(Me(me): Me, Path(key): Path<String>) -> Result<StatusCode, Refused> {
    me.revoke_key(&key.into()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// 202 while something of theirs is still being sent: the rest is deleted after that, by itself.
async fn delete_data(Me(me): Me) -> Answered {
    let deleted = me.delete_data().await?;
    Ok(if deleted.done {
        StatusCode::NO_CONTENT.into_response()
    } else {
        (StatusCode::ACCEPTED, Json(deleted)).into_response()
    })
}

async fn profile(Me(me): Me) -> Answer<Profile> {
    Ok(Json(me.profile().await?))
}

async fn update_profile(Me(me): Me, Sent(patch): Sent<ProfilePatch>) -> Answer<Profile> {
    let patch = patch.map_err(|misfit| ApiError {
        status: 422,
        code: "invalid_details".into(),
        message: "Some of this does not fit. Check the marked fields.".into(),
        ..misfit.into()
    })?;
    Ok(Json(me.update_profile(patch).await?))
}

async fn resume(Me(me): Me) -> Answered {
    let File { bytes, file_name } = me.get_resume().await?;
    Ok(as_a_file("attachment; filename=\"resume.pdf\"", &file_name, bytes))
}

async fn put_resume(Me(me): Me, request: Request) -> Answer<ResumeUploaded> {
    let file_name = pdf::name_in(request.headers());
    let bytes = read_bytes(request.into_body(), MAX_RESUME_BYTES).await;
    let bytes = bytes.map_err(|refused| match refused.status {
        413 => ::server::resumes::too_large(),
        _ => refused,
    })?;
    let bytes = bytes.into();
    Ok(Json(me.put_resume(File { bytes, file_name }).await?))
}

async fn delete_resume(Me(me): Me) -> Result<StatusCode, Refused> {
    me.delete_resume().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn draft(Me(me): Me) -> Answer<ResumeDraft> {
    Ok(Json(me.resumes().draft().await?))
}

async fn save_draft(Me(me): Me, Sent(input): Sent<ResumeDraftInput>) -> Answer<ResumeDraft> {
    Ok(Json(me.resumes().save_draft(input?).await?))
}

async fn read_upload(Me(me): Me) -> Answer<ResumeDraft> {
    Ok(Json(me.resumes().read_upload().await?))
}

async fn use_draft(Me(me): Me) -> Answer<ResumeUploaded> {
    Ok(Json(me.resumes().use_draft().await?))
}

async fn render(Me(me): Me, Sent(input): Sent<ResumeDraftInput>) -> Answered {
    let bytes = me.resumes().render(input?).await?;
    Ok(as_a_file("attachment; filename=\"resume.pdf\"", "resume.pdf", bytes))
}

async fn all_tailored(Me(me): Me) -> Answer<Value> {
    Ok(Json(json!({ "tailored": me.resumes().tailored().await? })))
}

async fn tailored(Me(me): Me, Path(listing): Path<String>) -> Answer<TailoredResume> {
    let mut all = me.resumes().tailored().await?.into_iter();
    let one = all.find(|one| one.listing_id.as_str() == listing);
    Ok(Json(one.ok_or_else(::server::resumes::not_there)?))
}

/// The resume for one job, as a program or a person wrote it.
#[derive(Deserialize, Validate)]
struct ForAJob {
    #[garde(dive)]
    document: ResumeDocument,
}

async fn propose(Me(me): Me, Path(listing): Path<String>, Sent(input): Sent<ForAJob>) -> Answer<TailoredResume> {
    Ok(Json(me.resumes().propose(&listing.into(), input?.document).await?))
}

async fn approve_tailored(
    Me(me): Me,
    Path(listing): Path<String>,
    Sent(input): Sent<ForAJob>,
) -> Answer<TailoredResume> {
    Ok(Json(
        me.resumes().approve_tailored(&listing.into(), input?.document).await?,
    ))
}

async fn delete_tailored(Me(me): Me, Path(listing): Path<String>) -> Result<StatusCode, Refused> {
    me.resumes().delete_tailored(&listing.into()).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn render_tailored(Me(me): Me, Path(listing): Path<String>) -> Answered {
    let bytes = me.resumes().render_tailored(&listing.into()).await?;
    Ok(as_a_file("attachment; filename=\"resume.pdf\"", "resume.pdf", bytes))
}

async fn search_jobs(Me(me): Me, Asked(search): Asked<JobSearch>) -> Answer<JobPage> {
    Ok(Json(me.search_jobs(search).await?))
}

async fn job(Me(me): Me, Path(listing): Path<String>) -> Answer<JobDetail> {
    Ok(Json(me.job(&listing.into()).await?))
}

#[derive(Deserialize, Validate)]
struct Scores {
    #[garde(length(min = 1, max = 100), dive, custom(each(|score: &JobScore| fits(score.listing_id.as_str(), 1, 128))))]
    scores: Vec<JobScore>,
}

async fn save_scores(Me(me): Me, Sent(input): Sent<Scores>) -> Answer<Saved> {
    Ok(Json(me.ai().save_scores(input?.scores).await?))
}

async fn applications(Me(me): Me, Asked(list): Asked<ApplicationList>) -> Answer<ApplicationPage> {
    Ok(Json(me.applications(list).await?))
}

async fn apply(Me(me): Me, Sent(input): Sent<ApplyInput>) -> Answer<ApplyResult> {
    Ok(Json(me.apply(input?).await?))
}

async fn application(Me(me): Me, Path(id): Path<String>) -> Answer<ApplicationDetail> {
    Ok(Json(me.application(&id.into()).await?))
}

async fn answer(Me(me): Me, Path(id): Path<String>, Sent(input): Sent<AnswersInput>) -> Answer<Application> {
    Ok(Json(me.answer(&id.into(), input?).await?))
}

#[derive(Deserialize, Validate)]
struct Drafts {
    #[garde(length(max = 200), custom(each(is_draft)))]
    drafts: Vec<ProposedAnswer>,
}

fn is_draft(draft: &ProposedAnswer) -> bool {
    let value = match &draft.value {
        Words::One(text) => fits(text, 0, 10_000),
        Words::Several(texts) => texts.len() <= 200 && texts.iter().all(|text| fits(text, 0, 1000)),
    };
    value && fits(draft.field_id.as_str(), 1, 640) && fits(&draft.basis, 0, 1000)
}

async fn save_answer_drafts(Me(me): Me, Path(id): Path<String>, Sent(input): Sent<Drafts>) -> Answer<Saved> {
    Ok(Json(me.ai().save_answer_drafts(&id.into(), input?.drafts).await?))
}

async fn review(Me(me): Me, Path(id): Path<String>) -> Answer<Review> {
    Ok(Json(me.review(&id.into()).await?))
}

async fn save_review_draft(
    Me(me): Me,
    Path(id): Path<String>,
    Sent(input): Sent<ReviewDraftInput>,
) -> Result<StatusCode, Refused> {
    me.save_review_draft(&id.into(), input?).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The person's yes to the form they read. It sends the application.
async fn approve(Me(me): Me, Path(id): Path<String>, Sent(input): Sent<ReviewDraftInput>) -> Answer<Application> {
    Ok(Json(me.approve(&id.into(), input?).await?))
}

async fn reject(Me(me): Me, Path(id): Path<String>, Sent(input): Sent<ReviewRejectInput>) -> Answer<Application> {
    Ok(Json(me.reject(&id.into(), &input?.review_id).await?))
}

async fn inbox(Me(me): Me, Asked(page): Asked<PageInput>) -> Answer<MessagePage> {
    Ok(Json(me.inbox(page).await?))
}

async fn message(Me(me): Me, Path(id): Path<String>) -> Answer<MessageDetail> {
    Ok(Json(me.message(&id.into()).await?))
}

async fn purchases(Me(me): Me) -> Answer<Value> {
    Ok(Json(json!({ "purchases": me.purchases().await? })))
}

async fn start_purchase(
    Me(me): Me,
    Sent(input): Sent<PurchaseInput>,
) -> Result<(StatusCode, Json<StartedPurchase>), Refused> {
    Ok((StatusCode::CREATED, Json(me.start_purchase(input?).await?)))
}

async fn purchase(Me(me): Me, Path(id): Path<String>) -> Answer<Purchase> {
    Ok(Json(me.purchase(&id.into()).await?))
}

async fn ai(Me(me): Me) -> Answer<AiStatus> {
    Ok(Json(me.ai().status().await?))
}

async fn forget_computer(Me(me): Me, Path(id): Path<String>) -> Answer<AiStatus> {
    Ok(Json(me.ai().forget_computer(&id.into()).await?))
}

/// The work goes on after the answer.
async fn start_task(Me(me): Me, Sent(input): Sent<AiTaskInput>) -> Result<(StatusCode, Json<AiTask>), Refused> {
    Ok((StatusCode::ACCEPTED, Json(me.ai().start(input?).await?)))
}

async fn task(Me(me): Me, Path(id): Path<String>) -> Answer<AiTask> {
    Ok(Json(me.ai().task(&id.into()).await?))
}

fn fits(text: &str, least: usize, most: usize) -> bool {
    (least..=most).contains(&text.chars().count())
}

/// A limit that the type itself does not have, because only what comes from outside is held to it.
fn each<T>(fits: impl Fn(&T) -> bool) -> impl FnOnce(&Vec<T>, &()) -> garde::Result {
    move |all, ()| {
        let wrong = all.iter().position(|one| !fits(one));
        wrong.map_or(Ok(()), |at| {
            Err(garde::Error::new(format!("Number {at} is too long, or empty.")))
        })
    }
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        let ApiError { status, extra, .. } = &self.0;
        let status = StatusCode::from_u16(*status).unwrap_or(StatusCode::SERVICE_UNAVAILABLE);
        let mut answer = (status, Json(self.0.body())).into_response();
        let headers = answer.headers_mut();
        if let Some(seconds) = extra.retry_after_seconds {
            headers.insert(header::RETRY_AFTER, seconds.into());
        }
        if status == StatusCode::UNAUTHORIZED {
            headers.insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        answer
    }
}

#[cfg(test)]
mod tests;
