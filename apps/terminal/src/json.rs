//! JSON as the version in Python wrote it, letter by letter, so that nothing that reads it sees a change.

use serde::Serialize;
use serde_json::Value;
use serde_json::ser::{Formatter, Serializer};
use std::io;

/// On one line, with a space after each comma and colon.
struct OneLine;

impl Formatter for OneLine {
    fn begin_array_value<W: ?Sized + io::Write>(&mut self, to: &mut W, is_first: bool) -> io::Result<()> {
        if is_first { Ok(()) } else { to.write_all(b", ") }
    }

    fn begin_object_key<W: ?Sized + io::Write>(&mut self, to: &mut W, is_first: bool) -> io::Result<()> {
        if is_first { Ok(()) } else { to.write_all(b", ") }
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, to: &mut W) -> io::Result<()> {
        to.write_all(b": ")
    }
}

pub fn one_line(value: &Value) -> String {
    let mut written = Vec::new();
    let done = value.serialize(&mut Serializer::with_formatter(&mut written, OneLine));
    done.expect("a value is JSON, and memory takes it");
    String::from_utf8(written).expect("JSON of texts is a text")
}

/// Over several lines.
pub fn pretty(value: &Value) -> String {
    format!("{value:#}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn it_is_written_as_python_writes_it() {
        let value = json!({ "a": [1, 2.5, "é\"\n🦅"], "b": {}, "c": [], "d": { "e": null, "f": true } });
        assert_eq!(
            one_line(&value),
            r#"{"a": [1, 2.5, "é\"\n🦅"], "b": {}, "c": [], "d": {"e": null, "f": true}}"#
        );
        assert_eq!(
            pretty(&value),
            "{\n  \"a\": [\n    1,\n    2.5,\n    \"é\\\"\\n🦅\"\n  ],\n  \"b\": {},\n  \"c\": [],\n  \"d\": {\n    \"e\": null,\n    \"f\": true\n  }\n}"
        );
    }
}
