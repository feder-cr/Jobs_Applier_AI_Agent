use contract::{
    Applied, ApplyRefusal, JobDetail, JobPage, JobScore, JobSearch, Reply, RequestId, Saved, Score, Search, SearchPatch,
};
use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::agent::Agent;
use super::tools::{Effect, ThisJob, Tool, paged};
use crate::agents::first;

const LONGEST_DESCRIPTION: usize = 20_000;

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

#[derive(Deserialize, JsonSchema)]
#[schemars(transform = paged)]
pub struct FindJobs {
    #[serde(flatten)]
    search: JobSearch,
    /// Leave out jobs that have a score. A page can then be shorter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unscored: bool,
}

#[derive(Serialize, JsonSchema)]
#[serde(transparent)]
#[schemars(transform = without_logo)]
pub struct Found(JobPage);

/// The address of a logo opens nothing in someone's AI.
fn without_logo(schema: &mut Schema) {
    let of_each = "/properties/jobs/items";
    let job = if schema.pointer(of_each).is_some() { of_each } else { "" };
    if let Some(Value::Object(fields)) = schema.pointer_mut(&format!("{job}/properties")) {
        fields.shift_remove("logo");
    }
    if let Some(Value::Array(needed)) = schema.pointer_mut(&format!("{job}/required")) {
        needed.retain(|name| name != "logo");
    }
}

impl Tool for FindJobs {
    const NAME: &str = "find_jobs";
    const TITLE: &str = "Find jobs";
    const DESCRIPTION: &str = "Lists open jobs. With no title, place or filter at all it uses the search the person \
        saved. Each job says whether they applied already and how well it was scored. Its fit is a first guess from 1 to \
        5 by plain rules, which compare titles, skills, years and place with their resume. To go on in the same list, \
        call it again with nextCursor as cursor.";
    const EFFECT: Effect = Effect::Read;
    const FROM_COMPANIES: bool = true;
    const TYPED: bool = true;
    type Gives = Found;

    async fn run(self, agent: &Agent) -> Reply<(String, Found)> {
        let mut page = agent.api.search_jobs(self.search).await?;
        page.jobs.retain(|job| !self.unscored || job.score.is_none());
        let more = if page.next_cursor.is_some() {
            " There are more."
        } else {
            ""
        };
        let unknown = if page.unknown_places.is_empty() {
            String::new()
        } else {
            format!(" No place is called {}.", page.unknown_places.join(" or "))
        };
        let says = format!("{}.{more}{unknown}", count(page.jobs.len(), "job"));
        Ok((says, Found(page)))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GetJob {
    listing_id: ThisJob,
}

#[derive(Serialize, JsonSchema)]
#[serde(transparent)]
#[schemars(transform = without_logo)]
pub struct Read(JobDetail);

impl Tool for GetJob {
    const NAME: &str = "get_job";
    const TITLE: &str = "Read a job";
    const DESCRIPTION: &str = "Reads one job with its description, and by plain rules how well it fits their resume.";
    const EFFECT: Effect = Effect::Read;
    const FROM_COMPANIES: bool = true;
    type Gives = Read;

    async fn run(self, agent: &Agent) -> Reply<(String, Read)> {
        let mut read = agent.api.job(&self.listing_id.0).await?;
        read.description = read
            .description
            .map(|text| first(&text, LONGEST_DESCRIPTION).to_owned());
        Ok((format!("{} at {}.", read.job.title, read.job.company), Read(read)))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct UpdateSearch(SearchPatch);

#[derive(Serialize, JsonSchema)]
pub struct SearchSaved {
    before: Search,
    search: Search,
}

impl Tool for UpdateSearch {
    const NAME: &str = "update_search";
    const TITLE: &str = "Change the saved search";
    const DESCRIPTION: &str = "Changes what the person looks for, which is what find_jobs and the website use by \
        default. Only the fields sent change, and a list replaces the one before it. To look for something once, pass \
        it to find_jobs.";
    const EFFECT: Effect = Effect::Change;
    const TYPED: bool = true;
    type Gives = SearchSaved;

    async fn run(self, agent: &Agent) -> Reply<(String, SearchSaved)> {
        let before = agent.api.profile().await?.search;
        let search = agent.api.update_search(self.0).await?;
        Ok(("The search is saved.".into(), SearchSaved { before, search }))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct SaveJobScores {
    #[schemars(length(min = 1, max = 50))]
    scores: Vec<OneScore>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct OneScore {
    listing_id: ThisJob,
    #[schemars(range(min = 1, max = 5))]
    score: u8,
    #[schemars(length(min = 1, max = 400))]
    reason: String,
}

impl Tool for SaveJobScores {
    const NAME: &str = "save_job_scores";
    const TITLE: &str = "Save job scores";
    const DESCRIPTION: &str = "Saves how well jobs fit the person's resume, from 1 (no fit) to 5 (asks for what they \
        have done), each with a reason of a sentence or two that they see beside the job. A new score replaces the one \
        before it.";
    const EFFECT: Effect = Effect::Add;
    type Gives = Saved;

    async fn run(self, agent: &Agent) -> Reply<(String, Saved)> {
        let scored = self.scores.into_iter().map(|one| JobScore {
            listing_id: one.listing_id.0,
            score: Score {
                value: one.score,
                reason: one.reason,
            },
        });
        let saved = agent.api.save_scores(scored.collect()).await?;
        let n = usize::try_from(saved.saved).unwrap_or_default();
        Ok((format!("Saved {}.", count(n, "score")), saved))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrepareApplications {
    #[schemars(length(min = 1, max = contract::MAX_JOBS_PER_APPLY))]
    listing_ids: Vec<ThisJob>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Prepared {
    started: Vec<Started>,
    not_started: Vec<NotStarted>,
    applications_left: i64,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Started {
    listing_id: ThisJob,
    application_id: String,
    read_at: String,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct NotStarted {
    listing_id: ThisJob,
    code: String,
    message: String,
    decide_at: Option<String>,
}

impl Tool for PrepareApplications {
    const NAME: &str = "prepare_applications";
    const TITLE: &str = "Prepare applications";
    const DESCRIPTION: &str = "Has the employer's form filled in for each of these jobs. Nothing is sent: the person \
        reads each form on the website and sends it from there. Call it for jobs the person chose. A job whose form \
        cannot be shown first is not started, and the person decides about it on the website.";
    const EFFECT: Effect = Effect::Add;
    type Gives = Prepared;

    async fn run(self, agent: &Agent) -> Reply<(String, Prepared)> {
        let request = RequestId::new(Uuid::new_v4().to_string());
        let listings = self.listing_ids.into_iter().map(|job| job.0).collect();
        let result = agent.api.prepare(request, listings).await?;
        let (mut started, mut not_started) = (Vec::new(), Vec::new());
        for applied in result.results {
            match applied {
                Applied::Started {
                    listing_id,
                    application,
                    ..
                } => {
                    let id = application.application_id;
                    started.push(Started {
                        listing_id: ThisJob(listing_id.unwrap_or_else(|| "".into())),
                        read_at: agent.page(&format!("/applications/{id}/review")),
                        application_id: id.into_string(),
                    });
                }
                Applied::NotStarted {
                    listing_id,
                    code,
                    message,
                    ..
                } => not_started.push(NotStarted {
                    listing_id: ThisJob(listing_id.unwrap_or_else(|| "".into())),
                    code: code.as_str().into(),
                    message,
                    decide_at: (code == ApplyRefusal::NotReviewable).then(|| agent.page("/jobs")),
                }),
            }
        }
        let says = if started.is_empty() {
            "Nothing was started. Each job says why.".into()
        } else {
            format!(
                "{} being filled in, which takes a few minutes. Nothing is sent until the person reads each one and \
                 sends it at {}.",
                count(started.len(), "form"),
                agent.page("/applications"),
            )
        };
        let prepared = Prepared {
            started,
            not_started,
            applications_left: result.applications_left.total,
        };
        Ok((says, prepared))
    }
}
