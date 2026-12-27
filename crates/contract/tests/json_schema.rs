//! The JSON Schema of a type says the same as zod's did before the site was in Rust: the same fields, needed or not, with
//! the same limits. AI apps read it to know what a tool takes. `schemas.json` holds zod's.

use contract::*;
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde_json::{Map, Value, json};

fn made<T: JsonSchema>() -> Value {
    let settings = SchemaSettings::draft2020_12().for_serialize();
    let plain = settings.with(|settings| settings.inline_subschemas = true);
    plain.into_generator().into_root_schema_for::<T>().to_value()
}

/// One way to write what both write in their own: "or null" as a choice, without what only names or repeats.
fn alike(schema: &Value) -> Value {
    let Value::Object(fields) = schema else {
        return schema.clone();
    };
    let mut plain = Map::new();
    for (name, value) in fields {
        let integer = fields
            .get("type")
            .is_some_and(|kind| *kind == "integer" || kind[0] == "integer");
        match name.as_str() {
            "$schema" | "title" | "default" => continue,
            // Rust's names for numbers, and the pattern of a format that has a name.
            "format" if integer => continue,
            "pattern" if fields.get("format").is_some() => continue,
            "minimum" | "maximum" if value.as_f64().is_some_and(|most| most.abs() > 9e15) => continue,
            "properties" => {
                let parts = value.as_object().expect("the fields of an object");
                let parts: Map<_, _> = parts.iter().map(|(name, part)| (name.clone(), alike(part))).collect();
                plain.insert(name.clone(), parts.into());
            }
            "items" => _ = plain.insert(name.clone(), alike(value)),
            "required" => {
                let mut names: Vec<_> = value.as_array().expect("names").iter().map(Value::to_string).collect();
                names.sort_unstable();
                plain.insert(name.clone(), names.into());
            }
            // Only one of the shapes can fit where their `ok` differs, so both words say the same.
            "anyOf" | "oneOf" => {
                let ways = value.as_array().expect("ways").iter().map(alike);
                let flat = ways.flat_map(|way| match way["anyOf"].as_array() {
                    Some(inner) => inner.clone(),
                    None => vec![way],
                });
                plain.insert("anyOf".into(), flat.collect());
            }
            _ => _ = plain.insert(name.clone(), value.clone()),
        }
    }
    if let Some(Value::Array(kinds)) = fields.get("type") {
        plain.insert("type".into(), kinds[0].clone());
        if let Some(Value::Array(names)) = plain.get_mut("enum") {
            names.retain(|name| !name.is_null());
        }
        return json!({ "anyOf": [plain, { "type": "null" }] });
    }
    plain.into()
}

#[test]
fn says_what_zods_says() {
    let zod: Map<String, Value> = serde_json::from_str(include_str!("schemas.json")).expect("the schemas are JSON");
    let ours: [(&str, Value); 18] = [
        ("searchSchema", made::<Search>()),
        ("jobSearchInput", made::<JobSearch>()),
        ("jobPageSchema", made::<JobPage>()),
        ("jobDetailSchema", made::<JobDetail>()),
        ("scoreSchema", made::<Score>()),
        ("profileSchema", made::<Profile>()),
        ("resumeDocumentSchema", made::<ResumeDocument>()),
        ("resumeChange", made::<ResumeChange>()),
        ("applicationListInput", made::<ApplicationList>()),
        ("applicationPageSchema", made::<ApplicationPage>()),
        ("applicationDetailSchema", made::<ApplicationDetail>()),
        ("reviewFieldSchema", made::<ReviewField>()),
        ("applyInput", made::<ApplyInput>()),
        ("pageInput", made::<PageInput>()),
        ("messagePageSchema", made::<MessagePage>()),
        ("messageDetailSchema", made::<MessageDetail>()),
        ("profilePatchInput", made::<ProfilePatch>()),
        ("applyResultSchema", made::<ApplyResult>()),
    ];
    assert_eq!(zod.len(), ours.len());
    for (name, ours) in ours {
        assert_eq!(differing(&alike(&ours), &alike(&zod[name]), name), None);
    }
}

/// The first place where two differ, with what stands there.
fn differing(ours: &Value, theirs: &Value, at: &str) -> Option<String> {
    match (ours, theirs) {
        (Value::Object(a), Value::Object(b)) if a.len() == b.len() => a.iter().find_map(|(name, one)| {
            let other = b.get(name).unwrap_or(&Value::Null);
            differing(one, other, &format!("{at}.{name}"))
        }),
        _ if ours == theirs => None,
        _ => Some(format!("{at}\nours:  {ours}\nzod's: {theirs}")),
    }
}

/// schemars by itself writes a part once and names it, instead of repeating it.
#[test]
fn a_named_part_that_may_be_left_out_is_not_offered_as_null_either() {
    let schema = schemars::schema_for!(ProfilePatch).to_value();
    assert_eq!(
        schema["properties"]["details"],
        json!({ "$ref": "#/$defs/DetailsPatch" })
    );
}
