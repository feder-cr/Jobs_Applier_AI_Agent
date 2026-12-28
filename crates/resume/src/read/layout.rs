//! A page's text in the order a person reads it. A PDF stores text as it was drawn, which can put a sidebar's list in the
//! middle of the work history. It is put back together by where it stands: lines by baseline, two columns one by one.

use super::basics::looks_like_name;
use super::lines::{Placed, column_lines, is_marker, lines_of};
use super::pdf::Item;
use crate::document::length;
use std::collections::{HashMap, HashSet};

type Pieces<'a> = Vec<Placed<'a>>;

fn top<'a>(pieces: impl IntoIterator<Item = &'a Placed<'a>>) -> f64 {
    pieces
        .into_iter()
        .map(|piece| piece.y + piece.height)
        .fold(f64::NEG_INFINITY, f64::max)
}

fn bottom<'a>(pieces: impl IntoIterator<Item = &'a Placed<'a>>) -> f64 {
    pieces.into_iter().map(|piece| piece.y).fold(f64::INFINITY, f64::min)
}

/// The whole point nearest to a place.
fn point(at: f64) -> i64 {
    (at + 0.5).floor() as i64
}

/// The pieces on the first one's baseline.
fn same_line<'a>(pieces: &[Placed<'a>], first: &Item) -> Pieces<'a> {
    pieces
        .iter()
        .filter(|piece| (piece.y - first.y).abs() <= first.height / 2.0)
        .copied()
        .collect()
}

/// The person's name and the headline under it, which go first wherever the PDF drew them: only when one line in the top
/// fifth of the page is plainly the largest, is one run of words, and reads as a name.
fn prominent<'a>(pieces: &[Placed<'a>]) -> Option<Pieces<'a>> {
    let mut heights: Vec<_> = pieces.iter().map(|piece| piece.height).collect();
    heights.sort_by(f64::total_cmp);
    let body = *heights.get(heights.len() / 2)?;
    let tallest = heights.last().copied()?;
    if body <= 0.0 || tallest < body * 1.4 {
        return None;
    }
    let big: Pieces = pieces
        .iter()
        .filter(|piece| piece.height >= tallest * 0.95)
        .copied()
        .collect();
    let first = big[0];
    if same_line(&big, &first).len() != big.len() {
        return None;
    }
    // Left to right, whatever order the PDF drew a split name in.
    let mut words = big.clone();
    words.sort_by(|a, b| a.x.total_cmp(&b.x));
    // One run of words: not "Rachel Thompson … Acme Corp" set alike.
    let apart = words
        .windows(2)
        .any(|pair| pair[1].x - pair[0].right() > pair[1].height);
    let name = words
        .iter()
        .map(|piece| piece.text.trim())
        .collect::<Vec<_>>()
        .join(" ");
    let high = pieces.iter().map(|piece| piece.y).fold(f64::NEG_INFINITY, f64::max);
    // The page's header: the top fifth (a big caption further down is not).
    let header = first.y >= high - (high - bottom(pieces)) * 0.2;
    if apart || !header || !looks_like_name(&name, false) {
        return None;
    }
    let last = big.iter().map(|piece| piece.order).max()?;
    let after: Pieces = pieces.iter().filter(|piece| piece.order > last).copied().collect();
    let large = |piece: &Placed| piece.height >= body * 1.2;
    if let Some(next) = after
        .first()
        .filter(|next| large(next) && next.height < tallest * 0.95 && next.y < first.y)
    {
        words.extend(same_line(&after, next).into_iter().filter(large));
    }
    Some(words)
}

fn letters(pieces: &[Placed]) -> usize {
    pieces.iter().map(|piece| piece.text.trim().chars().count()).sum()
}

fn baselines(pieces: &[Placed]) -> usize {
    pieces.iter().map(|piece| point(piece.y)).collect::<HashSet<_>>().len()
}

/// Two columns split at x, between a header's roof and a footer's floor.
struct Split {
    x: f64,
    roof: f64,
    floor: f64,
    band: f64,
}

/// The page split at x into two columns, or None when it isn't one: both sides need a fifth of the text and lines of
/// their own, and no text may cross x where the columns sit side by side (right-aligned dates beside full-width lines stay
/// one column). Text crossing x above or below the columns is a header or a footer.
fn split_at(pieces: &[Placed], x: f64) -> Option<Split> {
    let those = |side: &dyn Fn(&Placed) -> bool| pieces.iter().filter(|piece| side(piece)).copied().collect::<Pieces>();
    let left = those(&|piece| piece.right() <= x + 1.0);
    let rest = those(&|piece| piece.x >= x - 1.0);
    let across = those(&|piece| piece.right() > x + 1.0 && piece.x < x - 1.0);
    let all = letters(pieces);
    if [&left, &rest]
        .iter()
        .any(|side| letters(side) * 5 < all || baselines(side) < 4)
    {
        return None;
    }
    let high = top(&left).min(top(&rest));
    let low = bottom(&left).max(bottom(&rest));
    let inside = |piece: &&Placed| piece.y + piece.height > low && piece.y < high;
    if high <= low || across.iter().any(|piece| inside(&piece)) {
        return None;
    }
    // Dates or numbers in a margin sit on their entry's baseline: a margin, not a column (a sidebar's lines fall between
    // the main column's).
    let levels: HashSet<_> = rest.iter().filter(inside).map(|piece| point(piece.y)).collect();
    let beside: Vec<_> = left.iter().filter(inside).collect();
    let level = |piece: &&&Placed| (-2..=2).any(|off| levels.contains(&(point(piece.y) + off)));
    if beside.iter().filter(level).count() * 2 >= beside.len() {
        return None;
    }
    // The header ends at the lowest line that crosses x above the columns, the footer starts at the highest below them;
    // the rest is a column's.
    let roof = bottom(across.iter().filter(|piece| piece.y >= high));
    let floor = top(across.iter().filter(|piece| piece.y + piece.height <= low));
    Some(Split {
        x,
        roof,
        floor,
        band: high - low,
    })
}

/// Where a column could start: where three or more lines start (a PDF that draws each letter apart has thousands of
/// positions, but few).
fn starts(pieces: &[Placed]) -> Vec<f64> {
    let mut counts = HashMap::new();
    let mut found = Vec::new();
    for (at, piece) in pieces.iter().enumerate() {
        if at == 0 || (pieces[at - 1].y - piece.y).abs() > piece.height / 2.0 {
            let x = point(piece.x);
            let count = counts.entry(x).or_insert(0);
            *count += 1;
            if *count == 1 {
                found.push(x);
            }
        }
    }
    found.retain(|x| counts[x] >= 3);
    found.into_iter().take(100).map(|x| x as f64).collect()
}

/// The two columns that sit side by side the longest, if there are two.
fn columns(pieces: &[Placed]) -> Option<Split> {
    let splits = starts(pieces).into_iter().filter_map(|x| split_at(pieces, x));
    splits.reduce(|best, split| if split.band > best.band { split } else { best })
}

/// Lines in reading order: a header, the left column, the right, a footer.
fn ordered(pieces: Pieces) -> Vec<String> {
    let Some(Split { x, roof, floor, .. }) = columns(&pieces) else {
        return lines_of(pieces).collect();
    };
    let is_footer = |piece: &Placed| piece.y + piece.height <= floor;
    let header: Pieces = pieces.iter().filter(|piece| piece.y >= roof).copied().collect();
    let footer: Pieces = pieces.iter().filter(|piece| is_footer(piece)).copied().collect();
    let between: Pieces = pieces
        .into_iter()
        .filter(|piece| piece.y < roof && !is_footer(piece))
        .collect();
    // By where a piece starts. A list marker just left of x, alone on its baseline on the left, is the right column's,
    // drawn before its item (a dash ending a left line, "2019 –", stays left).
    let is_word = |piece: &&Placed| piece.x < x - 1.0 && !is_marker(piece);
    let words: HashSet<_> = between.iter().filter(is_word).map(|piece| point(piece.y)).collect();
    let alone = |piece: &Placed| (-1..=1).all(|off| !words.contains(&(point(piece.y) + off)));
    let marks_the_right =
        |piece: &Placed| is_marker(piece) && piece.x >= x - piece.height.max(1.0) * 2.0 && alone(piece);
    let (left, right): (Pieces, Pieces) = between
        .into_iter()
        .partition(|piece| piece.x < x - 1.0 && !marks_the_right(piece));
    lines_of(header)
        .chain(column_lines(left))
        .chain(column_lines(right))
        .chain(lines_of(footer))
        .collect()
}

/// The pieces that say something, but not the same text drawn again on top of itself, a shadow or a fake bold ("Rachel
/// Thompson" twice, 2 points apart).
fn placed(page: &[Item]) -> Pieces<'_> {
    let mut seen: HashMap<&str, Vec<&Item>> = HashMap::new();
    let mut pieces = Vec::new();
    for (order, item) in page.iter().enumerate() {
        let text = item.text.trim();
        if text.is_empty() {
            continue;
        }
        let twins = seen.entry(&item.text).or_default();
        let again = twins
            .iter()
            .any(|twin| (twin.x - item.x).abs() <= 2.0 && (twin.y - item.y).abs() <= 2.0);
        twins.push(item);
        // Not a letter or a marker: a PDF may draw "•" or "a" twice there.
        if !again || length(text) == 1 {
            let space = order > 0 && page[order - 1].text.ends_with(char::is_whitespace);
            pieces.push(Placed::new(item, order, space));
        }
    }
    pieces
}

/// A page's lines in reading order; on the first page, the name and the headline first.
pub(super) fn page_lines(page: &[Item], first: bool) -> Vec<String> {
    let mut pieces = placed(page);
    let mut lead = if first { prominent(&pieces) } else { None }.unwrap_or_default();
    pieces.retain(|piece| !lead.iter().any(|moved| moved.order == piece.order));
    for (order, piece) in lead.iter_mut().enumerate() {
        piece.order = order;
    }
    lines_of(lead).chain(ordered(pieces)).collect()
}
