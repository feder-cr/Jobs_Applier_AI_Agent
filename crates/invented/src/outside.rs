//! What the invented site takes from the real world.

use chrono::{DateTime, Utc};
use contract::{ApiError, Extra, Reply, ResumeDocument, ResumeLook};
use resume::{refuse_too_long, texts};

/// The time, and PDFs. Handed in, because what draws and reads a PDF is large and has no place in a browser, and
/// because a test does not wait.
pub trait Outside: Send + Sync {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }

    /// A resume as a PDF.
    fn draw(&self, document: &ResumeDocument, look: &ResumeLook) -> Reply<Vec<u8>>;

    /// Its pages as pictures. None where nothing draws them.
    fn pictures(&self, _: &ResumeDocument, _: &ResumeLook) -> Reply<Vec<String>> {
        Ok(Vec::new())
    }

    /// The resume in a PDF, with the paths of what was guessed. None when its parts cannot be told apart.
    fn read(&self, pdf: &[u8]) -> Option<(ResumeDocument, Vec<String>)>;
}

/// For where nothing draws a PDF. What it makes is one in name only: it reads it back, and no viewer opens it.
pub struct Pretend;

const START: &[u8] = b"%PDF-";

impl Outside for Pretend {
    fn draw(&self, document: &ResumeDocument, _: &ResumeLook) -> Reply<Vec<u8>> {
        refuse_too_long(document)?;
        // The fonts end where Chinese, Japanese and Korean begin.
        let texts = texts(document);
        let missing = texts
            .iter()
            .flat_map(|(_, text)| text.chars())
            .filter(|one| *one >= '\u{2e80}');
        let mut characters: Vec<_> = missing.map(String::from).collect();
        characters.sort();
        characters.dedup();
        characters.truncate(20);
        if characters.is_empty() {
            let json = serde_json::to_vec(document).expect("a resume is texts and lists of them");
            return Ok([START, &json].concat());
        }
        let words = format!(
            "This template cannot print these characters: {}. Write them another way or take them out, or use a PDF of \
             your own.",
            characters.join(" ")
        );
        Err(ApiError::new(422, "cannot_print", words).with(Extra {
            characters,
            ..Extra::default()
        }))
    }

    fn read(&self, pdf: &[u8]) -> Option<(ResumeDocument, Vec<String>)> {
        let document = serde_json::from_slice(pdf.strip_prefix(START)?).ok()?;
        Some((document, vec![]))
    }
}
