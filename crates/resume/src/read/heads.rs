//! What a job is, where and since when, from the lines around its dates. Every resume puts title, company and place in an
//! order of its own there, but keeps to it for all its jobs. So each order is tried on every job, and the one counts that
//! says most of this job and of the others.

use super::basics::is_title;
use super::dates::{Dates, dates, from_then_on, in_one_year, since};
use super::places::{is_only_place, is_town};
use super::said::{Said, Text, as_company, as_title, is_about_the_work, is_aside, is_company, is_role};
use super::unmarked;
use std::ops::Range;

/// In which lines the title and the company stand, seen from the dates.
#[derive(Debug, Clone, Copy)]
enum Order {
    BesideAndBelow,
    AboveAndBeside,
    BothAbove,
    Above,
    BothBelow,
    Below,
    Around,
    Beside,
}

const ORDERS: [Order; 8] = {
    use Order::*;
    [
        BesideAndBelow,
        AboveAndBeside,
        BothAbove,
        Above,
        BothBelow,
        Below,
        Around,
        Beside,
    ]
};

/// What the lines around the dates say when they are read in one order.
#[derive(Debug, Default)]
struct Reading {
    said: Said,
    lines: Range<usize>,
    /// The company stands over the title, and maybe over more titles after it.
    is_company_over: bool,
}

/// The dates of a job, and the texts around them that can say what it is.
struct Spot<'a> {
    at: usize,
    dates: Dates<'a>,
    beside: Option<Text>,
    /// When something stands on both sides of the dates, what stands behind them.
    behind: Option<Text>,
    place: Option<&'a str>,
    /// All that stands beside the dates can be a town: "2019 – 2022 · Hamburg".
    is_town_beside: bool,
    /// The nearest first, with their lines.
    above: Vec<(usize, Text)>,
    below: Vec<(usize, Text)>,
}

impl<'a> Spot<'a> {
    fn new(lines: &[&'a str], dated: &[Option<Dates<'a>>], at: usize) -> Option<Self> {
        let dates = dated[at].clone()?;
        let near = |numbers: &mut dyn Iterator<Item = usize>| {
            let others = numbers.take_while(|at| dated[*at].is_none() && unmarked(lines[*at]).is_none());
            let others = others.filter(|at| !is_aside(lines[*at]));
            let texts = others.map(|at| (at, Text::new(lines[at])));
            let goes_on = |line: &str| line.starts_with(char::is_lowercase);
            texts
                .take(2)
                .take_while(|(at, text)| !goes_on(lines[*at]) && text.can_head())
                .collect()
        };
        let (mut texts, mut place) = (Vec::new(), None);
        for text in [dates.before, dates.after] {
            if is_only_place(text) {
                place = Some(text);
            } else if !text.is_empty() && !is_aside(text) {
                texts.push(Text::new(text));
            }
        }
        let is_town_beside =
            dates.before.is_empty() && is_town(dates.after) && !is_company(dates.after) && !is_role(dates.after);
        let mut texts = texts.into_iter();
        Some(Self {
            at,
            is_town_beside,
            beside: texts.next(),
            behind: texts.next(),
            place,
            above: near(&mut (0..at).rev()),
            below: near(&mut (at + 1..lines.len())),
            dates,
        })
    }

    /// In each order, with the title before the company and then behind it. Of two that say the same, the first counts.
    fn readings(&self) -> Vec<Option<Reading>> {
        let ways = ORDERS.iter().flat_map(|order| [(*order, false), (*order, true)]);
        ways.map(|(order, is_company_first)| self.read(order, is_company_first))
            .collect()
    }

    fn read(&self, order: Order, is_company_first: bool) -> Option<Reading> {
        let above = |by: usize| self.above.get(by - 1);
        let below = |by: usize| self.below.get(by - 1);
        let two = |first: &Text, second: &Text| match is_company_first {
            true => Said::by_two(second, first),
            false => Said::by_two(first, second),
        };
        let is_alone = self.beside.is_none() || self.is_town_beside;
        let (mut said, from, to) = match order {
            Order::Beside => {
                let beside = self.beside.as_ref()?;
                let said = match &self.behind {
                    Some(behind) => two(beside, behind).or_else(|| Said::by_one(beside, is_company_first)),
                    None => Said::by_one(beside, is_company_first),
                };
                (said?, self.at, self.at)
            }
            Order::BesideAndBelow => (two(self.beside.as_ref()?, &below(1)?.1)?, self.at, below(1)?.0),
            Order::AboveAndBeside => (two(&above(1)?.1, self.beside.as_ref()?)?, above(1)?.0, self.at),
            _ if !is_alone => return None,
            Order::BothAbove => (two(&above(2)?.1, &above(1)?.1)?, above(2)?.0, self.at),
            Order::BothBelow => (two(&below(1)?.1, &below(2)?.1)?, self.at, below(2)?.0),
            Order::Around => (two(&above(1)?.1, &below(1)?.1)?, above(1)?.0, below(1)?.0),
            Order::Above => (Said::by_one(&above(1)?.1, is_company_first)?, above(1)?.0, self.at),
            Order::Below => (Said::by_one(&below(1)?.1, is_company_first)?, self.at, below(1)?.0),
        };
        let is_beside_read = matches!(order, Order::Beside | Order::BesideAndBelow | Order::AboveAndBeside);
        if self.is_town_beside && !is_beside_read {
            said.place.get_or_insert_with(|| self.dates.after.to_owned());
            // More likely than a town it is the company.
            said.worth -= 1;
        }
        Some(Reading {
            said,
            lines: from..to + 1,
            is_company_over: is_company_first && matches!(order, Order::AboveAndBeside | Order::BothAbove),
        })
    }
}

/// The dates of each line that has a job's, and not those in a sentence about the work.
fn dated<'a>(lines: &[&'a str]) -> Vec<Option<Dates<'a>>> {
    let is_small = |text: &str| text.starts_with(char::is_lowercase) && !is_role(text);
    let is_prose = |text: &str| !text.contains(" | ") && is_about_the_work(text) || is_small(text);
    // A line that begins with dates is no sentence, whatever comes behind them.
    let has_a_job = |found: &Dates| {
        !(is_prose(found.before) || is_small(found.after) || !found.before.is_empty() && is_prose(found.after))
    };
    let is_company_line = |text: &str| as_company(text, false).is_some() && !is_title(text);
    // A start with no word for "since" is one before a title, and else only where a title and a company stand around it.
    let is_a_start = |found: &Dates, at: usize| {
        let is_under_its_title = || {
            let title = lines[..at].last().filter(|above| unmarked(above).is_none());
            found.after.is_empty()
                && is_company_line(found.before)
                && title.is_some_and(|title| as_title(title) == Some(3))
        };
        let is_over_its_company = || lines.get(at + 1).is_some_and(|next| is_company_line(next));
        let is_before_a_title = found.before.is_empty() && is_role(found.after);
        found.alone() || is_before_a_title || is_under_its_title() || is_role(found.before) && is_over_its_company()
    };
    let of_line = |(at, line): (usize, &&'a str)| {
        let mark = unmarked(line);
        let line = mark.unwrap_or(line);
        let goes_on =
            || from_then_on(line).filter(|found| found.alone() || is_role(found.before) || is_role(found.after));
        // In a list these are the dates of a prize or a course.
        let less_sure = || {
            let started = since(line).filter(|found| is_a_start(found, at));
            started.or_else(|| in_one_year(line).filter(|found| is_role(found.before)))
        };
        let found = dates(line).or_else(goes_on);
        found.or_else(|| mark.is_none().then(less_sure)?).filter(has_a_job)
    };
    lines.iter().enumerate().map(of_line).collect()
}

/// The head of a job, and the lines that it is in.
#[derive(Debug, Clone)]
pub(super) struct Head {
    pub title: String,
    pub company: String,
    pub place: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub lines: Range<usize>,
}

impl Head {
    /// "Acme 2018 – Present" over "Manager 2021 – Present" and "Clerk 2018 – 2021" has the time of all the jobs there.
    fn is_over(&self, spot: &Spot, from: usize) -> bool {
        let has_no_title = self.title.is_empty() || self.company.is_empty() && !is_role(&self.title);
        let is_in_its_time = self.start <= spot.dates.start && (self.end.is_none() || self.end >= spot.dates.start);
        has_no_title && is_in_its_time && self.lines.end == from
    }
}

/// What counts of each job: the order that says most of it and of all jobs, which counts twice, because the lines of one job
/// can also be read together with those of the next.
fn best_readings(spots: &[Spot]) -> Vec<Reading> {
    let readings: Vec<_> = spots.iter().map(Spot::readings).collect();
    // An order that also finds the companies is the more likely one.
    let worth = |Reading { said, .. }: &Reading| said.worth.max(0) + i32::from(!said.company.is_empty());
    let of_all = |way: usize| -> i32 { readings.iter().filter_map(|ways| ways[way].as_ref()).map(worth).sum() };
    let of_all: Vec<_> = (0..ORDERS.len() * 2).map(of_all).collect();
    let jobs = spots.len() as i32;
    let mut best: Vec<Reading> = Vec::new();
    for (spot, ways) in spots.iter().zip(readings) {
        let taken = best.last().map_or(0, |last| last.lines.end);
        let ways = ways.into_iter().zip(&of_all);
        let free = ways.filter_map(|(reading, of_all)| Some((reading?, of_all)));
        let free = free.filter(|(reading, _)| reading.lines.start >= taken);
        let most = free
            .rev()
            .max_by_key(|(reading, of_all)| reading.said.worth * jobs + 2 * **of_all);
        best.push(most.map(|(reading, _)| reading).unwrap_or_else(|| Reading {
            lines: spot.at..spot.at + 1,
            ..Reading::default()
        }));
    }
    best
}

pub(super) fn heads_of(lines: &[&str]) -> Vec<Head> {
    let dated = dated(lines);
    let spots: Vec<Spot> = (0..lines.len()).filter_map(|at| Spot::new(lines, &dated, at)).collect();
    let mut heads: Vec<Head> = Vec::new();
    // A company that stands over a title heads the titles after it that have none.
    let mut over: Option<(String, Option<String>)> = None;
    for (spot, reading) in spots.iter().zip(best_readings(&spots)) {
        let Said {
            title,
            mut company,
            mut place,
            ..
        } = reading.said;
        let mut own = reading.lines;
        let has_only_a_title = company.is_empty() && is_role(&title);
        if has_only_a_title && let Some(group) = heads.pop_if(|last| last.is_over(spot, own.start)) {
            own.start = group.lines.start;
            let name = Some(group.company).filter(|name| !name.is_empty());
            over = Some((name.unwrap_or(group.title), group.place));
        }
        if lines.get(own.end).is_some_and(|next| is_aside(next)) {
            own.end += 1;
        }
        let aside = || lines[own.clone()].iter().find(|line| is_only_place(line)).copied();
        place = place.or_else(|| spot.place.or_else(aside).map(str::to_owned));
        if !company.is_empty() {
            over = reading.is_company_over.then(|| (company.clone(), place.clone()));
        } else if has_only_a_title && let Some((name, there)) = over.clone() {
            company = name;
            place = place.or(there);
        }
        heads.push(Head {
            title,
            company,
            place,
            start: spot.dates.start.clone(),
            end: spot.dates.end.clone(),
            lines: own,
        });
    }
    heads
}
