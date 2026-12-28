use contract::{
    Application, ApplicationDetail, ApplicationList, ApplicationStatus, Counts, FieldId, ProposedAnswer, Reply,
    ReviewField, Time, Words,
};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::agent::Agent;
use super::tools::{Effect, ThisApplication, Tool, paged};

/// A list of countries says little and fills an agent's memory, unless it is the question that is open.
const MOST_OPTIONS: usize = 30;

/// An application, and the way there. That is for whoever reads this, and not for an app.
#[derive(Serialize, JsonSchema)]
#[schemars(description = "")]
pub struct There<T> {
    #[serde(flatten)]
    application: T,
    /// Where the person reads and decides about it.
    page: String,
}

fn page_of(agent: &Agent, application: &Application) -> String {
    let to_read = if application.status == ApplicationStatus::NeedsReview {
        "/review"
    } else {
        ""
    };
    agent.page(&format!("/applications/{}{to_read}", application.application_id))
}

fn there(agent: &Agent, application: Application) -> There<Application> {
    let page = page_of(agent, &application);
    There { application, page }
}

#[derive(Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(transform = paged)]
pub struct ListApplications(ApplicationList);

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    applications: Vec<There<Application>>,
    next_cursor: Option<String>,
    counts: Counts,
}

impl Tool for ListApplications {
    const NAME: &str = "list_applications";
    const TITLE: &str = "List applications";
    const DESCRIPTION: &str = "Lists the person's applications, newest first, with how many wait for them. \
        needs_review: the form is filled in and waits to be read. needs_answers: the employer asked something more, \
        which the person answers on its page. sending: being filled in or on its way. not_confirmed: sent, and the \
        employer's site did not say that it arrived.";
    const EFFECT: Effect = Effect::Read;
    type Gives = Page;

    async fn run(self, agent: &Agent) -> Reply<(String, Page)> {
        let found = agent.api.applications(self.0).await?;
        let Counts {
            waiting,
            sending,
            sent,
            failed,
        } = found.counts;
        let says = format!("{waiting} waiting for the person, {sending} on their way, {sent} sent, {failed} failed.");
        let applications = found.applications.into_iter().map(|one| there(agent, one)).collect();
        let page = Page {
            applications,
            next_cursor: found.next_cursor,
            counts: found.counts,
        };
        Ok((says, page))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GetApplication {
    application_id: ThisApplication,
}

impl Tool for GetApplication {
    const NAME: &str = "get_application";
    const TITLE: &str = "Read an application";
    const DESCRIPTION: &str = "Reads one application: where it stands, what the employer still asks, and the answers \
        it was sent with.";
    const EFFECT: Effect = Effect::Read;
    const FROM_COMPANIES: bool = true;
    type Gives = There<ApplicationDetail>;

    async fn run(self, agent: &Agent) -> Reply<(String, There<ApplicationDetail>)> {
        let read = agent.api.application(&self.application_id.0).await?;
        let says = format!("Its status is {}.", read.application.status.as_str());
        let page = page_of(agent, &read.application);
        Ok((
            says,
            There {
                application: read,
                page,
            },
        ))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadReview {
    application_id: ThisApplication,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Form {
    application: There<Application>,
    #[schemars(transform = for_an_agent)]
    fields: Vec<ReviewField>,
    expires_at: Time,
}

/// Without what only the page of the form has a use for.
fn for_an_agent(fields: &mut Schema) {
    let of_the_page = ["removable", "links"];
    if let Some(Value::Object(fields)) = fields.pointer_mut("/items/properties") {
        fields.retain(|name, _| !of_the_page.contains(&name.as_str()));
    }
    if let Some(Value::Array(needed)) = fields.pointer_mut("/items/required") {
        needed.retain(|name| !of_the_page.iter().any(|one| name == one));
    }
}

impl Tool for ReadReview {
    const NAME: &str = "read_review";
    const TITLE: &str = "Read a filled form";
    const DESCRIPTION: &str = "Reads the employer's form of an application with the status needs_review, as it is \
        filled in now. needsAnswer marks what is still open. A long list of options is left out where the question has \
        an answer already.";
    const EFFECT: Effect = Effect::Read;
    const FROM_COMPANIES: bool = true;
    type Gives = Form;

    async fn run(self, agent: &Agent) -> Reply<(String, Form)> {
        let review = agent.api.review(&self.application_id.0).await?;
        let mut fields = review.fields;
        for field in fields.iter_mut().filter(|field| !field.needs_answer) {
            field.options.take_if(|options| options.len() > MOST_OPTIONS);
        }
        let open = fields.iter().filter(|field| field.needs_answer).count();
        let application = there(agent, review.application);
        let says = format!(
            "{open} of {} fields still need an answer. The person sends it at {}.",
            fields.len(),
            application.page,
        );
        let form = Form {
            application,
            fields,
            expires_at: review.expires_at,
        };
        Ok((says, form))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DraftAnswers {
    application_id: ThisApplication,
    #[schemars(length(min = 1, max = 100))]
    drafts: Vec<Draft>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Draft {
    #[schemars(length(min = 1, max = 640))]
    field_id: FieldId,
    #[schemars(schema_with = "one_or_several")]
    value: Words,
    #[schemars(length(min = 1, max = 1000))]
    basis: String,
}

fn one_or_several(_: &mut SchemaGenerator) -> Schema {
    let several = json!({ "type": "string", "maxLength": 1000 });
    json_schema!({ "anyOf": [
        { "type": "string", "minLength": 1, "maxLength": 10_000 },
        { "type": "array", "minItems": 1, "maxItems": 200, "items": several },
    ] })
}

#[derive(Serialize, JsonSchema)]
pub struct Kept {
    saved: i64,
    /// Where the person reads and decides about it.
    page: String,
}

impl Tool for DraftAnswers {
    const NAME: &str = "draft_answers";
    const TITLE: &str = "Propose answers";
    const DESCRIPTION: &str = "Keeps proposed answers beside the questions of a filled form. The person sees each one \
        with its basis and uses it or not, so nothing is answered by this. The basis says where the answer comes from: \
        words of the resume, a detail in the profile, or what the person told you. When none of them says it, ask the \
        person. For a question with options, the value is that of an option, or several of them where the question \
        takes several.";
    const EFFECT: Effect = Effect::Add;
    type Gives = Kept;

    async fn run(self, agent: &Agent) -> Reply<(String, Kept)> {
        let id = &self.application_id.0;
        let drafts = self.drafts.into_iter().map(|draft| ProposedAnswer {
            field_id: draft.field_id,
            value: draft.value,
            basis: draft.basis,
        });
        let saved = agent.api.save_answer_drafts(id, drafts.collect()).await?.saved;
        let page = agent.page(&format!("/applications/{id}/review"));
        let says = format!("Kept as proposals. The person decides about them at {page}.");
        Ok((says, Kept { saved, page }))
    }
}
