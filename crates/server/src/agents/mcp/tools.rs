//! What a tool is, and how it answers: a sentence for the agent and the data in fields. Refusals say what happened and
//! what to do.

use std::sync::LazyLock;

use contract::{ApiError, ApplicationId, ListingId, Place, Problem, Reply};
use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use schemars::{JsonSchema, Schema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::agent::Agent;
use super::words::FROM_COMPANIES;
use super::{applications, check, jobs, person, schema};
use crate::told;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Changes nothing.
    Read,
    /// Puts something new beside what is there.
    Add,
    /// Replaces what the person had.
    Change,
}

/// A tool is what it takes: its fields are its input, with their limits and what an app is told of each.
pub trait Tool: DeserializeOwned + JsonSchema + Send + 'static {
    const NAME: &'static str;
    const TITLE: &'static str;
    const DESCRIPTION: &'static str;
    const EFFECT: Effect;
    /// Whether employers wrote some of what it answers.
    const FROM_COMPANIES: bool = false;
    /// Whether a person may have typed the texts it takes, so that the blanks around them do not count.
    const TYPED: bool = false;
    type Gives: Serialize + JsonSchema;

    fn run(self, agent: &Agent) -> impl Future<Output = Reply<(String, Self::Gives)>> + Send;
}

/// What is said, and what the schema of the tool describes.
type Given = Reply<(String, Value)>;

/// A tool as `tools/list` has it, and the way to call it.
struct Listed {
    name: &'static str,
    definition: Value,
    typed: bool,
    run: fn(&Agent, Value) -> BoxFuture<'_, Given>,
}

fn listed<T: Tool>() -> Listed {
    let description = if T::FROM_COMPANIES {
        format!("{} {FROM_COMPANIES}", T::DESCRIPTION)
    } else {
        T::DESCRIPTION.into()
    };
    let definition = json!({
        "name": T::NAME,
        "title": T::TITLE,
        "description": description,
        "inputSchema": schema::takes::<T>(),
        "annotations": {
            "title": T::TITLE,
            "readOnlyHint": T::EFFECT == Effect::Read,
            "destructiveHint": T::EFFECT == Effect::Change,
            "idempotentHint": T::EFFECT != Effect::Add,
            "openWorldHint": false,
        },
        "execution": { "taskSupport": "forbidden" },
        "outputSchema": schema::gives::<T::Gives>(),
    });
    Listed {
        name: T::NAME,
        definition,
        typed: T::TYPED,
        run: |agent, given| run::<T>(agent, given).boxed(),
    }
}

async fn run<T: Tool>(agent: &Agent, given: Value) -> Reply<(String, Value)> {
    let tool: T = told(T::NAME, serde_json::from_value(given).map_err(Into::into))?;
    let (says, gives) = tool.run(agent).await?;
    let gives = told(T::NAME, serde_json::to_value(gives).map_err(Into::into))?;
    Ok((says, gives))
}

static TOOLS: LazyLock<[Listed; 14]> = LazyLock::new(|| {
    [
        listed::<jobs::FindJobs>(),
        listed::<jobs::GetJob>(),
        listed::<jobs::UpdateSearch>(),
        listed::<jobs::SaveJobScores>(),
        listed::<jobs::PrepareApplications>(),
        listed::<person::GetProfile>(),
        listed::<person::GetResumeText>(),
        listed::<person::ProposeTailoredResume>(),
        listed::<person::ListMessages>(),
        listed::<person::ReadMessage>(),
        listed::<applications::ListApplications>(),
        listed::<applications::GetApplication>(),
        listed::<applications::ReadReview>(),
        listed::<applications::DraftAnswers>(),
    ]
});

/// The answer to `tools/list`.
pub fn list() -> Value {
    let tools: Vec<_> = TOOLS.iter().map(|tool| &tool.definition).collect();
    json!({ "tools": tools })
}

/// The answer to `tools/call`. A refusal is an answer too: the agent reads it and can try again.
pub async fn call(agent: &Agent, name: &str, arguments: &Value) -> Value {
    let refused = |words: String| json!({ "content": [text(&words)], "isError": true });
    let Some(tool) = TOOLS.iter().find(|tool| tool.name == name) else {
        return refused(format!("MCP error -32602: Tool {name} not found"));
    };
    let given = match check::fitting(&tool.definition["inputSchema"], Some(arguments), tool.typed) {
        Ok(given) => given,
        Err(issues) => {
            let words = "MCP error -32602: Input validation error: Invalid arguments for tool";
            return refused(format!("{words} {name}: {}", check::in_lines(&issues)));
        }
    };
    match (tool.run)(agent, given).await {
        Ok((says, gives)) => {
            let gives = schema::only(&tool.definition["outputSchema"], gives);
            // Some apps give their model only the text of a result, so the data is there a second time, as the protocol
            // advises.
            json!({ "content": [text(&says), text(&gives.to_string())], "structuredContent": gives })
        }
        Err(refusal) => refused(in_words(&refusal)),
    }
}

fn text(words: &str) -> Value {
    json!({ "type": "text", "text": words })
}

fn in_words(refusal: &ApiError) -> String {
    let problems = refusal.extra.problems.iter().map(|Problem { at, message }| match at {
        Place::Path(path) => (path.as_str(), message),
        Place::FieldId(field) => (field.as_str(), message),
    });
    let fields = refusal.extra.fields.iter();
    let details = problems.chain(fields.map(|(field, message)| (field.as_str(), message)));
    details.fold(refusal.message.clone(), |words, (at, message)| {
        format!("{words}\n- {at}: {message}")
    })
}

/// The listingId of a job from find_jobs.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(inline)]
pub struct ThisJob(#[schemars(length(min = 1, max = 128))] pub ListingId);

/// The applicationId from list_applications or prepare_applications.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(inline)]
pub struct ThisApplication(#[schemars(length(min = 1, max = 128))] pub ApplicationId);

/// An agent reads less at once than a page of the site shows.
pub fn paged(schema: &mut Schema) {
    let limit = json!({ "type": "integer", "minimum": 1, "maximum": 50, "default": 20 });
    schema.ensure_object()["properties"]["limit"] = limit;
}
