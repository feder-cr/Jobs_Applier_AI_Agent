//! Resumes on their way in and out: a PDF, and the name of its file.
use axum::http::HeaderMap;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

/// What stands for itself in the name of a file.
const PLAIN: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'(')
    .remove(b')');

/// `shown` is `inline`, or `attachment` for a program.
pub fn as_a_file(shown: &str, name: &str, bytes: Vec<u8>) -> Response {
    let name = utf8_percent_encode(name, PLAIN);
    let disposition = format!("{shown}; filename*=UTF-8''{name}");
    let headers = [(CONTENT_TYPE, "application/pdf"), (CONTENT_DISPOSITION, &disposition)];
    (headers, bytes).into_response()
}

/// The name a program gives its file: percent-encoded, or as it is when it is not.
pub fn name_in(headers: &HeaderMap) -> String {
    let sent = headers.get("x-file-name").map_or(&[][..], |name| name.as_bytes());
    // A header is read one letter a byte.
    let sent: String = sent.iter().copied().map(char::from).collect();
    let read = percent_decode_str(&sent).decode_utf8().map(Into::into);
    read.unwrap_or(sent)
}
