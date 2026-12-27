//! What is different between two resumes, for a person to read: which line became which, and which words.

use crate::document::{clean_document, json, texts};
use crate::words::{comes_from, stems_of};
use contract::{ResumeChange, ResumeDocument};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;

/// Which old entry each new one comes from, if any: the one it shares the most words with, and at least half of its own.
/// No old entry is given twice.
pub(crate) fn origins(before: &[impl Serialize], after: &[impl Serialize]) -> Vec<Option<usize>> {
    let (old, now) = (stems(before), stems(after));
    let wanted: Vec<_> = now
        .iter()
        .enumerate()
        .map(|(at, words)| likely_sources(at, words, &old))
        .collect();
    let mut taken_by = vec![None; old.len()];
    // Those surest of where they come from choose first.
    let mut order: Vec<_> = (0..now.len()).collect();
    order.sort_by(|a, b| {
        let best = |at: usize| wanted[at].first().map_or(0, |source| shared(&now[at], &old[*source]));
        // Two shares of different lengths, compared without dividing.
        (best(*b) * size(&now[*a])).cmp(&(best(*a) * size(&now[*b])))
    });
    for at in order {
        settle(at, &wanted, &mut taken_by, &mut HashSet::new());
    }
    (0..now.len())
        .map(|at| taken_by.iter().position(|holder| *holder == Some(at)))
        .collect()
}

fn stems(entries: &[impl Serialize]) -> Vec<HashSet<String>> {
    let text = |entry| {
        texts(entry)
            .into_iter()
            .map(|(_, text)| text)
            .collect::<Vec<_>>()
            .join(" ")
    };
    entries.iter().map(|entry| stems_of(&text(entry))).collect()
}

/// An entry without words takes part in no comparison, and 1 keeps it out of the products.
fn size(words: &HashSet<String>) -> u64 {
    words.len().max(1) as u64
}

fn shared(one: &HashSet<String>, other: &HashSet<String>) -> u64 {
    one.intersection(other).count() as u64
}

/// The old entries that hold at least half of these words, best first, and between equals the one in the same place.
fn likely_sources(at: usize, words: &HashSet<String>, old: &[HashSet<String>]) -> Vec<usize> {
    let mut sources: Vec<_> = (0..old.len()).filter(|from| comes_from(words, &old[*from])).collect();
    // The share of the new words found in the old ones, and of the old in the new, added up. As whole numbers, because
    // fractions would make a difference between two that are alike.
    let likeness =
        |from: usize, other: usize| shared(words, &old[from]) * (size(words) + size(&old[from])) * size(&old[other]);
    sources.sort_by(|a, b| {
        likeness(*b, *a)
            .cmp(&likeness(*a, *b))
            .then(a.abs_diff(at).cmp(&b.abs_diff(at)))
    });
    sources
}

/// An entry may take another's source when that other one has a second choice, so that none goes without needlessly.
fn settle(at: usize, wanted: &[Vec<usize>], taken_by: &mut [Option<usize>], seen: &mut HashSet<usize>) -> bool {
    wanted[at].iter().any(|&from| {
        let free = seen.insert(from) && taken_by[from].is_none_or(|holder| settle(holder, wanted, taken_by, seen));
        if free {
            taken_by[from] = Some(at);
        }
        free
    })
}

fn in_words(value: &Value) -> Option<String> {
    let words = texts(value)
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join(", ");
    (!words.is_empty()).then_some(words)
}

fn under(path: &str, key: impl std::fmt::Display) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

/// The words of one skill are too few to tell where it comes from: the row is compared as one line.
fn is_one_line(path: &str) -> bool {
    path.ends_with(".keywords")
}

fn compare(before: &Value, after: &Value, path: &str) -> Vec<ResumeChange> {
    match (before, after) {
        _ if before == after => Vec::new(),
        (Value::Array(before), Value::Array(after)) if !is_one_line(path) => compare_lists(before, after, path),
        (Value::Object(before), Value::Object(after)) => after
            .iter()
            .flat_map(|(key, value)| compare(&before[key], value, &under(path, key)))
            .collect(),
        _ => {
            let change = ResumeChange {
                path: path.into(),
                before: in_words(before),
                after: in_words(after),
            };
            if change.before == change.after {
                Vec::new()
            } else {
                vec![change]
            }
        }
    }
}

fn compare_lists(before: &[Value], after: &[Value], path: &str) -> Vec<ResumeChange> {
    let from = origins(before, after);
    let kept: Vec<usize> = from.iter().copied().flatten().collect();
    let mut changes = Vec::new();
    if !kept.is_sorted() {
        let lines = |sources: &[usize]| {
            let lines: Vec<_> = sources
                .iter()
                .map(|&source| in_words(&before[source]).unwrap_or_default())
                .collect();
            Some(lines.join("\n"))
        };
        let mut in_order = kept.clone();
        in_order.sort_unstable();
        changes.push(ResumeChange {
            path: path.into(),
            before: lines(&in_order),
            after: lines(&kept),
        });
    }
    for (at, entry) in after.iter().enumerate() {
        match from[at] {
            Some(source) => changes.extend(compare(&before[source], entry, &under(path, at))),
            None => changes.push(ResumeChange {
                path: under(path, at),
                before: None,
                after: in_words(entry),
            }),
        }
    }
    let gone = before.iter().enumerate().filter(|(at, _)| !kept.contains(at));
    changes.extend(gone.map(|(at, entry)| ResumeChange {
        path: under(path, at),
        before: in_words(entry),
        after: None,
    }));
    changes
}

/// Every change from one resume to another. `path` is the place in the new resume, or in the old one for what was left
/// out (`after` is None). A path that names a whole list ("work.0.highlights") says that its lines were put in another
/// order: one line of text for each.
pub fn changes_between(before: &ResumeDocument, after: &ResumeDocument) -> Vec<ResumeChange> {
    let mut changes = compare(&json(&clean_document(before)), &json(&clean_document(after)), "");
    changes.retain(|change| change.before != change.after);
    changes
}

/// The name of a change. A line that was left out and one that was changed may have the same path.
pub fn change_key(change: &ResumeChange) -> String {
    key(&change.path, change.after.is_some())
}

fn key(path: &str, stays: bool) -> String {
    format!("{}{path}", if stays { '+' } else { '-' })
}

/// The new resume without the changes whose keys are given: in those places it says what the old one did.
pub fn without_changes(before: &ResumeDocument, after: &ResumeDocument, dropped: &HashSet<String>) -> ResumeDocument {
    // As it is, also with a space at the end: someone may be typing in it.
    if dropped.is_empty() {
        return after.clone();
    }
    let restored = restore(
        &json(&clean_document(before)),
        &json(&clean_document(after)),
        "",
        dropped,
    );
    serde_json::from_value(restored).expect("each part is one of either resume")
}

fn restore(old: &Value, now: &Value, path: &str, dropped: &HashSet<String>) -> Value {
    match (old, now) {
        _ if old == now => now.clone(),
        (Value::Array(old), Value::Array(now)) if !is_one_line(path) => restore_list(old, now, path, dropped).into(),
        (Value::Object(old), Value::Object(now)) => {
            let fields = now.iter();
            fields
                .map(|(key, now)| (key.clone(), restore(&old[key], now, &under(path, key), dropped)))
                .collect()
        }
        _ if dropped.contains(&key(path, in_words(now).is_some())) => old.clone(),
        _ => now.clone(),
    }
}

fn restore_list(old: &[Value], now: &[Value], path: &str, dropped: &HashSet<String>) -> Vec<Value> {
    let from = origins(old, now);
    let mut entries: Vec<(Option<usize>, Value)> = Vec::new();
    for (at, entry) in now.iter().enumerate() {
        let path = under(path, at);
        match from[at] {
            Some(source) => entries.push((Some(source), restore(&old[source], entry, &path, dropped))),
            None if dropped.contains(&key(&path, in_words(entry).is_some())) => {}
            None => entries.push((None, entry.clone())),
        }
    }
    if dropped.contains(&key(path, true)) {
        // Those that come from an old entry change places among themselves, and the new ones stay where they are.
        let (places, mut known): (Vec<_>, Vec<_>) = entries
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, (source, _))| source.is_some())
            .unzip();
        known.sort_by_key(|(source, _)| *source);
        for (place, entry) in places.into_iter().zip(known) {
            entries[place] = entry;
        }
    }
    for (source, entry) in old.iter().enumerate() {
        if from.contains(&Some(source)) || !dropped.contains(&key(&under(path, source), false)) {
            continue;
        }
        // Back to where it stood: after the last of those that came before it.
        let last = entries
            .iter()
            .enumerate()
            .filter(|(_, (other, _))| other.is_some_and(|other| other < source));
        let at = last.max_by_key(|(_, (other, _))| *other).map_or(0, |(at, _)| at + 1);
        entries.insert(at, (Some(source), entry.clone()));
    }
    entries.into_iter().map(|(_, entry)| entry).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Same,
    Removed,
    Added,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub kind: Kind,
    pub text: String,
}

const MOST_COMPARED: usize = 1_000_000;

/// One change word by word, to show what is new inside a line. The pieces hold the spaces between them.
pub fn word_changes(before: Option<&str>, after: Option<&str>) -> Vec<Piece> {
    let (before, after) = (before.unwrap_or_default(), after.unwrap_or_default());
    let (old, now) = (spaced_words(before), spaced_words(after));
    let mut pieces: Vec<Piece> = Vec::new();
    let mut add = |kind, text: &str| match pieces.last_mut() {
        Some(last) if last.kind == kind => last.text.push_str(text),
        _ => pieces.push(Piece {
            kind,
            text: text.into(),
        }),
    };
    if old.len() * now.len() > MOST_COMPARED {
        add(Kind::Removed, before);
        add(Kind::Added, after);
        return pieces;
    }
    let same = |i: usize, j: usize| old[i].trim_end() == now[j].trim_end();
    // longest[i][j]: how many words old[i..] and now[j..] have in common, in order.
    let mut longest = vec![vec![0_u32; now.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..now.len()).rev() {
            longest[i][j] = if same(i, j) {
                longest[i + 1][j + 1] + 1
            } else {
                longest[i + 1][j].max(longest[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < now.len() {
        if i < old.len() && j < now.len() && same(i, j) {
            add(Kind::Same, now[j]);
            (i, j) = (i + 1, j + 1);
        } else if j == now.len() || (i < old.len() && longest[i + 1][j] >= longest[i][j + 1]) {
            add(Kind::Removed, old[i]);
            i += 1;
        } else {
            add(Kind::Added, now[j]);
            j += 1;
        }
    }
    pieces
}

/// Each word with the spaces after it.
fn spaced_words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let (word, next) = rest.split_at(rest.len() - rest[end..].trim_start().len());
        words.push(word);
        rest = next;
    }
    words
}
