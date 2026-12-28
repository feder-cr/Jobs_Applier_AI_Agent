//! The faces of the four templates, and a text as their letters. They have no kerning and no joined letters, because
//! programs that read resumes take a wide kern for a space and a joined letter for a strange one.

use harfrust::{Buffer, ClusterLevel, Font as Shaping, ShapeOptions, ShaperFont, shape};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::fmt::Write;
use std::ops::Range;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face {
    Serif,
    SerifItalic,
    SerifBold,
    Sans,
    SansBold,
    Narrow,
    NarrowBold,
    Grid,
    GridBold,
}

pub struct Font {
    file: FontRef<'static>,
    shaping: Shaping,
    /// The same file, as the PDF takes it in.
    pub embedded: krilla::text::Font,
    pub units: f32,
    /// From the top of a line to its letters' foot, for letters one point high.
    pub ascent: f32,
}

macro_rules! fonts {
    ($($file:literal),*) => { [$(font(include_bytes!(concat!("../fonts/", $file, ".ttf")))),*] };
}

/// In the order of the faces.
static FONTS: LazyLock<[Font; 9]> = LazyLock::new(|| {
    fonts![
        "serif-400",
        "serif-400-italic",
        "serif-600",
        "sans-400",
        "sans-600",
        "narrow-400",
        "narrow-700",
        "grid-400",
        "grid-600"
    ]
});

fn font(data: &'static [u8]) -> Font {
    const OURS: &str = "the fonts are ours and whole";
    let file = FontRef::new(data).expect(OURS);
    let metrics = file.metrics(Size::unscaled(), LocationRef::default());
    let units = f32::from(metrics.units_per_em);
    Font {
        shaping: Shaping::new(data, 0).expect(OURS),
        embedded: krilla::text::Font::new(data.into(), 0).expect(OURS),
        units,
        ascent: metrics.ascent / units,
        file,
    }
}

/// One letter as drawn, in units of its font.
#[derive(Debug, Clone)]
pub struct Glyph {
    pub id: u32,
    pub advance: f32,
    pub shift: (f32, f32),
    /// The bytes of the text it stands for.
    pub letters: Range<usize>,
}

impl Face {
    pub fn font(self) -> &'static Font {
        &FONTS[self as usize]
    }
}

impl Font {
    pub fn has(&self, letter: char) -> bool {
        self.file.charmap().map(letter).is_some()
    }

    pub fn shape(&self, text: &str) -> Vec<Glyph> {
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        // Each accent stands for itself: a program that reads the file would find its letter once more with it.
        buffer.set_cluster_level(ClusterLevel::MonotoneCharacters);
        shape(&ShaperFont::new(&self.shaping), &mut buffer, ShapeOptions::default())
            .expect("a fresh buffer that knows its direction can be shaped");
        let drawn = buffer.glyph_infos().iter().zip(buffer.glyph_positions());
        let mut glyphs: Vec<Glyph> = drawn
            .map(|(info, at)| Glyph {
                id: info.glyph_id,
                advance: at.x_advance as f32,
                shift: (at.x_offset as f32, at.y_offset as f32),
                letters: info.cluster as usize..text.len(),
            })
            .collect();
        let mut end = text.len();
        for at in (0..glyphs.len()).rev() {
            let start = glyphs[at].letters.start;
            let last = text[start..end].char_indices().next_back().map_or(0, |(last, _)| last);
            // Of a letter drawn in pieces, each has one of its accents, and the first has the rest.
            let in_pieces = at > 0 && glyphs[at - 1].letters.start == start;
            let own = if in_pieces { start + last } else { start };
            glyphs[at].letters = own..end;
            if own > start || !in_pieces {
                end = own;
            }
        }
        glyphs
    }

    /// A letter's shape as the data of an SVG path, in units of the font.
    pub fn outline(&self, glyph: u32) -> String {
        let mut path = SvgPath::default();
        if let Some(outline) = self.file.outline_glyphs().get(GlyphId::new(glyph)) {
            let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
            outline.draw(settings, &mut path).expect("the fonts are ours and whole");
        }
        path.0
    }
}

#[derive(Default)]
struct SvgPath(String);

impl SvgPath {
    fn push(&mut self, command: char, points: &[f32]) {
        self.0.push(command);
        for (at, point) in points.iter().enumerate() {
            // A minus parts two numbers as well as a space does.
            let space = if at > 0 && *point >= 0.0 { " " } else { "" };
            write!(self.0, "{space}{point}").expect("a String takes any text");
        }
    }
}

impl OutlinePen for SvgPath {
    fn move_to(&mut self, x: f32, y: f32) {
        self.push('M', &[x, y]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push('L', &[x, y]);
    }

    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.push('Q', &[a, b, x, y]);
    }

    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.push('C', &[a, b, c, d, x, y]);
    }

    fn close(&mut self) {
        self.0.push('Z');
    }
}
