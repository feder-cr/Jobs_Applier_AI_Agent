//! A PDF's pieces of text as lines, in the order the PDF drew them. The layout decides which pieces go together.

use super::pdf::Item;
use super::sections::heading_of;
use crate::pattern::patterns;
use std::ops::Deref;

/// A piece where the PDF drew it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Placed<'a> {
    item: &'a Item,
    /// Its place among all that the PDF drew.
    pub order: usize,
    /// Whether a space was drawn just before it, as a piece of its own.
    pub space: bool,
}

impl<'a> Placed<'a> {
    pub fn new(item: &'a Item, order: usize, space: bool) -> Self {
        Self { item, order, space }
    }
}

impl Deref for Placed<'_> {
    type Target = Item;

    fn deref(&self) -> &Item {
        self.item
    }
}

/// A list's marker, which browsers draw after its item's text.
pub(super) fn is_marker(item: &Item) -> bool {
    let mut letters = item.text.trim().chars();
    letters.next().is_some_and(|one| "•▪◦·*-–■□●○◆◇►▸▶➢➤✓✔❖✦".contains(one)) && letters.next().is_none()
}

/// What stands on one baseline.
struct Line<'a> {
    pieces: Vec<Placed<'a>>,
    left: f64,
    top: f64,
    height: f64,
}

impl<'a> Line<'a> {
    fn new(first: Placed<'a>) -> Self {
        Self {
            left: first.x,
            top: first.y,
            height: first.height.max(1.0),
            pieces: vec![first],
        }
    }

    fn push(&mut self, piece: Placed<'a>) {
        self.left = self.left.min(piece.x);
        self.top = self.top.max(piece.y);
        self.height = self.height.max(piece.height);
        self.pieces.push(piece);
    }

    /// Its pieces as drawn, with spaces where there are gaps.
    fn text(&self) -> String {
        let (lead, rest): (Vec<&Placed>, Vec<&Placed>) = self
            .pieces
            .iter()
            .partition(|piece| is_marker(piece) && piece.x <= self.left);
        let mut text = String::new();
        let mut before: Option<&Placed> = None;
        for piece in lead.into_iter().chain(rest) {
            if let Some(before) = before {
                let gap = piece.x - before.right();
                // A gap, or a jump back left (dates drawn after their title).
                let apart = piece.space || gap > piece.height.max(1.0) * 0.15 || gap < -piece.height;
                if apart && !text.ends_with(char::is_whitespace) && !piece.text.starts_with(char::is_whitespace) {
                    // Far apart, they are two things: a company at the left, its place at the right.
                    let far = gap > piece.height * 3.0 && !is_marker(before) && !is_marker(piece);
                    text += if far { " | " } else { " " };
                }
            }
            text += &piece.text;
            before = Some(piece);
        }
        text.trim().to_owned()
    }
}

/// On one baseline, within half the smaller item (at least a point).
fn level(a: &Item, b: &Item) -> bool {
    (a.y - b.y).abs() <= (a.height.min(b.height) / 2.0).max(1.0)
}

/// A superscript: smaller, raised above the other's baseline, below its top (a subscript is not: small text just under a
/// line is often the next).
fn raised(a: &Item, b: &Item) -> bool {
    let (small, large) = if a.height < b.height { (a, b) } else { (b, a) };
    small.height <= large.height * 0.8 && small.y > large.y && small.y < large.y + large.height * 0.6
}

/// Pieces on one baseline are a line ("Senior Account Manager", then its dates in a margin); a new baseline is the next.
fn stream_lines<'a>(mut pieces: Vec<Placed<'a>>) -> Vec<Line<'a>> {
    pieces.sort_by_key(|piece| piece.order);
    let mut lines: Vec<Line> = Vec::new();
    for piece in pieces {
        let near = |line: &&mut Line| {
            line.pieces
                .last()
                .is_some_and(|last| level(last, &piece) || raised(last, &piece))
        };
        match lines.last_mut().filter(near) {
            Some(line) => line.push(piece),
            None => lines.push(Line::new(piece)),
        }
    }
    lines
}

/// A column's lines top to bottom, keeping the order the PDF drew them in where it already reads down: runs of lines that
/// go down the page (or barely up, as dates beside a two-line title do) are merged by height, so a list drawn after the
/// column moves up to where it sits.
fn downward(lines: Vec<Line>) -> Vec<Line> {
    let mut runs: Vec<Vec<Line>> = Vec::new();
    for line in lines {
        match runs
            .last_mut()
            .filter(|run| run.last().is_some_and(|last| line.top <= last.top + line.height * 2.0))
        {
            Some(run) => run.push(line),
            None => runs.push(vec![line]),
        }
    }
    let mut runs: Vec<_> = runs.into_iter().map(|run| run.into_iter().peekable()).collect();
    let mut merged = Vec::new();
    loop {
        let mut highest: Option<(usize, f64)> = None;
        for (at, run) in runs.iter_mut().enumerate() {
            if let Some(line) = run.peek().filter(|line| highest.is_none_or(|(_, top)| line.top > top)) {
                highest = Some((at, line.top));
            }
        }
        let Some(line) = highest.and_then(|(at, _)| runs[at].next()) else {
            return merged;
        };
        merged.push(line);
    }
}

/// A page's lines as drawn, but a section heading drawn after the text under it goes back above that text, in its own
/// column: some themes draw each section's heading after its section.
fn lifted(lines: Vec<Line>) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for line in lines {
        let reach = line.height * 2.0;
        // The lines just drawn under it: walking back from the last while they sit below it, past dates to its right,
        // not into a column to its left.
        let below = |other: &&Line| other.top < line.top && other.left >= line.left - reach;
        let from = out.len() - out.iter().rev().take_while(below).count();
        // It goes above the nearest that starts where it starts, right under it.
        let aligned = (from..out.len()).filter(|at| (out[*at].left - line.left).abs() <= reach);
        let nearest = aligned.reduce(|best, at| if out[at].top > out[best].top { at } else { best });
        match nearest.filter(|at| line.top - out[*at].top <= line.height * 4.0 && heading_of(&line.text()).is_some()) {
            Some(at) => out.insert(at, line),
            None => out.push(line),
        }
    }
    out
}

fn written(lines: Vec<Line>) -> impl Iterator<Item = String> {
    lines
        .into_iter()
        .map(|line| line.text())
        .filter(|line| !line.is_empty())
}

/// Lines as drawn, a page's late headings lifted.
pub(super) fn lines_of(pieces: Vec<Placed>) -> impl Iterator<Item = String> {
    written(lifted(stream_lines(pieces)))
}

/// A column's lines, top to bottom.
pub(super) fn column_lines(pieces: Vec<Placed>) -> impl Iterator<Item = String> {
    written(downward(stream_lines(pieces)))
}

patterns! {
    CUT_LINK = r"(?i)(?:https?://|(?:^|[^\w@.-])(?:[\w-]+\.)+[a-z]{2,}/)[^\s|,;]*-$";
    ADDRESS = r"^\S*(?:@|\.\w+/|://)";
}

/// A link that wrapped at one of its hyphens ("linkedin.com/in/jane-" / "example | Austin") in one piece again.
pub(super) fn whole_links(lines: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        // A heading, an address or another link after it starts something new.
        let goes_on = |line: &str| {
            line.starts_with(|one: char| one.is_ascii_lowercase() || one.is_ascii_digit())
                && heading_of(line).is_none()
                && !ADDRESS.is_match(line)
        };
        match out.last_mut().filter(|last| CUT_LINK.is_match(last) && goes_on(&line)) {
            Some(last) => *last += &line,
            None => out.push(line),
        }
    }
    out
}
