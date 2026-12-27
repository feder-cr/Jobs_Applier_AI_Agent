//! Claude Code tells the model the email address of its Claude account and the folder it runs in. Neither leaves this
//! computer in an answer.

use crate::plans::Output;
use contract::TaskData;
use regex::Regex;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

/// What stands in an answer for one of them.
const HIDDEN: &str = "[hidden]";
static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+").expect("the tests use it"));

/// The answer without every email address that is not in the task's data, and without the folder.
pub fn without_this_computer(output: Output, task: &TaskData, folder: &Path) -> Output {
    let mut known = HashSet::new();
    addresses(&json!(task), &mut known);
    let real = folder.canonicalize().unwrap_or_default();
    let places = [
        folder.as_os_str(),
        real.as_os_str(),
        folder.file_name().unwrap_or_default(),
    ];
    // Windows writes a real place with a mark before it.
    let mut places = places.map(|place| place.to_string_lossy().trim_start_matches(r"\\?\").to_owned());
    // One can be part of another.
    places.sort_by_key(|place| std::cmp::Reverse(place.len()));
    let clean = |text: &str| {
        // An @ the model copied as it was given, \u0040, is an @ again.
        let text = text.replace("\\u0040", "@");
        let is_known = |address: &str| known.contains(&address.to_lowercase());
        let text = EMAIL.replace_all(&text, |found: &regex::Captures<'_>| match &found[0] {
            address if is_known(address) => address.to_owned(),
            _ => HIDDEN.into(),
        });
        let places = places.iter().filter(|place| !place.is_empty());
        places.fold(text.into_owned(), |text, place| text.replace(place.as_str(), HIDDEN))
    };
    let cleaned = output.into_iter().map(|(name, value)| (name, each_text(value, &clean)));
    cleaned.collect()
}

fn addresses(value: &Value, known: &mut HashSet<String>) {
    match value {
        Value::String(text) => known.extend(EMAIL.find_iter(text).map(|found| found.as_str().to_lowercase())),
        Value::Array(items) => items.iter().for_each(|item| addresses(item, known)),
        Value::Object(fields) => fields.values().for_each(|field| addresses(field, known)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn each_text(value: Value, change: &impl Fn(&str) -> String) -> Value {
    match value {
        Value::String(text) => change(&text).into(),
        Value::Array(items) => items.into_iter().map(|item| each_text(item, change)).collect(),
        Value::Object(fields) => {
            let changed = fields.into_iter().map(|(name, field)| (name, each_text(field, change)));
            Value::Object(changed.collect())
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_run_without_spaces_is_looked_through_at_once() {
        let since = std::time::Instant::now();
        let long = format!("{} x@y.example", "a".repeat(60_000));
        let found: Vec<_> = EMAIL.find_iter(&long).map(|found| found.as_str()).collect();
        assert_eq!(found, ["x@y.example"]);
        assert!(since.elapsed().as_secs() < 5, "{:?}", since.elapsed());
    }
}
