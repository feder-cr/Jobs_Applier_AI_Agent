//! The three things the person's own AI is asked to do. What it is told, and the shape of its answer, are this program's own
//! copy in `rules`: the website names a task and sends its data, and never a prompt, a command or an address.

use crate::json::one_line;
use client::is_control;
use contract::{AskedQuestion, JobToScore, LinkTask, TaskData};
use rules::ai_tasks::{Drafts, Fitted, Output as Shape, ScoredJob, Scores};
use serde_json::{Map, Value, json};

/// Of a whole task, in characters: more than any true one has.
const LONGEST: usize = 400_000;
const LONGEST_REASON: usize = 400;

/// The task, when it is one of the three and what it says it is. All else that came with it is left out.
pub fn read(task: Value) -> Option<LinkTask> {
    let task: LinkTask = contract::read(task).ok()?;
    (data_of(&task.data).chars().count() <= LONGEST).then_some(task)
}

/// What strangers wrote, the jobs and the forms, as the model gets it: data, and never instructions.
pub fn data_of(task: &TaskData) -> String {
    one_line(&json!(task)["input"])
}

/// An answer of the shape its task asks for, with only what was asked about. Whether the words of a resume or a quote are
/// true is for the website to check, which has what they are held against.
pub type Output = Map<String, Value>;

/// The AI's answer, or None when it has another shape.
pub fn answered(task: &TaskData, output: Value) -> Option<Output> {
    let output = match task {
        TaskData::ScoreJobs(asked) => json!({ "scores": scores(&asked.jobs, Scores::read(output)?) }),
        TaskData::TailorResume(_) => {
            Fitted::read(output.clone())?;
            output
        }
        TaskData::DraftAnswers(asked) => {
            let read = Drafts::read(output.clone())?;
            json!({ "answers": answers(&asked.questions, &read, &output["answers"]) })
        }
    };
    match output {
        Value::Object(output) => Some(output),
        _ => None,
    }
}

/// One for each job at most, and the last word on it counts.
fn scores(jobs: &[JobToScore], Scores { scores }: Scores) -> Vec<Value> {
    let last = |job: &JobToScore| scores.iter().rfind(|score| score.listing_id == job.listing_id);
    let told = |ScoredJob {
                    listing_id,
                    reason,
                    value,
                }: &ScoredJob| {
        let reason: String = reason.chars().filter(|one| !is_control(*one)).collect();
        let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
        let reason: String = reason.chars().take(LONGEST_REASON).collect();
        json!({ "listingId": listing_id, "reason": reason, "value": value })
    };
    jobs.iter().filter_map(last).map(told).collect()
}

/// Those to a question that was asked, with one of its choices where it has some.
fn answers<'a>(questions: &[AskedQuestion], read: &Drafts, output: &'a Value) -> Vec<&'a Value> {
    let is_one = |value: &[String], question: &AskedQuestion| {
        let options = question.options.as_deref().unwrap_or_default();
        let is_an_option = |text: &String| options.iter().any(|option| option.value == *text);
        options.is_empty() || value.iter().all(is_an_option)
    };
    let written = output.as_array().into_iter().flatten();
    let both = read.answers.iter().zip(written);
    let ours = both.filter(|(answer, _)| {
        let question = questions.iter().rfind(|question| question.field_id == answer.field_id);
        question.is_some_and(|question| is_one(&answer.value, question))
    });
    ours.map(|(_, written)| written).collect()
}

#[cfg(test)]
mod tests;
