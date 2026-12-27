//! What the tools say, and the addresses they send a person to.

/// The beginning of a text, `most` long as JavaScript counts it, and never half a letter.
pub(super) fn first(text: &str, most: usize) -> &str {
    let mut left = most;
    let end = text.char_indices().find(|(_, one)| {
        let fits = one.len_utf16() <= left;
        left = left.saturating_sub(one.len_utf16());
        !fits
    });
    end.map_or(text, |(at, _)| &text[..at])
}
