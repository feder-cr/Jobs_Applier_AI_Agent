//! Words on lines. The lines of a paragraph are chosen together (Knuth and Plass), so that none is much emptier than
//! the others, and a line may press its spaces together for one word more.

use crate::font::{Face, Glyph};
use std::iter::once;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub face: Face,
    pub size: f32,
    /// The height of a line, in sizes.
    pub line: f32,
    pub color: [u8; 3],
}

impl Style {
    pub fn height(&self) -> f32 {
        self.size * self.line
    }

    pub fn ascent(&self) -> f32 {
        self.size * self.face.font().ascent
    }
}

/// Text of one style, and where it leads.
#[derive(Debug, Clone, Copy)]
pub struct Span<'a> {
    pub text: &'a str,
    pub style: Style,
    pub link: Option<&'a str>,
}

/// The part of a span that stands on one line.
#[derive(Debug, Clone)]
pub struct Run {
    pub text: String,
    pub style: Style,
    pub link: Option<String>,
    /// In points.
    pub glyphs: Vec<Glyph>,
}

impl Run {
    pub fn width(&self) -> f32 {
        self.glyphs.iter().map(|glyph| glyph.advance).sum()
    }
}

#[derive(Debug)]
pub struct Line {
    /// With the space it was broken at, so that a program finds one between two words.
    pub runs: Vec<Run>,
    /// Without that space.
    pub width: f32,
}

type Letter<'a> = (&'a Span<'a>, Glyph);

/// A paragraph as lines no wider than this.
pub fn lines(spans: &[Span], width: f32) -> Vec<Line> {
    let mut letters: Vec<Letter> = spans.iter().flat_map(letters_of).collect();
    let words = words(&letters, f64::from(width));
    let mut rest = letters.as_mut_slice();
    let mut first = 0;
    let mut lines = Vec::new();
    for end in breaks(&words, f64::from(width)) {
        let words = &words[first..end];
        let (letters, after) = rest.split_at_mut(words.iter().map(|word| word.letters).sum());
        lines.push(line(letters, words, width));
        (rest, first) = (after, end);
    }
    lines
}

/// On one line.
pub fn width_of(span: &Span) -> f32 {
    letters_of(span).map(|(_, glyph)| glyph.advance).sum()
}

fn letters_of<'a>(span: &'a Span<'a>) -> impl Iterator<Item = Letter<'a>> {
    let font = span.style.face.font();
    let points = span.style.size / font.units;
    font.shape(span.text).into_iter().map(move |mut glyph| {
        glyph.advance *= points;
        glyph.shift = (glyph.shift.0 * points, glyph.shift.1 * points);
        (span, glyph)
    })
}

fn is_space((span, glyph): &Letter) -> bool {
    &span.text[glyph.letters.clone()] == " "
}

/// What stays together, and the space after it.
#[derive(Clone, Copy, Default)]
struct Word {
    /// How many, with the space.
    letters: usize,
    width: f64,
    space: f64,
}

/// A hyphen in the file is one in what a program reads, so none is added, and only a word wider than its line is broken:
/// after a hyphen or a slash of its own, or else where the line is full.
fn words(letters: &[Letter], width: f64) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut word = Word::default();
    // As much of the word as ends in a hyphen or a slash.
    let mut before = Word::default();
    for letter in letters {
        let (span, glyph) = letter;
        let advance = f64::from(glyph.advance);
        if is_space(letter) {
            let (letters, space) = (word.letters + 1, advance);
            words.push(Word { letters, space, ..word });
            (word, before) = Default::default();
            continue;
        }
        if word.letters > 0 && word.width + advance > width {
            let part = if before.letters > 0 { before } else { word };
            (word.letters, word.width) = (word.letters - part.letters, word.width - part.width);
            words.push(part);
            before = Word::default();
        }
        word.letters += 1;
        word.width += advance;
        if span.text[glyph.letters.clone()].ends_with(['-', '/']) {
            before = word;
        }
    }
    if word.letters > 0 {
        words.push(word);
    }
    words
}

fn line(letters: &mut [Letter], words: &[Word], most: f32) -> Line {
    let mut width = 0.0;
    let mut spaces = 0;
    if let Some((last, others)) = words.split_last() {
        width = (last.width + others.iter().map(|word| word.width + word.space).sum::<f64>()) as f32;
        spaces = others.iter().filter(|word| word.space > 0.0).count();
    }
    if width > most && spaces > 0 {
        let pressed = (width - most) / spaces as f32;
        letters
            .iter_mut()
            .filter(|letter| is_space(letter))
            .take(spaces)
            .for_each(|(_, glyph)| glyph.advance -= pressed);
        width = most;
    }
    let runs = letters.chunk_by(|(one, _), (next, _)| std::ptr::eq(*one, *next));
    Line {
        runs: runs.map(run).collect(),
        width,
    }
}

fn run(letters: &[Letter]) -> Run {
    let (span, first) = &letters[0];
    let start = first.letters.start;
    let end = letters
        .iter()
        .map(|(_, glyph)| glyph.letters.end)
        .max()
        .unwrap_or(start);
    let glyphs = letters.iter().map(|(_, glyph)| Glyph {
        letters: glyph.letters.start - start..glyph.letters.end - start,
        ..*glyph
    });
    Run {
        text: span.text[start..end].to_owned(),
        style: span.style,
        link: span.link.map(str::to_owned),
        glyphs: glyphs.collect(),
    }
}

/// How loose a line of one word is, which has no space to widen.
const HOPELESS: f64 = 100.0;

/// After how many words each line ends.
fn breaks(words: &[Word], width: f64) -> Vec<usize> {
    // How many times its half a space may gain. More is allowed step by step where a paragraph cannot do without.
    let mut allowed = (4..=54).step_by(5).map(f64::from).chain(once(HOPELESS));
    let ends = allowed.find_map(|most| best_breaks(words, width, most));
    ends.expect("every line will do when even one word may stand alone")
}

/// The cheapest way to have a line end somewhere.
#[derive(Clone, Copy)]
struct Way {
    cost: f64,
    /// The word its last line begins with, and how loose the line before that is.
    from: (usize, usize),
}

fn best_breaks(words: &[Word], width: f64, most: f64) -> Option<Vec<usize>> {
    // How wide everything before each word is, and how much of that is space.
    let before: Vec<(f64, f64)> = once((0.0, 0.0))
        .chain(words.iter().scan((0.0, 0.0), |(all, spaces), word| {
            *all += word.width + word.space;
            *spaces += word.space;
            Some((*all, *spaces))
        }))
        .collect();
    // For each number of words, by how loose the last line is.
    let mut ways: Vec<[Option<Way>; 4]> = vec![[None; 4]; words.len() + 1];
    ways[0][0] = Some(Way {
        cost: 0.0,
        from: (0, 0),
    });
    for end in 1..=words.len() {
        for start in (0..end).rev() {
            let last = &words[end - 1];
            let spaces = before[end - 1].1 - before[start].1;
            let room = width - (before[end - 1].0 + last.width - before[start].0);
            // A space can lose a third of itself. The last line may end anywhere.
            let give = match room {
                ..0.0 => spaces / 3.0,
                _ if end == words.len() => spaces / 2.0 + 10_000.0,
                _ => spaces / 2.0,
            };
            let one_word = start + 1 == end;
            if room + give < 0.0 && !one_word {
                break;
            }
            let ratio = if give > 0.0 {
                (room / give).min(HOPELESS)
            } else {
                HOPELESS
            };
            if ratio > most {
                continue;
            }
            let loose = [-0.5, 0.5, 1.0].iter().filter(|step| ratio > **step).count();
            let cost = (10.0 + 100.0 * ratio.abs().powi(3)).powi(2);
            for (looseness, way) in ways[start].into_iter().enumerate() {
                let Some(way) = way else { continue };
                // A tight line beside a loose one is seen.
                let uneven = if looseness.abs_diff(loose) > 1 { 3000.0 } else { 0.0 };
                let cost = way.cost + cost + uneven;
                if ways[end][loose].is_none_or(|best| cost <= best.cost) {
                    let from = (start, looseness);
                    ways[end][loose] = Some(Way { cost, from });
                }
            }
        }
    }
    let mut ends = Vec::new();
    let mut at = words.len();
    let cheapest = |ways: &[Option<Way>; 4]| {
        let costs = ways
            .iter()
            .enumerate()
            .filter_map(|(loose, way)| Some((loose, (*way)?.cost)));
        costs
            .min_by(|one, other| one.1.total_cmp(&other.1))
            .map(|(loose, _)| loose)
    };
    let mut loose = cheapest(&ways[at])?;
    while at > 0 {
        ends.push(at);
        (at, loose) = ways[at][loose]?.from;
    }
    ends.reverse();
    Some(ends)
}
