//! What a tool takes and what it gives, as JSON Schema, made from the types that hold it. An app gives these schemas to
//! its model and may keep them, so they are written to the letter as they have always been: in the manner of zod.

use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde_json::{Map, Value, json};

/// The largest whole number JavaScript counts exactly.
pub const MOST: i64 = 9_007_199_254_740_991;

pub fn takes<T: JsonSchema>() -> Value {
    made::<T>(false)
}

/// A schema of an answer says that there is nothing else in it.
pub fn gives<T: JsonSchema>() -> Value {
    made::<T>(true)
}

fn made<T: JsonSchema>(closed: bool) -> Value {
    // Not every app follows a reference, so each part is written where it belongs.
    let settings = SchemaSettings::draft2020_12().for_serialize();
    let settings = settings.with(|settings| settings.inline_subschemas = true);
    let schema = settings.into_generator().into_root_schema_for::<T>().to_value();
    let mut made = json!({ "$schema": "http://json-schema.org/draft-07/schema#" });
    if let (Value::Object(made), Value::Object(schema)) = (&mut made, written(&schema, closed)) {
        made.extend(schema);
    }
    made
}

fn written(schema: &Value, closed: bool) -> Value {
    if let Value::Array(kinds) = &schema["type"] {
        let mut kind = schema.clone();
        kind["type"] = kinds[0].clone();
        if let Some(Value::Array(names)) = kind.get_mut("enum") {
            names.retain(|name| !name.is_null());
        }
        return or_null(written(&kind, closed));
    }
    if let Value::Array(ways) = &schema["anyOf"] {
        let (null, ways): (Vec<_>, Vec<_>) = ways.iter().partition(|way| way["type"] == "null");
        let mut ways: Vec<_> = ways.into_iter().map(|way| written(way, closed)).collect();
        let way = if ways.len() == 1 {
            ways.remove(0)
        } else {
            json!({ "anyOf": ways })
        };
        return if null.is_empty() { way } else { or_null(way) };
    }
    let mut made = Map::new();
    for name in [
        "default",
        "minItems",
        "maxItems",
        "type",
        "minLength",
        "maxLength",
        "pattern",
        "enum",
        "minimum",
        "maximum",
        "items",
        "properties",
        "required",
        "additionalProperties",
        "description",
    ] {
        let part = match (name, schema.get(name)) {
            ("minimum", None) if schema["type"] == "integer" => Some((-MOST).into()),
            ("maximum", None) if schema["type"] == "integer" => Some(MOST.into()),
            ("additionalProperties", _) => (closed && schema["type"] == "object").then_some(false.into()),
            ("properties", None) if schema["type"] == "object" => Some(json!({})),
            ("properties", Some(Value::Object(fields))) => {
                let field = |(name, part)| (String::clone(name), written_field(schema, name, part, closed));
                Some(fields.iter().map(field).collect())
            }
            ("items", Some(items)) => Some(written(items, closed)),
            (_, part) => part.cloned(),
        };
        made.extend(part.map(|part| (name.to_owned(), part)));
    }
    made.into()
}

/// What may be left out has its description in front.
fn written_field(of: &Value, name: &str, field: &Value, closed: bool) -> Value {
    let mut field = written(field, closed);
    let is_needed = of["required"]
        .as_array()
        .is_some_and(|names| names.iter().any(|needed| needed == name));
    if let (false, Value::Object(parts)) = (is_needed, &mut field)
        && let Some(description) = parts.shift_remove("description")
    {
        parts.shift_insert(0, "description".into(), description);
    }
    field
}

fn or_null(schema: Value) -> Value {
    match &schema {
        Value::Object(parts) if parts.len() == 1 && parts.contains_key("type") => {
            json!({ "type": [schema["type"], "null"] })
        }
        _ => json!({ "anyOf": [schema, { "type": "null" }] }),
    }
}

/// Only what the schema of an answer names, in its order: an app that knows the schema refuses an answer with anything
/// more in it.
pub fn only(schema: &Value, given: Value) -> Value {
    let schema = match &schema["anyOf"] {
        Value::Array(ways) if ways[1]["type"] == "null" => &ways[0],
        _ => schema,
    };
    match (given, &schema["properties"], &schema["items"]) {
        (Value::Object(mut given), Value::Object(fields), _) => {
            let field = |(name, field): (&String, &Value)| Some((name.clone(), only(field, given.shift_remove(name)?)));
            fields.iter().filter_map(field).collect()
        }
        (Value::Array(given), _, items @ Value::Object(_)) => given.into_iter().map(|one| only(items, one)).collect(),
        (given, ..) => given,
    }
}
