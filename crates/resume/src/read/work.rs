//! Jobs from the lines under "Experience": what the lines around their dates say, and the points between them.

use super::forms::values_of;
use super::heads::{Head, heads_of};
use super::unmarked;
use crate::document::Work;
use crate::letters::is_small;

/// The points of a job. One goes on in the next line: in lower case, or without the mark that the job's points have.
fn points_of(lines: &[&str]) -> Vec<String> {
    let mut points: Vec<String> = Vec::new();
    let mut is_marked = false;
    for line in lines {
        let mark = unmarked(line);
        let text = mark.unwrap_or(line);
        match points
            .last_mut()
            .filter(|_| mark.is_none() && (is_marked || text.starts_with(is_small)))
        {
            Some(point) => *point = format!("{point} {text}"),
            None => points.push(text.to_owned()),
        }
        is_marked |= mark.is_some();
    }
    points
}

pub(super) fn work_of(lines: &[&str]) -> Vec<Work> {
    let lines = values_of(lines);
    let heads = heads_of(&lines);
    let ends = heads.iter().skip(1).map(|head| head.lines.start).chain([lines.len()]);
    let ends: Vec<usize> = ends.collect();
    let job = |(head, end): (Head, usize)| Work {
        name: head.company,
        position: head.title,
        location: head.place,
        start_date: head.start,
        end_date: head.end,
        highlights: points_of(&lines[head.lines.end..end]),
    };
    heads.into_iter().zip(ends).map(job).collect()
}
