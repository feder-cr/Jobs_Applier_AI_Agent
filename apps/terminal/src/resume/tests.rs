use super::*;
use crate::site::PDF;

struct Folder(tempfile::TempDir);

impl Folder {
    fn with(names: &[&str]) -> Self {
        let folder = Self(tempfile::tempdir().unwrap());
        for name in names {
            fs::write(folder.path(name), PDF).unwrap();
        }
        folder
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }
}

/// A change to the path of the file, as something writes it.
type Written = fn(&str) -> String;

#[test]
fn a_resume_is_found_however_its_path_is_written() {
    for (how, name, written) in [
        ("quoted", "My CV.pdf", (|file| format!("  '{file}' ")) as Written),
        ("a blank at the end", "My CV.pdf", |file| format!("{file} ")),
        ("a quote with no partner", "My CV.pdf", |file| format!("\"{file}")),
        ("an unseen mark, from Properties", "My CV.pdf", |file| {
            format!("\u{202a}{file}")
        }),
        ("a wide blank typed", "My CV.pdf", |file| {
            file.replace("My CV", "My\u{a0}CV")
        }),
        ("a wide blank in the name", "My\u{a0}CV.pdf", str::to_owned),
        ("PowerShell's call", "My CV.pdf", |file| format!("& '{file}'")),
        ("PowerShell's doubled quote", "Ada's CV.pdf", |file| {
            format!("& '{}'", file.replace('\'', "''"))
        }),
        ("an address", "My CV.pdf", |file| {
            url::Url::from_file_path(file).unwrap().into()
        }),
        ("its ending hidden", "My CV.pdf", |file| file.replace(".pdf", "")),
        ("in small letters, its ending hidden", "My CV.pdf", |file| {
            file.replace("My CV.pdf", "my cv")
        }),
    ] {
        let folder = Folder::with(&[name]);
        let file = folder.path(name);
        assert_eq!(find(&written(file.to_str().unwrap())).as_ref(), Ok(&file), "{how}");
    }
}

#[test]
fn a_shells_escapes_are_undone_off_windows_alone() {
    let has = |written: &str, on_windows, reading: &str| readings(written, on_windows).contains(&reading.to_owned());
    assert!(has(r"My\ Resume\ \(1\).pdf", false, "My Resume (1).pdf"));
    assert!(has(r"'Ada'\''s CV.pdf'", false, "Ada's CV.pdf"));
    assert!(
        !has(r"My\ CV.pdf", true, "My CV.pdf"),
        "there it stands between two folders"
    );
}

#[test]
fn an_address_that_names_a_computer_is_this_one_but_on_windows() {
    let address = "file://adas-laptop/home/ada/My%20CV.pdf";
    assert!(readings(address, false).contains(&"/home/ada/My CV.pdf".into()));
    assert!(readings(address, true).contains(&"//adas-laptop/home/ada/My CV.pdf".into()));
    assert!(readings("file:///C:/My%20CV.pdf", true).contains(&"C:/My CV.pdf".into()));
}

#[cfg(unix)]
#[test]
fn the_file_as_written_wins_over_any_other_reading() {
    let folder = Folder::with(&[r"My\ CV.pdf", "My CV.pdf"]);
    let file = folder.path(r"My\ CV.pdf");
    assert_eq!(find(file.to_str().unwrap()), Ok(file));
}

#[test]
fn what_is_no_file_is_said_and_never_guessed() {
    let folder = Folder::with(&["cv.pdf", "cv.docx", "cv.png"]);
    assert_eq!(find(folder.path("").to_str().unwrap()), Err(BadResume::Folder));
    let two = find(folder.path("cv").to_str().unwrap()).unwrap_err();
    assert_eq!(two, BadResume::Several("cv.docx, cv.pdf".into()));
    for nothing in ["nothing.pdf", &"x".repeat(5000), "~nobody-at-all/cv.pdf", "Ada's", ""] {
        assert_eq!(find(nothing), Err(BadResume::NotFound), "{nothing}");
    }
}

#[test]
fn only_a_pdf_is_sent_and_what_it_is_counts_and_not_its_name() {
    let folder = Folder::with(&["cv.pdf"]);
    let file = folder.path("cv.pdf");
    let late = [b"\n\n", PDF].concat();
    fs::write(&file, &late).unwrap();
    let read_file = read(&file).unwrap();
    assert_eq!((read_file.bytes, read_file.file_name.as_str()), (late, "cv.pdf"));
    fs::write(&file, "PK a Word file").unwrap();
    assert_eq!(read(&file).unwrap_err(), BadResume::NotPdf("cv.pdf".into()));
    assert!(matches!(read(&folder.path("gone.pdf")), Err(BadResume::NotOpened(_))));
}

#[test]
fn a_pdf_over_4_mb_is_not_sent() {
    let folder = Folder::with(&[]);
    let file = folder.path("cv.pdf");
    let mut bytes = PDF.to_vec();
    bytes.resize(MAX_RESUME_BYTES, b' ');
    fs::write(&file, &bytes).unwrap();
    assert_eq!(read(&file).unwrap().bytes.len(), MAX_RESUME_BYTES);
    bytes.push(b' ');
    fs::write(&file, &bytes).unwrap();
    assert_eq!(read(&file).unwrap_err(), BadResume::TooLarge("cv.pdf".into()));
}
