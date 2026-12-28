//! What comes back, made safe to show.

use serde_json::Value;

/// JSON as JavaScript writes it. It cuts a text in the middle of an emoji without a word, and the half that is left stops
/// serde from reading anything of the answer: each half becomes a question mark first.
pub fn read_json(bytes: &[u8]) -> Option<Value> {
    serde_json::from_slice(bytes)
        .or_else(|_| serde_json::from_slice(&without_halves(bytes)))
        .ok()
}

fn without_halves(bytes: &[u8]) -> Vec<u8> {
    let unit = |at: usize| {
        let hex = bytes.get(at..at + 6)?.strip_prefix(b"\\u")?;
        u16::from_str_radix(str::from_utf8(hex).ok()?, 16).ok()
    };
    let mut whole = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let taken = match unit(at) {
            Some(0xd800..=0xdbff) if matches!(unit(at + 6), Some(0xdc00..=0xdfff)) => 12,
            Some(0xd800..=0xdfff) => {
                whole.push(b'?');
                at += 6;
                continue;
            }
            // A backslash takes what follows it along: `\\ud83d` is not half an emoji.
            _ if byte == b'\\' => 2,
            _ => 1,
        };
        let end = (at + taken).min(bytes.len());
        whole.extend_from_slice(&bytes[at..end]);
        at = end;
    }
    whole
}

/// Employers write the forms, the postings and the mail. A control character in them could move a terminal's cursor or
/// repaint its screen, and one that turns the direction of the text could make a word read as another.
pub fn is_control(one: char) -> bool {
    matches!(one, '\0'..='\x08' | '\x0b'..='\x1f' | '\x7f'..='\u{9f}' | '\u{61c}' | '\u{200e}' | '\u{200f}'
        | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub(crate) fn clean(value: &mut Value) {
    match value {
        Value::String(text) => text.retain(|one| !is_control(one)),
        Value::Array(items) => items.iter_mut().for_each(clean),
        Value::Object(fields) => fields.values_mut().for_each(clean),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn half_an_emoji_is_a_question_mark_and_the_rest_is_read() {
        let read = |text: &str| read_json(text.as_bytes()).unwrap();
        assert_eq!(
            read(r#"{"a":"Robots \ud83d...","b":"\ud83e\udd85"}"#),
            json!({ "a": "Robots ?...", "b": "🦅" })
        );
        assert_eq!(read(r#"["\udd85","\ud83d\ud83e\udd85"]"#), json!(["?", "?🦅"]));
        // A backslash that was meant as one.
        assert_eq!(read(r#"["\\ud83d","\ud83d"]"#), json!(["\\ud83d", "?"]));
        assert_eq!(read_json(br#"["\ud8"#), None);
        assert_eq!(read_json(b"<html>"), None);
    }

    #[test]
    fn what_a_company_writes_cannot_move_the_cursor_or_turn_the_text() {
        let mut job = json!({ "title": "Engineer\x1b[2J\x07 \u{202e}renignE", "locations": ["Ber\u{9b}lin\r"], "description": "a\n\n\t- b" });
        clean(&mut job);
        assert_eq!(
            job,
            json!({ "title": "Engineer[2J renignE", "locations": ["Berlin"], "description": "a\n\n\t- b" })
        );
    }
}
