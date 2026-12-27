//! A resume as pieces from top to bottom, each of which stays on one page.

use crate::lines::{Span, Style, width_of};
use crate::page::{Block, Column, Role};
use crate::templates::{ASIDE, Design, Head, MARGIN, Section};
use resume::{Labels, Language, ResumeDocument, link_to, month, period, place, short_url};
use std::iter::once;

/// A text and where it leads.
type Linked = (String, Option<String>);

/// One job, degree or project.
#[derive(Default)]
struct Entry<'a> {
    title: String,
    /// Who and where.
    by: String,
    dates: String,
    grade: String,
    /// What stands between that and the points.
    more: Vec<Linked>,
    points: &'a [String],
}

/// A group of skills, a certificate, or the languages.
#[derive(Default)]
struct Row {
    name: String,
    text: String,
    date: String,
}

pub struct Layout<'a> {
    pub resume: &'a ResumeDocument,
    pub design: &'static Design,
    pub language: Language,
    pub words: &'static Labels,
    /// Of the text on the page.
    pub width: f32,
}

fn joined<'a>(parts: impl IntoIterator<Item = &'a str>, between: &str) -> String {
    let filled: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    filled.join(between)
}

fn said(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or_default()
}

fn plain(text: &str, style: Style) -> Span<'_> {
    let link = None;
    Span { text, style, link }
}

fn address(url: &str) -> Linked {
    (short_url(url).into(), link_to(url).map(Into::into))
}

/// Texts below each other, those there are.
fn below(mut block: Block, texts: &[(&String, &Style)], column: Column) -> Block {
    for (text, style) in texts.iter().filter(|(text, _)| !text.is_empty()) {
        let top = block.height;
        block.text(Role::Text, &[plain(text, **style)], **style, column, top);
    }
    block
}

impl Layout<'_> {
    pub fn blocks(&self) -> Vec<Block> {
        let mut blocks = vec![self.person()];
        for section in self.design.order {
            let (title, pieces) = self.section(section);
            let mut pieces = pieces.into_iter();
            let Some(first) = pieces.next() else { continue };
            let mut heading = self.heading(title);
            // A group of skills may be longer than a page, so it is the one thing that may break after its heading.
            if section == Section::Skills {
                heading.ahead = 36.0;
                blocks.extend([heading, first]);
            } else {
                blocks.push(heading.then(first));
            }
            blocks.extend(pieces);
        }
        blocks
    }

    fn column(&self) -> Column {
        Column {
            x: 0.0,
            width: self.width,
            centered: false,
        }
    }

    /// Where the lines under a title stand.
    fn body(&self) -> Column {
        let x = if let Head::Margin { .. } = self.design.head {
            MARGIN
        } else {
            0.0
        };
        Column {
            x,
            width: self.width - x,
            centered: false,
        }
    }

    /// Who it is.
    fn person(&self) -> Block {
        let Design {
            name, label, contact, ..
        } = self.design;
        let basics = &self.resume.basics;
        let centered = self.design.centered;
        let column = Column {
            centered,
            ..self.column()
        };
        let mut block = Block::default();
        block.text(Role::Name, &[plain(&basics.name, *name)], *name, column, 0.0);
        if !said(&basics.label).is_empty() {
            let top = block.height + self.design.label_gap;
            block.text(Role::Text, &[plain(said(&basics.label), *label)], *label, column, top);
        }
        let lives = place(&basics.location, self.language);
        let (phone, email) = (said(&basics.phone), said(&basics.email));
        let digits = phone.replace(|one: char| one != '+' && !one.is_ascii_digit(), "");
        let reach = vec![
            (lives, None),
            (phone.into(), Some(format!("tel:{digits}"))),
            (email.into(), Some(format!("mailto:{email}"))),
        ];
        let urls = basics.profiles.iter().map(|profile| &profile.url).chain(&basics.url);
        // Links on their own line: one long line wraps and leaves a bar hanging at its end.
        let web: Vec<Linked> = urls.map(|url| address(url)).collect();
        block.height += 3.0;
        for line in [reach, web] {
            let filled = line.iter().filter(|(text, _)| !text.is_empty());
            let spans: Vec<_> = filled
                .flat_map(|(text, link)| {
                    let link = link.as_deref();
                    [
                        plain(" | ", *contact),
                        Span {
                            link,
                            ..plain(text, *contact)
                        },
                    ]
                })
                .skip(1)
                .collect();
            let top = block.height;
            block.text(Role::Text, &spans, *contact, column, top);
        }
        block
    }

    fn heading(&self, title: &str) -> Block {
        let Design {
            heading,
            line,
            around_heading,
            ..
        } = self.design;
        let rule = |above: bool| {
            let line = line.as_ref().filter(|line| line.above == above)?;
            Some((Block::rule(self.width, line.thick, line.color), Block::space(line.gap)))
        };
        let mut text = Block::default();
        text.text(Role::Heading, &[plain(title, *heading)], *heading, self.column(), 0.0);
        let above = rule(true).into_iter().flat_map(|(rule, gap)| [rule, gap]);
        let below = rule(false).into_iter().flat_map(|(rule, gap)| [gap, rule]);
        once(Block::space(around_heading.0))
            .chain(above)
            .chain(once(text))
            .chain(below)
            .chain(once(Block::space(around_heading.1)))
            .fold(Block::default(), Block::then)
    }

    /// The heading of a section and its pieces, in order. The first one stays with the heading.
    fn section(&self, section: Section) -> (&'static str, Vec<Block>) {
        let Self { resume, words, .. } = self;
        let written = |date: &Option<String>| month(date.as_deref(), self.language);
        let from_to =
            |start: &Option<String>, end: &Option<String>| period(start.as_deref(), end.as_deref(), self.language);
        match section {
            Section::Summary => {
                let text = said(&resume.basics.summary);
                let summary = (!text.is_empty()).then(|| self.paragraph(text, None, self.column()));
                (words.summary, summary.into_iter().collect())
            }
            Section::Work => {
                let jobs = resume.work.iter().map(|job| {
                    let titled = !job.position.is_empty();
                    let (title, by) = if titled {
                        (&job.position, job.name.as_str())
                    } else {
                        (&job.name, "")
                    };
                    Entry {
                        title: title.clone(),
                        by: joined([by, said(&job.location)], ", "),
                        dates: from_to(&job.start_date, &job.end_date),
                        points: &job.highlights,
                        ..Entry::default()
                    }
                });
                (words.work, self.entries(jobs))
            }
            Section::Education => {
                let schools = resume.education.iter().map(|school| {
                    let degree = joined([said(&school.study_type), said(&school.area)], " ");
                    let (title, by) = if degree.is_empty() {
                        (school.institution.clone(), String::new())
                    } else {
                        (degree, school.institution.clone())
                    };
                    let score = said(&school.score);
                    Entry {
                        title,
                        by,
                        dates: from_to(&school.start_date, &school.end_date),
                        grade: if score.is_empty() {
                            String::new()
                        } else {
                            format!("{}: {score}", words.grade)
                        },
                        ..Entry::default()
                    }
                });
                (words.education, self.entries(schools))
            }
            Section::Projects => {
                let projects = resume.projects.iter().map(|project| Entry {
                    title: project.name.clone(),
                    dates: written(&project.date),
                    more: vec![address(said(&project.url)), (said(&project.description).into(), None)],
                    ..Entry::default()
                });
                (words.projects, self.entries(projects))
            }
            Section::Skills => {
                let skills = resume.skills.iter().map(|skill| {
                    let keywords = joined(skill.keywords.iter().map(String::as_str), ", ");
                    let (name, text) = if keywords.is_empty() {
                        (String::new(), skill.name.clone())
                    } else {
                        (skill.name.clone(), keywords)
                    };
                    let date = String::new();
                    Row { name, text, date }
                });
                (words.skills, self.rows(skills))
            }
            Section::Certificates => {
                let named = resume.certificates.iter().filter(|one| !one.name.is_empty());
                let certificates = named.map(|one| Row {
                    text: joined([one.name.as_str(), said(&one.issuer)], " | "),
                    date: written(&one.date),
                    ..Row::default()
                });
                (words.certificates, self.rows(certificates))
            }
            Section::Languages => {
                let named = resume.languages.iter().filter(|one| !one.language.is_empty());
                let spoken: Vec<_> = named
                    .map(|one| match said(&one.fluency) {
                        "" => one.language.clone(),
                        fluency => format!("{} ({fluency})", one.language),
                    })
                    .collect();
                let text = spoken.join(", ");
                (words.languages, self.rows(once(Row { text, ..Row::default() })))
            }
        }
    }

    fn paragraph(&self, text: &str, link: Option<&str>, column: Column) -> Block {
        let style = self.design.text;
        let mut block = Block::default();
        block.text(Role::Text, &[Span { text, style, link }], style, column, 0.0);
        block
    }

    fn entries<'a>(&self, entries: impl Iterator<Item = Entry<'a>>) -> Vec<Block> {
        let titled = entries.filter(|entry| !entry.title.is_empty()).enumerate();
        titled.flat_map(|(at, entry)| self.entry(&entry, at == 0)).collect()
    }

    /// An entry in pieces: its head with its first point, so neither is left alone at the end of a page, and its last
    /// two points, so one is not left alone on the next.
    fn entry(&self, entry: &Entry, first: bool) -> Vec<Block> {
        let filled = entry.points.iter().filter(|point| !point.is_empty()).enumerate();
        let mut points: Vec<_> = filled.map(|(at, point)| self.point(point, at == 0)).collect();
        let mut rest = points.split_off(if points.len() <= 2 { points.len() } else { 1 });
        let last = rest.split_off(rest.len().saturating_sub(2));
        let above = Block::space(if first { 0.0 } else { self.design.between });
        let more = entry.more.iter().filter(|(text, _)| !text.is_empty());
        let more = more.map(|(text, link)| self.paragraph(text, link.as_deref(), self.body()));
        let head = more.chain(points).fold(above.then(self.head(entry)), Block::then);
        once(head)
            .chain(rest)
            .chain(last.into_iter().reduce(Block::then))
            .collect()
    }

    fn head(&self, entry: &Entry) -> Block {
        match &self.design.head {
            Head::Lines {
                title,
                by,
                dates,
                grade,
            } => {
                let top = self.beside_dates(&[plain(&entry.title, *title)], 12.0, plain(&entry.dates, *dates));
                below(top, &[(&entry.by, by), (&entry.grade, grade)], self.column())
            }
            Head::Line { title, by, dates } => {
                let rest = joined([entry.by.as_str(), &entry.grade], ", ");
                let rest = if rest.is_empty() { rest } else { format!(" | {rest}") };
                let line = [plain(&entry.title, *title), plain(&rest, *by)];
                self.beside_dates(&line, 10.0, plain(&entry.dates, *dates))
            }
            Head::Margin { title, by, margin } => {
                let lines = [(&entry.title, title), (&entry.by, by), (&entry.grade, by)];
                let mut block = below(Block::default(), &lines, self.body());
                // They stand left of the title and still come after it in the file. Drawn first, they cost a reader
                // half of the fields.
                block.text(Role::Text, &[plain(&entry.dates, *margin)], *margin, ASIDE, 0.0);
                block
            }
        }
    }

    /// A title with the dates at the right, and this much between them.
    fn beside_dates(&self, title: &[Span], gap: f32, dates: Span) -> Block {
        let wide = width_of(&dates);
        let mut block = Block::default();
        let column = self.column();
        let left = Column {
            width: self.width - wide - gap,
            ..column
        };
        let right = Column {
            x: self.width - wide,
            ..column
        };
        block.text(Role::Text, title, title[0].style, left, 0.0);
        block.text(Role::Text, &[dates], dates.style, right, 0.0);
        block
    }

    fn point(&self, text: &str, first: bool) -> Block {
        let Design {
            text: style,
            mark,
            indent,
            ..
        } = self.design;
        let top = if first {
            self.design.first_point_gap
        } else {
            self.design.point_gap
        };
        let body = self.body();
        let beside = Column {
            x: body.x + indent,
            width: body.width - indent,
            ..body
        };
        let mut block = Block::default();
        block.text(Role::Mark, &[plain("• ", *mark)], *mark, body, top);
        block.text(Role::Point, &[plain(text, *style)], *style, beside, top);
        block
    }

    fn rows(&self, rows: impl Iterator<Item = Row>) -> Vec<Block> {
        let filled = rows.filter(|row| !row.text.is_empty()).enumerate();
        filled.map(|(at, row)| self.row(&row, at == 0)).collect()
    }

    fn row(&self, row: &Row, first: bool) -> Block {
        let top = if first { 0.0 } else { self.design.row_gap };
        let Design { text, strong, .. } = self.design;
        let mut block = Block::default();
        block.flows = true;
        if let Head::Margin { by, margin, .. } = &self.design.head {
            let name = format!("{}:", row.name);
            if !row.name.is_empty() {
                block.text(Role::Text, &[plain(&name, *margin)], *margin, ASIDE, top);
            }
            block.text(Role::Text, &[plain(&row.text, *by)], *by, self.body(), top);
            if row.name.is_empty() {
                block.text(Role::Text, &[plain(&row.date, *margin)], *margin, ASIDE, top);
            }
        } else {
            let name = if row.name.is_empty() {
                String::new()
            } else {
                format!("{}: ", row.name)
            };
            let written = joined([row.text.as_str(), &row.date], " | ");
            block.text(
                Role::Text,
                &[plain(&name, *strong), plain(&written, *text)],
                *text,
                self.column(),
                top,
            );
        }
        block
    }
}
