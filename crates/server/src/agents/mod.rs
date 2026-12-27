//! AI apps that a person lets in: how that goes (`oauth`), and what they can do then (`mcp`).

mod door;
mod mcp;
mod oauth;

pub use door::{ADDRESSES, LONGEST_MESSAGE, answer};
pub use oauth::{
    Asked, Client, LONGEST_REQUEST, Request, is_this_computer, let_in, read_request, sweep_agents, turn_away,
};

/// The beginning of a text, `most` long as JavaScript counts it, and never half a letter.
fn first(text: &str, most: usize) -> &str {
    let mut left = most;
    let end = text.char_indices().find(|(_, one)| {
        let fits = one.len_utf16() <= left;
        left = left.saturating_sub(one.len_utf16());
        !fits
    });
    end.map_or(text, |(at, _)| &text[..at])
}

#[cfg(test)]
mod tests;
