//! The text of a PDF with the place of every piece, as the layout rules need it, and the addresses behind the words.

use hayro_cmap::BfString;
use hayro_interpret::font::{Glyph, GlyphRun, PositionedGlyph};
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
    if !is_whole(&bytes) {
        return None;
    }
    Pdf::new(bytes).ok().filter(|pdf| !pdf.pages().is_empty())
}

/// The library also mends a file whose end never arrived. A company could not open it, so it is refused: the last thing
/// that a whole one says, after all it holds, is where its table is.
fn is_whole(bytes: &[u8]) -> bool {
    let last = |word: &[u8]| bytes.windows(word.len()).rposition(|part| part == word);
    last(b"startxref") > last(b"endobj")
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
        let draw = |mut pen: Pen| {
            let mut context = Context::new(Affine::IDENTITY, anywhere, &cache, pdf.xref(), settings.clone());
            interpret_page(page, &mut context, &mut pen);
            pen
        };
        let mut pen = draw(Pen::default());
        if pen.nameless.are_letters() {
            pen = draw(Pen {
                by_code: true,
                ..Pen::default()
            });
        }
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

/// The letters whose font does not say which they are.
#[derive(Default)]
struct Nameless {
    all: usize,
    /// Those with the code of a small letter.
    small: usize,
    /// Which small letters, a bit for each.
    which: u32,
}

impl Nameless {
    /// LaTeX draws some fonts as pictures named "a101", and 101 is the code of "e". Other programs number the letters
    /// as they come: a page of those has few codes that are small letters', and says nothing. The same few again and
    /// again are bullets.
    fn are_letters(&self) -> bool {
        self.small * 2 > self.all && self.which.count_ones() > 5
    }
}

/// Takes down what a page draws. When two runs are one piece, a word apart or on another line is decided as PDF.js does:
/// the rules of the layout were made on what it gives.
#[derive(Default)]
struct Pen {
    items: Vec<Item>,
    letters: usize,
    /// The file wrote a space since the last letter.
    spaced: bool,
    nameless: Nameless,
    /// Take a letter's code for the letter when its font does not name it.
    by_code: bool,
}

impl Pen {
    fn text_of(&mut self, glyph: &Glyph<'_>) -> Option<String> {
        if let Some(text) = glyph.as_unicode() {
            return Some(match text {
                BfString::Char(letter) => letter.into(),
                BfString::String(text) => text,
            });
        }
        let letter = char::from(u8::try_from(glyph.char_code()).ok()?);
        self.nameless.all += usize::from(!letter.is_whitespace());
        if letter.is_ascii_lowercase() {
            self.nameless.small += 1;
            self.nameless.which |= 1 << (u32::from(letter) - u32::from('a'));
        }
        self.by_code.then(|| letter.into())
    }

    fn put(&mut self, text: &str, at: Point, width: f64, height: f64) {
        self.letters += text.len();
        if self.letters > MOST_CHARACTERS || text.is_empty() {
            return;
        }
        // A space counts for the room it leaves: some files close it up again, and it stands in the middle of a word.
        if text.chars().all(char::is_whitespace) {
            self.spaced = true;
            return;
        }
        // An accent stands on the letter before it, whatever room its font gives it. One that has no name takes none.
        let is_accent = |one: char| one.general_category() == GeneralCategory::NonspacingMark;
        if let Some(last) = self.items.last_mut()
            && (text.chars().all(is_accent)
                || width == 0.0 && (last.x..last.right()).contains(&at.x) && (last.y - at.y).abs() < last.height)
        {
            last.text += text;
            return;
        }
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
        let place = |glyph: &PositionedGlyph<'_>| props.transform * glyph.transform();
        let wide = |glyph: &PositionedGlyph<'_>| length(place(glyph), Vec2::new(1000.0, 0.0));
        // In place of a font that is not in the file another is used, each of its letters stretched to the width of the
        // one it stands for. That is no part of how far the text moves on.
        let stretched = run
            .glyphs()
            .windows(2)
            .any(|pair| (wide(&pair[0]) - wide(&pair[1])).abs() > 0.001 * wide(&pair[0]));
        for glyph in run.glyphs() {
            let Some(text) = self.text_of(glyph) else { continue };
            let advance = match &**glyph {
                Glyph::Outline(glyph) => glyph.advance_width(),
                Glyph::Type3(glyph) => glyph.advance_width(),
            };
            let place = place(glyph);
            let at = place * Point::ZERO;
            let height = length(place, Vec2::new(0.0, 1000.0));
            let scale = if stretched { height } else { wide(glyph) };
            let width = f64::from(advance.unwrap_or_default()) / 1000.0 * scale;
            self.put(&typed(&text), at, width, height);
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// How long a stroke of the font is on the page.
fn length(place: Affine, stroke: Vec2) -> f64 {
    (place * stroke.to_point() - place * Point::ZERO).hypot()
}

fn from_right(one: char) -> bool {
    matches!(bidi_class(one), BidiClass::R | BidiClass::AL)
}

/// Letters drawn as one shape, such as the "fi" of a book face, and fixed-width spaces, as the letters a person types.
/// Those written from the right come out in the order they are drawn in, as the rest of their line does.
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
            | '\u{fe70}'..='\u{fefc}' => out.extend(letter.nfkc()),
            _ => out.push(letter),
        }
    }
    if out.starts_with(from_right) {
        out = out.chars().rev().collect();
    }
    out
}

/// A PDF draws every line from left to right, Hebrew and Arabic too, letter by letter. This turns those back.
fn in_reading_order(drawn: String) -> String {
    let letters: Vec<_> = drawn.chars().collect();
    let count = letters.iter().filter(|one| from_right(**one)).count();
    if count == 0 {
        return drawn;
    }
    // It begins at the right when a letter from there stands at that end, and it has more than a few: "Name: יעל" begins at
    // the left. So does a line with its full stop at the right.
    let last = letters
        .iter()
        .rfind(|one| from_right(**one) || bidi_class(**one) == BidiClass::L);
    let few = count * 10 < letters.len() * 3 && letters.len() > 4;
    let stops = drawn.trim_end().ends_with(['.', ',', '!', '?', ';', ':', '%']);
    let begins = if last.is_some_and(|one| from_right(*one)) && !few && !stops {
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
