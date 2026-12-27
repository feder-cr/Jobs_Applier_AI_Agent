//! Whether what an app sends fits the schema it was given. An app's model reads what is wrong and tries again, so the
//! words are the ones it has always read: those of zod.

use std::fmt::Write;

use contract::trimmed;
use regex::RegexBuilder;
use serde_json::{Map, Value, json};

use super::schema::MOST;

/// One thing that does not fit.
#[derive(Debug, PartialEq)]
pub struct Issue {
    /// The names and places that lead to it.
    path: Vec<Value>,
    message: String,
    /// What it should have been, when it is something else altogether.
    expected: Option<&'static str>,
    /// Whether nothing more can be said of the same value.
    ends: bool,
}

/// What was given, without what the schema does not name and with what goes without saying. `typed` says that a person
/// typed the texts that have a shortest length, and that the blanks around them do not count.
pub fn fitting(schema: &Value, given: Option<&Value>, typed: bool) -> Result<Value, Vec<Issue>> {
    let mut check = Check {
        path: Vec::new(),
        issues: Vec::new(),
        typed,
    };
    let fitting = check.read(schema, given);
    if check.issues.is_empty() {
        Ok(fitting)
    } else {
        Err(check.issues)
    }
}

/// "Invalid input: expected string, received undefined at scores[0].listingId", a line for each.
pub fn in_lines(issues: &[Issue]) -> String {
    let line = |issue: &Issue| {
        let mut line = issue.message.clone();
        for (at, step) in issue.path.iter().enumerate() {
            let _ = match step {
                Value::String(name) if at == 0 => write!(line, " at {name}"),
                Value::String(name) => write!(line, ".{name}"),
                place => write!(line, "[{place}]"),
            };
        }
        line
    };
    issues.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// The same as JSON, which is how a message is refused that is wrong before any tool sees it.
pub fn in_json(issues: &[Issue]) -> String {
    let issue = |issue: &Issue| {
        json!({
            "expected": issue.expected,
            "code": "invalid_type",
            "path": issue.path,
            "message": issue.message,
        })
    };
    let issues: Value = issues.iter().map(issue).collect();
    format!("{issues:#}")
}

struct Check {
    path: Vec<Value>,
    issues: Vec<Issue>,
    typed: bool,
}

impl Check {
    fn read(&mut self, schema: &Value, given: Option<&Value>) -> Value {
        if let Value::Array(ways) = &schema["anyOf"] {
            return self.read_one_of(ways, given);
        }
        match (schema["type"].as_str(), given) {
            (Some("object"), Some(Value::Object(given))) => self.read_fields(schema, given),
            (Some("object"), _) if schema.get("properties").is_none() => self.is_no("record", given),
            (Some("object"), _) => self.is_no("object", given),
            (Some("array"), given) => {
                let items = given.and_then(Value::as_array);
                // What is in a list that is too long is not even read.
                let is_too_long = items
                    .zip(schema["maxItems"].as_u64())
                    .is_some_and(|(items, most)| items.len() as u64 > most);
                let mut read = Vec::new();
                match items {
                    None => _ = self.is_no("array", given),
                    Some(_) if is_too_long => {}
                    Some(items) => {
                        for (at, one) in items.iter().enumerate() {
                            read.push(self.at(at.into(), |check| check.read(&schema["items"], Some(one))));
                        }
                    }
                }
                self.is_as_long(schema, given);
                if is_too_long && let Some(issue) = self.issues.last_mut() {
                    issue.ends = true;
                }
                read.into()
            }
            (Some("string"), given) if schema.get("enum").is_some() => self.read_name(&schema["enum"], given),
            (Some("string"), Some(Value::String(text))) => {
                let is_typed = self.typed && schema.get("minLength").is_some();
                let text = if is_typed { trimmed(text) } else { text };
                let read = Value::from(text);
                self.is_as_long(schema, Some(&read));
                if let Some(pattern) = schema["pattern"].as_str() {
                    let written = RegexBuilder::new(pattern).unicode(false).build();
                    if !written.is_ok_and(|pattern| pattern.is_match(text)) {
                        self.finds(format!("Invalid string: must match pattern /{pattern}/"), None);
                    }
                }
                read
            }
            (Some("string"), _) => {
                self.is_no("string", given);
                self.is_as_long(schema, given);
                Value::Null
            }
            (Some("integer"), Some(Value::Number(number))) => {
                self.read_whole(schema, number);
                number.clone().into()
            }
            (Some("number"), Some(Value::Number(number))) => number.clone().into(),
            (Some("integer" | "number"), _) => self.is_no("number", given),
            (Some("boolean"), Some(Value::Bool(given))) => (*given).into(),
            (Some("boolean"), _) => self.is_no("boolean", given),
            _ => given.cloned().unwrap_or_default(),
        }
    }

    fn read_fields(&mut self, schema: &Value, given: &Map<String, Value>) -> Value {
        let mut read = Map::new();
        let Value::Object(fields) = &schema["properties"] else {
            // A record: its names are free.
            for (name, one) in given {
                let one = self.at(name.as_str().into(), |check| {
                    check.read(&schema["additionalProperties"], Some(one))
                });
                read.insert(name.clone(), one);
            }
            return read.into();
        };
        for (name, field) in fields {
            let needed = schema["required"].as_array();
            let is_needed = needed.is_some_and(|names| names.iter().any(|needed| needed == name));
            let one = match given.get(name).or(field.get("default")) {
                None if !is_needed => continue,
                one => self.at(name.as_str().into(), |check| check.read(field, one)),
            };
            read.insert(name.clone(), one);
        }
        read.into()
    }

    /// The first way that fits. When only one of them is meant, by its kind, what is wrong is what that one says.
    fn read_one_of(&mut self, ways: &[Value], given: Option<&Value>) -> Value {
        if let [way, null] = ways
            && null["type"] == "null"
        {
            return if given == Some(&Value::Null) {
                Value::Null
            } else {
                self.read(way, given)
            };
        }
        let mut meant = Vec::new();
        for way in ways {
            let before = self.issues.len();
            let read = self.read(way, given);
            let issues = self.issues.split_off(before);
            if issues.is_empty() {
                return read;
            }
            if issues.iter().all(|issue| !issue.ends) {
                meant.push(issues);
            }
        }
        match &mut meant[..] {
            [issues] => self.issues.append(issues),
            _ => self.finds("Invalid input".into(), None),
        }
        Value::Null
    }

    fn read_name(&mut self, names: &Value, given: Option<&Value>) -> Value {
        let names = names.as_array().map(Vec::as_slice).unwrap_or_default();
        if let Some(name) = given.filter(|given| names.contains(given)) {
            return name.clone();
        }
        let names: Vec<_> = names.iter().map(Value::to_string).collect();
        self.finds(format!("Invalid option: expected one of {}", names.join("|")), None);
        Value::Null
    }

    fn read_whole(&mut self, schema: &Value, number: &serde_json::Number) {
        let read = number.as_f64().unwrap_or(f64::INFINITY);
        if read.fract() != 0.0 {
            return self.finds("Invalid input: expected int, received number".into(), Some("int"));
        }
        let is_exact = read.abs() <= MOST as f64;
        if !is_exact && read > 0.0 {
            self.finds(format!("Too big: expected int to be <={MOST}"), None);
        } else if !is_exact {
            self.finds(format!("Too small: expected int to be >=-{MOST}"), None);
        }
        let limit = |name: &str| schema[name].as_i64().filter(|limit| limit.abs() != MOST);
        if let Some(least) = limit("minimum").filter(|least| read < *least as f64) {
            self.finds(format!("Too small: expected number to be >={least}"), None);
        }
        if let Some(most) = limit("maximum").filter(|most| read > *most as f64) {
            self.finds(format!("Too big: expected number to be <={most}"), None);
        }
    }

    /// Texts and lists are both held against a length, whichever of the two was asked for.
    fn is_as_long(&mut self, schema: &Value, given: Option<&Value>) {
        let of = if schema["type"] == "array" { "Items" } else { "Length" };
        let (length, kind, unit) = match given {
            Some(Value::String(text)) => (text.chars().count(), "string", "characters"),
            Some(Value::Array(items)) => (items.len(), "array", "items"),
            _ => return,
        };
        let limit = |name: &str| schema[format!("{name}{of}")].as_u64();
        if let Some(least) = limit("min").filter(|least| (length as u64) < *least) {
            self.finds(format!("Too small: expected {kind} to have >={least} {unit}"), None);
        }
        if let Some(most) = limit("max").filter(|most| length as u64 > *most) {
            self.finds(format!("Too big: expected {kind} to have <={most} {unit}"), None);
        }
    }

    fn is_no(&mut self, expected: &'static str, given: Option<&Value>) -> Value {
        let received = match given {
            None => "undefined",
            Some(Value::Null) => "null",
            Some(Value::Bool(_)) => "boolean",
            Some(Value::Number(_)) => "number",
            Some(Value::String(_)) => "string",
            Some(Value::Array(_)) => "array",
            Some(Value::Object(_)) => "object",
        };
        let message = format!("Invalid input: expected {expected}, received {received}");
        self.finds(message, Some(expected));
        Value::Null
    }

    fn finds(&mut self, message: String, expected: Option<&'static str>) {
        let path = self.path.clone();
        self.issues.push(Issue {
            path,
            message,
            expected,
            ends: expected.is_some(),
        });
    }

    fn at<T>(&mut self, step: Value, read: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(step);
        let read = read(self);
        self.path.pop();
        read
    }
}
