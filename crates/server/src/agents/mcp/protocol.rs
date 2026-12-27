//! The messages of the Model Context Protocol, as far as a server speaks them that answers each one for itself.

use contract::whole_numbers;
use http::header::{self, HeaderMap, HeaderName};
use http::{Response, StatusCode};
use serde_json::{Map, Value, json};

use super::agent::Agent;
use super::check::{self, Issue};
use super::tools;
use super::words::{INSTRUCTIONS, first_words};
use crate::agents::door::{empty, says};

/// The versions of the protocol that are spoken here, the newest first.
const VERSIONS: [&str; 5] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05", "2024-10-07"];
const PROMPT: &str = "job_search";

/// Why a message is refused: one of the codes of JSON-RPC, and words.
struct Refusal(i32, String);

const INVALID_PARAMS: i32 = -32602;
const INTERNAL_ERROR: i32 = -32603;

pub async fn answer(agent: &Agent, headers: &HeaderMap, mut message: Value) -> Response<Vec<u8>> {
    let refused = |status, code, words: &str| {
        let error = json!({ "code": code, "message": words });
        says(status, &json!({ "jsonrpc": "2.0", "error": error, "id": null }))
    };
    if !accepts(headers, "application/json") || !accepts(headers, "text/event-stream") {
        let words = "Not Acceptable: Client must accept both application/json and text/event-stream";
        return refused(StatusCode::NOT_ACCEPTABLE, -32000, words);
    }
    if !is_json(headers) {
        let words = "Unsupported Media Type: Content-Type must be application/json";
        return refused(StatusCode::UNSUPPORTED_MEDIA_TYPE, -32000, words);
    }
    whole_numbers(&mut message);
    let Some(id) = read(&message) else {
        let words = "Parse error: Invalid JSON-RPC message";
        return refused(StatusCode::BAD_REQUEST, -32700, words);
    };
    // A client that begins does not know yet which version we agree on.
    let begins = message["method"] == "initialize" && fitting("initialize", &message).is_ok();
    let version = headers.get(HeaderName::from_static("mcp-protocol-version"));
    if let Some(version) = version.filter(|version| !begins && !VERSIONS.iter().any(|known| version == known)) {
        let (version, known) = (String::from_utf8_lossy(version.as_bytes()), VERSIONS.join(", "));
        let words = format!("Bad Request: Unsupported protocol version: {version} (supported versions: {known})");
        return refused(StatusCode::BAD_REQUEST, -32000, &words);
    }
    let Some(id) = id else {
        // Nobody waits for an answer to it.
        return empty(StatusCode::ACCEPTED);
    };
    let answer = match result(agent, &message).await {
        Ok(result) => json!({ "result": result, "jsonrpc": "2.0", "id": id }),
        Err(Refusal(code, words)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": words } })
        }
    };
    says(StatusCode::OK, &answer)
}

fn accepts(headers: &HeaderMap, kind: &str) -> bool {
    let accepted = headers.get_all(header::ACCEPT).iter();
    accepted
        .into_iter()
        .any(|kinds| kinds.to_str().is_ok_and(|kinds| kinds.contains(kind)))
}

/// What stands behind the kind does not matter, unless it is a second kind.
fn is_json(headers: &HeaderMap) -> bool {
    let kind = headers.get(header::CONTENT_TYPE).and_then(|kind| kind.to_str().ok());
    let (kind, rest) = kind.map_or(("", ""), |kind| kind.split_once(';').unwrap_or((kind, "")));
    kind.trim().eq_ignore_ascii_case("application/json") && !rest.contains(',')
}

/// The id of a request, or `Some(None)` for what gets no answer: a notification, and an answer to a question that was
/// never asked. None when this is no message at all.
fn read(message: &Value) -> Option<Option<&Value>> {
    let fields = message.as_object()?;
    let id = match fields.get("id") {
        Some(id) if id.is_string() || id.is_i64() => Some(id),
        Some(_) => return None,
        None => None,
    };
    let has_only = |names: &[&str]| {
        fields
            .keys()
            .all(|name| name == "jsonrpc" || name == "id" || names.contains(&&**name))
    };
    let is_message = fields.get("jsonrpc")? == "2.0"
        && if let Some(method) = fields.get("method") {
            method.is_string() && has_only(&["method", "params"]) && fields.get("params").is_none_or(has_good_meta)
        } else if let Some(result) = fields.get("result") {
            return (id.is_some() && has_only(&["result"]) && has_good_meta(result)).then_some(None);
        } else {
            let error = fields.get("error")?;
            let is_error = error["code"].is_i64() && error["message"].is_string();
            return (is_error && has_only(&["error"])).then_some(None);
        };
    is_message.then_some(id)
}

/// Whether what a message says about itself is as the protocol has it.
fn has_good_meta(params: &Value) -> bool {
    let text = json!({ "type": "string" });
    let related = json!({ "type": "object", "properties": { "taskId": text }, "required": ["taskId"] });
    let token = json!({ "anyOf": [text, { "type": "integer" }] });
    let meta = json!({
        "type": "object",
        "properties": { "progressToken": token, "io.modelcontextprotocol/related-task": related },
    });
    let schema = json!({ "type": "object", "properties": { "_meta": meta } });
    check::fitting(&schema, Some(params), false).is_ok()
}

/// What a request has to carry, held against what it does. The names in it that nobody knows are left out.
fn fitting(method: &str, message: &Value) -> Result<Value, Vec<Issue>> {
    let text = json!({ "type": "string" });
    let task = json!({ "type": "object", "properties": { "ttl": { "type": "number" } } });
    let (fields, needed) = match method {
        "initialize" => (
            json!({
                "protocolVersion": text,
                "capabilities": { "type": "object", "properties": {} },
                "clientInfo": {
                    "type": "object",
                    "properties": { "name": text, "version": text },
                    "required": ["name", "version"],
                },
            }),
            json!(["protocolVersion", "capabilities", "clientInfo"]),
        ),
        "tools/call" => (
            json!({ "task": task, "name": text, "arguments": { "type": "object" } }),
            json!(["name"]),
        ),
        "prompts/get" => (
            json!({ "name": text, "arguments": { "type": "object", "additionalProperties": text } }),
            json!(["name"]),
        ),
        _ => (json!({ "cursor": text }), json!([])),
    };
    let is_needed = if needed == json!([]) {
        json!([])
    } else {
        json!(["params"])
    };
    let params = json!({ "type": "object", "properties": fields, "required": needed });
    let schema = json!({ "type": "object", "properties": { "params": params }, "required": is_needed });
    let mut read = check::fitting(&schema, Some(message), false)?;
    Ok(read["params"].take())
}

async fn result(agent: &Agent, message: &Value) -> Result<Value, Refusal> {
    let method = message["method"].as_str().unwrap_or_default();
    if !matches!(
        method,
        "initialize" | "ping" | "tools/list" | "tools/call" | "prompts/list" | "prompts/get"
    ) {
        return Err(Refusal(-32601, "Method not found".into()));
    }
    if let Value::Object(task) = &message["params"]["task"]
        && task.get("ttl").is_none_or(Value::is_number)
    {
        let words = format!("Server does not support task creation (required for {method})");
        return Err(Refusal(INTERNAL_ERROR, words));
    }
    let given = fitting(method, message).map_err(|issues| Refusal(INTERNAL_ERROR, check::in_json(&issues)))?;
    let none = Value::Object(Map::new());
    let arguments = given.get("arguments").unwrap_or(&none);
    let name = given["name"].as_str().unwrap_or_default();
    Ok(match method {
        "initialize" => begun(agent, &given["protocolVersion"]),
        "tools/list" => tools::list(),
        "tools/call" => tools::call(agent, name, arguments).await,
        "prompts/list" => prompts(),
        "prompts/get" => prompt(name, arguments)?,
        _ => none,
    })
}

fn begun(agent: &Agent, asked: &Value) -> Value {
    let version = VERSIONS.into_iter().find(|version| asked == version);
    json!({
        "protocolVersion": version.unwrap_or(VERSIONS[0]),
        "capabilities": { "tools": { "listChanged": true }, "prompts": { "listChanged": true } },
        "serverInfo": { "name": "aihawk", "title": "AIHawk", "version": "1.0.0", "websiteUrl": agent.site() },
        "instructions": INSTRUCTIONS,
    })
}

fn prompts() -> Value {
    json!({ "prompts": [{
        "name": PROMPT,
        "title": "Search for a job",
        "description": "Finds jobs that fit the resume, scores them, and prepares the ones the person picks.",
        "arguments": [{
            "name": "lookingFor",
            "description": "What to look for, in the person's words.",
            "required": false,
        }],
    }] })
}

fn prompt(name: &str, arguments: &Value) -> Result<Value, Refusal> {
    let refused = |words: String| Refusal(INVALID_PARAMS, format!("MCP error {INVALID_PARAMS}: {words}"));
    if name != PROMPT {
        return Err(refused(format!("Prompt {name} not found")));
    }
    let looking_for = json!({ "type": "string", "maxLength": 500 });
    let schema = json!({ "type": "object", "properties": { "lookingFor": looking_for } });
    let given = check::fitting(&schema, Some(arguments), false).map_err(|issues| {
        let issues = check::in_lines(&issues);
        refused(format!("Invalid arguments for prompt {name}: {issues}"))
    })?;
    let words = first_words(given["lookingFor"].as_str());
    Ok(json!({ "messages": [{ "role": "user", "content": { "type": "text", "text": words } }] }))
}
