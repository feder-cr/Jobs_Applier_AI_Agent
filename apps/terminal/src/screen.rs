//! What is printed, and what the person is asked. What a command was asked for is on stdout. All else, the questions too,
//! is on stderr.

use crate::ending::{End, Exit, Failure};
use crate::home::{command, typed};
use crate::json::pretty;
use serde_json::Value;
use std::io::{ErrorKind, IsTerminal, Write, stderr, stdin, stdout};
use tokio::signal::ctrl_c;
use tokio::task::spawn_blocking;

/// A line for the person, apart from what the command was asked for.
pub fn note(line: &str) {
    say(&typed(line, &command()));
}

/// The same, letter by letter.
pub fn say(line: &str) {
    // When nobody reads stderr there is nobody to tell.
    let _ = writeln!(stderr(), "{line}");
}

/// What the command was asked for.
pub fn out(text: &str) -> Result<(), End> {
    let mut to = stdout().lock();
    let written = writeln!(to, "{text}").and_then(|()| to.flush());
    written.map_err(|error| match error.kind() {
        // Whoever read it has what they wanted, such as `head`.
        ErrorKind::BrokenPipe => End::Quietly(Exit::Failed),
        _ => Failure::new(format!("The output could not be written: {error}")).into(),
    })
}

/// Nothing at all for no lines.
pub fn out_lines(lines: &[String]) -> Result<(), End> {
    if lines.is_empty() {
        Ok(())
    } else {
        out(&lines.join("\n"))
    }
}

pub fn out_json(value: &Value) -> Result<(), End> {
    out(&pretty(value))
}

/// Whether a person is at the terminal, to be asked something.
pub fn is_attended() -> bool {
    stdin().is_terminal() && stderr().is_terminal()
}

/// A line the person types. The wait is in a thread of its own, so that Ctrl+C is heard.
async fn line() -> Result<String, End> {
    let typed = spawn_blocking(|| {
        let mut line = String::new();
        let is_there = stdin().read_line(&mut line).is_ok_and(|size| size > 0);
        is_there.then(|| line.trim_end_matches(['\r', '\n']).to_owned())
    });
    let line = tokio::select! {
        line = typed => line.ok().flatten(),
        _ = ctrl_c() => None,
    };
    line.ok_or(End::Aborted { at_a_question: true })
}

fn question(words: &str) {
    let mut to = stderr().lock();
    let _ = write!(to, "{words}: ").and_then(|()| to.flush());
}

pub async fn prompt(words: &str) -> Result<String, End> {
    loop {
        question(words);
        let line = line().await?;
        if !line.is_empty() {
            return Ok(line);
        }
    }
}

/// `usually` is what an empty line means.
pub async fn confirm(words: &str, usually: bool) -> Result<bool, End> {
    loop {
        question(&format!("{words} [{}]", if usually { "Y/n" } else { "y/N" }));
        match line().await?.trim().to_lowercase().as_str() {
            "" => return Ok(usually),
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => note("Error: invalid input"),
        }
    }
}

/// How stdout looks: a terminal with a width and with colors, or a file or another program with neither.
#[derive(Debug, Clone, Copy)]
pub struct Page {
    pub width: Option<usize>,
    pub has_colors: bool,
}

impl Page {
    pub fn of_stdout() -> Self {
        let is_terminal = stdout().is_terminal();
        #[cfg(windows)]
        let is_terminal = is_terminal && crossterm::ansi_support::supports_ansi();
        let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        Self {
            width: is_terminal.then(width),
            has_colors: is_terminal && !is_set("NO_COLOR"),
        }
    }

    pub fn dim(self, text: &str) -> String {
        self.styled(2, text)
    }

    pub fn bold(self, text: &str) -> String {
        self.styled(1, text)
    }

    fn styled(self, style: u8, text: &str) -> String {
        if self.has_colors {
            format!("\x1b[{style}m{text}\x1b[0m")
        } else {
            text.into()
        }
    }

    /// Rows in columns, as wide as the terminal at most, without a column in which nothing stands. To a file or another
    /// program they go whole, with a tab between the cells and no heads.
    pub fn table<const N: usize>(self, heads: [&str; N], rows: Vec<[String; N]>) -> Vec<String> {
        let in_one_line = |cell: String| cell.split_whitespace().collect::<Vec<_>>().join(" ");
        let rows: Vec<[String; N]> = rows.into_iter().map(|row| row.map(in_one_line)).collect();
        let Some(width) = self.width else {
            return rows.iter().map(|row| row.join("\t")).collect();
        };
        let heads = heads.map(str::to_owned);
        let mut widths: [usize; N] = std::array::from_fn(|at| {
            let longest = rows.iter().map(|row| length(&row[at])).max();
            longest
                .filter(|cell| *cell > 0)
                .map_or(0, |cell| cell.max(length(&heads[at])))
        });
        let gaps = widths.iter().filter(|width| **width > 0).count().saturating_sub(1);
        let mut over = (widths.iter().sum::<usize>() + 2 * gaps).saturating_sub(width);
        // The widest columns give way; the first is the id, which is typed again and is never cut.
        while over > 0 {
            let widest = widths[1..].iter().copied().max().unwrap_or_default();
            let Some(column) = widths[1..].iter_mut().find(|width| **width == widest && widest > 8) else {
                break;
            };
            *column -= 1;
            over -= 1;
        }
        let line = |row: &[String; N]| {
            let cells = row
                .iter()
                .zip(widths)
                .filter(|(_, width)| *width > 0)
                .map(|(cell, width)| {
                    let cut = if length(cell) <= width {
                        cell.clone()
                    } else {
                        cell.chars().take(width - 1).chain(['…']).collect()
                    };
                    format!("{cut:<width$}")
                });
            cells.collect::<Vec<_>>().join("  ").trim_end().to_owned()
        };
        let mut lines = vec![self.dim(&line(&heads))];
        lines.extend(rows.iter().map(line));
        lines
    }

    /// Names, and beside each what it holds.
    pub fn pairs(self, pairs: &[(&str, String)]) -> String {
        let width = pairs.iter().map(|(name, _)| length(name)).max().unwrap_or_default();
        let lines = pairs
            .iter()
            .map(|(name, value)| format!("{}  {value}", self.dim(&format!("{name:<width$}"))));
        lines.collect::<Vec<_>>().join("\n")
    }
}

fn length(text: &str) -> usize {
    text.chars().count()
}

/// Of the terminal, in letters.
pub fn width() -> usize {
    let said = std::env::var("COLUMNS").ok().and_then(|columns| columns.parse().ok());
    let seen = || {
        crossterm::terminal::size()
            .ok()
            .map(|(columns, _)| usize::from(columns))
    };
    let positive = |width: &usize| *width > 0;
    said.filter(positive).or_else(seen).filter(positive).unwrap_or(80)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_as_wide_as_the_terminal_and_has_no_empty_column() {
        let page = |width| Page {
            width,
            has_colors: false,
        };
        let row = |id: &str, title: &str, fit: &str| [id.into(), title.into(), String::new(), fit.into()];
        let rows = vec![
            row("lst_0", "Backend Engineer, Payments", "4/5"),
            row("lst_1", "Nurse", ""),
        ];
        let heads = ["ID", "Title", "Application", "Fit"];
        assert_eq!(
            page(Some(30)).table(heads, rows.clone()),
            [
                "ID     Title               Fit",
                "lst_0  Backend Engineer,…  4/5",
                "lst_1  Nurse"
            ]
        );
        assert_eq!(page(None).table(heads, rows)[1], "lst_1\tNurse\t\t");
    }
}
