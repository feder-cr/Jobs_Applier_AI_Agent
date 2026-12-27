//! A resume as pages: laid out once, drawn as a PDF and as a picture.

mod font;
mod layout;
mod lines;
mod page;
mod pdf;
mod picture;
mod templates;
#[cfg(test)]
mod tests;

use contract::{ApiError, Extra};
use layout::Layout;
use page::Block;
use resume::{Language, Paper, ResumeDocument, ResumeLook, clean_document, each_text, labels, refuse_too_long, texts};
use templates::Design;
use unicode_normalization::char::{decompose_canonical, is_combining_mark};

/// A resume laid out in one of the templates.
#[derive(Debug)]
pub struct Drawing {
    pages: Vec<Block>,
    size: (f32, f32),
    title: String,
    author: String,
    language: Language,
}

impl Drawing {
    /// Refuses with 422 `resume_too_long`, and with 422 `cannot_print` and the characters no font of the template has.
    pub fn new(document: &ResumeDocument, look: &ResumeLook) -> Result<Self, ApiError> {
        let resume = clean_document(document);
        refuse_too_long(&resume)?;
        let design = templates::design(look.template);
        refuse_unprintable(&resume, design)?;
        let resume = each_text(&resume, accents_apart);
        let size = match look.paper {
            Paper::Letter => (612.0, 792.0),
            Paper::A4 => (595.28, 841.89),
        };
        let (beside, above) = design.margin;
        let words = labels(look.language);
        let layout = Layout {
            resume: &resume,
            design,
            language: look.language,
            words,
            width: size.0 - 2.0 * beside,
        };
        let mut pages = page::pages(layout.blocks(), size.1 - 2.0 * above);
        for page in &mut pages {
            page.move_by(beside, above);
        }
        let author = resume.basics.name;
        Ok(Self {
            pages,
            size,
            title: format!("{author} {}", words.title).trim().to_owned(),
            author,
            language: look.language,
        })
    }
}

/// Takes a letter with its accents apart where Unicode has no one letter for all of them together. A font may draw it in
/// as many pieces, and each of them needs something in the file to stand for.
fn accents_apart(text: &str) -> String {
    let mut apart = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if letters.peek().copied().is_some_and(is_combining_mark) {
            decompose_canonical(letter, |part| apart.push(part));
        } else {
            apart.push(letter);
        }
    }
    apart
}

/// The renderer would print a wrong letter instead, or none.
fn refuse_unprintable(resume: &ResumeDocument, design: &Design) -> Result<(), ApiError> {
    const MOST_NAMED: usize = 20;
    let mut missing: Vec<char> = Vec::new();
    for letter in texts(resume).iter().flat_map(|(_, text)| text.chars()) {
        let printed = letter == ' ' || design.faces.iter().all(|face| face.font().has(letter));
        if !printed && !missing.contains(&letter) {
            missing.push(letter);
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let characters: Vec<_> = missing.iter().take(MOST_NAMED).map(char::to_string).collect();
    let words = format!(
        "This template cannot print these characters: {}. Write them another way or take them out, or use a PDF of your \
         own.",
        characters.join(" ")
    );
    Err(ApiError::new(422, "cannot_print", words).with(Extra {
        characters,
        ..Extra::default()
    }))
}
