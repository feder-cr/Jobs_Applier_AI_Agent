//! The text of a PDF with the place of every piece, as the layout rules need it, and the addresses behind the words.

use hayro_cmap::BfString;
use hayro_interpret::font::{Glyph, GlyphRun};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache,
    InterpreterSettings, RenderContent, SoftMask, interpret_page,
};
use hayro_syntax::Pdf;
use hayro_syntax::object::{Array, Dict, String as PdfString};
use hayro_syntax::page::Page;
use kurbo::{Affine, BezPath, Point, Rect, Vec2};
use serde::{Deserialize, Serialize};
use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};
use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};
use url::Url;

/// No resume has more.
const MOST_PAGES: usize = 20;
const MOST_CHARACTERS: usize = 500_000;

/// A run of letters where the page has it, in points from the lower left corner.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Item {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// The next one stands on another line.
    ends_line: bool,
}

impl Item {
    pub fn right(&self) -> f64 {
        self.x + self.width
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfText {
    /// Line by line, in the order the file has them.
    pub text: String,
    /// The addresses behind its words, "LinkedIn" for one.
    pub links: Vec<String>,
}

fn open(bytes: Vec<u8>) -> Option<Pdf> {
    Pdf::new(bytes).ok().filter(|pdf| !pdf.pages().is_empty())
}

/// None when the file is damaged, locked with a password, or no PDF at all.
pub fn read_text(bytes: Vec<u8>) -> Option<PdfText> {
    let pdf = open(bytes)?;
    let mut text = String::new();
    for (at, page) in read(&pdf).enumerate() {
        text += if at > 0 { "\n" } else { "" };
        for item in page {
            text += &item.text;
            text += if item.ends_line { "\n" } else { "" };
        }
    }
    let links = pdf.pages().iter().take(MOST_PAGES).flat_map(links_on).collect();
    Some(PdfText {
        text: super::cut(&text, MOST_CHARACTERS).to_owned(),
        links,
    })
}

/// The pieces of every page. None as above.
pub(super) fn pages(bytes: Vec<u8>) -> Option<Vec<Vec<Item>>> {
    let pdf = open(bytes)?;
    Some(read(&pdf).collect())
}

fn read(pdf: &Pdf) -> impl Iterator<Item = Vec<Item>> {
    let cache = InterpreterCache::new();
    pdf.pages().iter().take(MOST_PAGES).map(move |page| {
        let settings = InterpreterSettings {
            render_content: RenderContent::PAGE,
            ..InterpreterSettings::default()
        };
        // Text beside the page is text too: the area is as large as any page.
        let anywhere = Rect::new(0.0, 0.0, 1e6, 1e6);
        let mut context = Context::new(Affine::IDENTITY, anywhere, &cache, pdf.xref(), settings);
        let mut pen = Pen::default();
        interpret_page(page, &mut context, &mut pen);
        for item in &mut pen.items {
            item.text = in_reading_order(std::mem::take(&mut item.text));
        }
        pen.items
    })
}

fn links_on(page: &Page) -> Vec<String> {
    let notes = page.raw().get::<Array<'_>>("Annots");
    let address = |note: Dict<'_>| {
        let written = note.get::<Dict<'_>>("A")?.get::<PdfString<'_>>("URI")?;
        let address = Url::parse(&String::from_utf8_lossy(written.as_bytes())).ok()?;
        matches!(address.scheme(), "http" | "https" | "ftp" | "mailto" | "tel").then(|| address.into())
    };
    notes
        .iter()
        .flat_map(|notes| notes.iter::<Dict<'_>>())
        .filter_map(address)
        .collect()
}

/// Takes down what a page draws. When two runs are one piece, a word apart or on another line is decided as PDF.js does:
/// the rules of the layout were made on what it gives.
#[derive(Default)]
struct Pen {
    items: Vec<Item>,
    letters: usize,
    /// The file wrote a space since the last letter.
    spaced: bool,
}

impl Pen {
    fn put(&mut self, text: &str, at: Point, along: Vec2, height: f64) {
        self.letters += text.len();
        if self.letters > MOST_CHARACTERS || text.is_empty() {
            return;
        }
        // A space counts for the room it leaves: some files close it up again, and it stands in the middle of a word.
        if text.chars().all(char::is_whitespace) {
            self.spaced = true;
            return;
        }
        // An accent stands on the letter before it, whatever room its font gives it.
        let is_accent = |one: char| one.general_category() == GeneralCategory::NonspacingMark;
        if text.chars().all(is_accent)
            && let Some(last) = self.items.last_mut()
        {
            last.text += text;
            return;
        }
        let width = along.hypot();
        let spaced = std::mem::take(&mut self.spaced);
        if let Some(last) = self.items.last_mut() {
            let off = (last.y - at.y).abs();
            let gap = at.x - last.right();
            // A word apart: a tenth of the size, or a thirtieth when a space was written.
            let space = gap > height * if spaced { 0.03 } else { 0.102 };
            let near = gap < 0.6 * last.height.max(1.0);
            let back = gap < -0.2 * last.height.max(1.0);
            if off > last.height.max(1.0) * if back { 0.5 } else { 1.0 } {
                last.ends_line = true;
            } else if !back && near && off <= 0.25 * last.height.max(1.0) && (last.height - height).abs() < 0.1 {
                last.text += if space { " " } else { "" };
                last.text += text;
                last.width = at.x + width - last.x;
                return;
            } else if !back && space && near {
                last.text.push(' ');
            } else if !back && space {
                let x = last.right();
                self.items.push(Item {
                    text: " ".into(),
                    x,
                    y: at.y,
                    width: gap,
                    height: 0.0,
                    ends_line: false,
                });
            }
        }
        self.items.push(Item {
            text: text.into(),
            x: at.x,
            y: at.y,
            width,
            height,
            ends_line: false,
        });
    }
}

impl<'a> Device<'a> for Pen {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let text = match glyph.as_unicode() {
                Some(BfString::Char(letter)) => letter.to_string(),
                Some(BfString::String(text)) => text,
                None => continue,
            };
            let advance = match &**glyph {
                Glyph::Outline(glyph) => glyph.advance_width(),
                Glyph::Type3(glyph) => glyph.advance_width(),
            };
            let place = props.transform * glyph.transform();
            let at = place * Point::ZERO;
            let along = place * Point::new(advance.unwrap_or_default().into(), 0.0) - at;
            let height = (place * Point::new(0.0, 1000.0) - at).hypot();
            self.put(&typed(&text), at, along, height);
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// Letters drawn as one shape, such as the "fi" of a book face, and fixed-width spaces, as the letters a person types.
fn typed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\u{a0}'
            | '\u{b5}'
            | '\u{2000}'..='\u{200a}'
            | '\u{202f}'
            | '\u{2126}'
            | '\u{fb00}'..='\u{fb06}'
            | '\u{fb20}'..='\u{fdfb}'
            | '\u{fe70}'..='\u{fefc}'
            | '\u{ff61}'..='\u{ff9f}' => out.extend(letter.nfkc()),
            _ => out.push(letter),
        }
    }
    out
}

/// A PDF draws every line from left to right, Hebrew and Arabic too, letter by letter. This turns those back.
fn in_reading_order(drawn: String) -> String {
    let from_right = |one: &char| matches!(bidi_class(*one), BidiClass::R | BidiClass::AL);
    let letters: Vec<_> = drawn.chars().collect();
    let count = letters.iter().filter(|one| from_right(one)).count();
    if count == 0 {
        return drawn;
    }
    // It begins at the right when a letter from there stands at that end, and it has more than a few: "Name: יעל" begins at
    // the left.
    let last = letters
        .iter()
        .rfind(|one| from_right(one) || bidi_class(**one) == BidiClass::L);
    let few = count * 10 < letters.len() * 3 && letters.len() > 4;
    let begins = if last.is_some_and(from_right) && !few {
        Level::rtl()
    } else {
        Level::ltr()
    };
    let info = BidiInfo::new(&drawn, Some(begins));
    let Some(line) = info.paragraphs.first() else {
        return drawn;
    };
    let levels = info.reordered_levels_per_char(line, 0..drawn.len());
    // What opens a bracket from the right is drawn as one that closes.
    let written = |at: usize| {
        if levels[at].is_rtl() {
            mirrored(letters[at])
        } else {
            letters[at]
        }
    };
    BidiInfo::reorder_visual(&levels).into_iter().map(written).collect()
}

fn mirrored(one: char) -> char {
    match one {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        _ => one,
    }
}
