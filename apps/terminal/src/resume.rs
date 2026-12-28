//! The resume: found however its path is written, and checked before it is sent.

use contract::{File, MAX_RESUME_BYTES};
use percent_encoding::percent_decode_str;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// The endings a resume is looked for under when its name is given without one: a Word file is found too, to say what to
/// do with it.
const ENDINGS: [&str; 5] = ["pdf", "docx", "doc", "txt", "md"];

/// A resume that cannot be used, with why and what to do.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum BadResume {
    #[error("There is no file at that path. Drag the file into this window: its path is written for you.")]
    NotFound,
    #[error("That is a folder. Add the file's name, or drag the file itself into this window.")]
    Folder,
    #[error("There are several files with that name: {0}. Add the ending, such as .pdf.")]
    Several(String),
    #[error("{0} could not be opened. Is it open in another program?")]
    NotOpened(String),
    #[error(
        "{0} is not a PDF, and companies' forms ask for one. Save it as PDF in the program you wrote it with, and give \
         that file."
    )]
    NotPdf(String),
    #[error("{0} is over 4 MB. Save a smaller PDF: pictures are what makes it large.")]
    TooLarge(String),
}

/// What an answer may mean, the most literal first.
fn readings(answer: &str, on_windows: bool) -> Vec<String> {
    let mut readings = vec![answer.trim().to_owned()];
    // Without the characters nobody sees, such as the one Windows puts before a path copied from a file's Properties.
    let seen: String = answer
        .chars()
        .filter(|one| one.general_category() != GeneralCategory::Format)
        .collect();
    let seen = seen.trim();
    // "& " is PowerShell's call operator, which VS Code's terminal writes before a dropped file.
    for written in [seen, seen.strip_prefix("& ").unwrap_or(seen).trim()] {
        let bare = unquoted(written);
        readings.extend([bare.to_owned(), bare.replace('\u{a0}', " ")]);
        if written.starts_with('\'') {
            // PowerShell writes a quote inside single quotes twice.
            readings.push(bare.replace("''", "'"));
        }
        if let Some(address) = bare.strip_prefix("file://") {
            readings.push(of_address(address, on_windows));
        }
    }
    // On Windows the backslash separates folders; elsewhere a terminal writes it before a space or a bracket.
    if !on_windows && let Some([word]) = shlex::split(seen).as_deref() {
        readings.push(word.clone());
    }
    // A quote with no partner, as a path copied in part has.
    readings.push(seen.trim_matches(['"', '\'', ' ']).to_owned());
    readings.retain(|reading| !reading.is_empty());
    readings
}

fn unquoted(text: &str) -> &str {
    let within = ['"', '\'']
        .iter()
        .find_map(|quote| text.strip_prefix(*quote)?.strip_suffix(*quote));
    within.map_or(text, str::trim)
}

/// What follows `file://`. The computer it names is a shared folder's on Windows. Elsewhere it is this one, by its own name.
fn of_address(address: &str, on_windows: bool) -> String {
    let address = address.split(['?', '#']).next().unwrap_or_default();
    let (computer, path) = address.split_at(address.find('/').unwrap_or(address.len()));
    let path = percent_decode_str(path).decode_utf8_lossy();
    if !on_windows {
        path.into_owned()
    } else if matches!(computer, "" | "localhost") {
        path.trim_start_matches('/').to_owned()
    } else {
        format!("//{computer}{path}")
    }
}

fn from_the_persons_folder(reading: String) -> PathBuf {
    let rest = reading
        .strip_prefix('~')
        .filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']));
    match (rest, env::home_dir()) {
        (Some(rest), Some(folder)) => folder.join(rest.trim_start_matches(['/', '\\'])),
        _ => reading.into(),
    }
}

/// The file an answer names, written as a terminal writes a dropped file or as a file manager shows it.
pub fn find(answer: &str) -> Result<PathBuf, BadResume> {
    let readings = readings(answer, cfg!(windows)).into_iter();
    let paths: Vec<PathBuf> = readings.map(from_the_persons_folder).collect();
    if let Some(found) = paths.iter().find(|path| path.is_file()) {
        return Ok(found.clone());
    }
    for path in &paths {
        match with_an_ending(path).as_slice() {
            [] => {}
            [one] => return Ok(one.clone()),
            several => {
                let names: Vec<_> = several.iter().map(|file| name_of(file)).collect();
                return Err(BadResume::Several(names.join(", ")));
            }
        }
    }
    Err(if paths.iter().any(|path| path.is_dir()) {
        BadResume::Folder
    } else {
        BadResume::NotFound
    })
}

/// Windows and macOS hide a file's ending, so people type the name without it.
fn with_an_ending(path: &Path) -> Vec<PathBuf> {
    let small = |text: Option<&std::ffi::OsStr>| text.map(|text| text.to_string_lossy().to_lowercase());
    let Some(name) = small(path.file_name()) else {
        return Vec::new();
    };
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
    let Ok(files) = fs::read_dir(folder.unwrap_or(Path::new("."))) else {
        return Vec::new();
    };
    let is_it = |file: &PathBuf| {
        let ending = small(file.extension()).unwrap_or_default();
        small(file.file_stem()).as_ref() == Some(&name) && ENDINGS.contains(&ending.as_str()) && file.is_file()
    };
    let mut alike: Vec<PathBuf> = files.flatten().map(|file| file.path()).filter(is_it).collect();
    alike.sort();
    alike
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// The file, when it is a PDF of a size the API takes. Whether it has text to read is for the API to say.
pub fn read(path: &Path) -> Result<File, BadResume> {
    let file_name = name_of(path);
    let mut bytes = Vec::new();
    // One byte past the limit is enough to know, whatever the file is.
    let read = fs::File::open(path).and_then(|file| file.take(MAX_RESUME_BYTES as u64 + 1).read_to_end(&mut bytes));
    if read.is_err() {
        return Err(BadResume::NotOpened(file_name));
    }
    // A PDF may have a few bytes before its first line.
    let start = &bytes[..bytes.len().min(1024)];
    if !start.windows(5).any(|word| word == b"%PDF-") {
        return Err(BadResume::NotPdf(file_name));
    }
    if bytes.len() > MAX_RESUME_BYTES {
        return Err(BadResume::TooLarge(file_name));
    }
    Ok(File { bytes, file_name })
}

#[cfg(test)]
mod tests;
