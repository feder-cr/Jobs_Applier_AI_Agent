//! The pages of words: how AIHawk works, and the legal ones. The server draws them, and they are whole as they are sent, so
//! the browser gets no program with them and the program has nothing of them in it.
mod about;
mod frame;
mod legal;
mod window;

pub use about::About;
pub use legal::{Privacy, Terms};

/// "a, b or c"
fn either(words: &[String]) -> String {
    match words.split_last() {
        Some((last, others)) if !others.is_empty() => format!("{} or {last}", others.join(", ")),
        _ => words.concat(),
    }
}
