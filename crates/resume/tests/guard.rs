//! Files made to do harm, read as the server reads them: in a process of their own.

use miniz_oxide::deflate::core::{CompressorOxide, TDEFLFlush, compress};
use resume::read::guard::{GivenUp, child, resume_of, text_of};
use std::time::{Duration, Instant};
use std::{env, fs};

const MB: usize = 1024 * 1024;
/// Set for a program that is to read one file and end.
const ONCE: &str = "READ_ONCE";

fn main() {
    if child() {
        return;
    }
    if let Some(program) = env::var_os(ONCE) {
        if program == "gone" {
            fs::remove_file(env::current_exe().unwrap()).unwrap();
        }
        return a_pdf_is_read_its_text_and_its_parts();
    }
    a_pdf_is_read_its_text_and_its_parts();
    #[cfg(target_os = "linux")]
    it_reads_however_the_program_was_started();
    a_damaged_pdf_is_no_text_and_the_next_one_is_read_as_ever();
    a_file_that_unpacks_without_end_is_stopped();
    many_at_once_are_all_read();
    println!("the guard holds");
}

/// A PDF with one page, whose commands are given as they stand in the file.
fn pdf(page: &[u8], filter: &str) -> Vec<u8> {
    let stream = [
        format!("<< {filter} /Length {} >>\nstream\n", page.len()).as_bytes(),
        page,
        b"\nendstream",
    ]
    .concat();
    let objects: [&[u8]; 5] = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
        &stream,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ];
    let mut file = b"%PDF-1.4\n".to_vec();
    let mut table = String::new();
    for (at, object) in objects.into_iter().enumerate() {
        table += &format!("{:010} 00000 n \n", file.len());
        file.extend(format!("{} 0 obj\n", at + 1).bytes());
        file.extend(object);
        file.extend(b"\nendobj\n");
    }
    let start = file.len();
    file.extend(format!("xref\n0 6\n0000000000 65535 f \n{table}").bytes());
    file.extend(format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n").bytes());
    file
}

fn invented() -> Vec<u8> {
    let lines = [
        "Jane Doe",
        "jane.doe@example.com | +1 312 555 0123 | linkedin.com/in/jane-doe-example",
        "Experience",
        "Backend Engineer, Harborlight, Jan 2021 - Present",
        "- Built the booking service that 40 teams use every day.",
    ];
    let drawn: String = lines.iter().map(|line| format!("({line}) Tj T*\n")).collect();
    pdf(format!("BT /F1 11 Tf 14 TL 60 740 Td {drawn} ET").as_bytes(), "")
}

/// A small file whose one page unpacks to this many megabytes of the same words.
fn huge(words: &str, megabytes: usize) -> Vec<u8> {
    let mut piece = vec![0; MB];
    let mut deflate = CompressorOxide::default();
    deflate.set_format_and_level(miniz_oxide::DataFormat::Raw, 6);
    let (_, _, length) = compress(
        &mut deflate,
        words.repeat(MB / words.len()).as_bytes(),
        &mut piece,
        TDEFLFlush::Full,
    );
    piece.truncate(length);
    let page = [vec![0x78, 0x9c], piece.repeat(megabytes), vec![3, 0]].concat();
    pdf(&page, "/Filter /FlateDecode")
}

fn a_pdf_is_read_its_text_and_its_parts() {
    let text = text_of(&invented()).unwrap().unwrap().text;
    assert!(text.starts_with("Jane Doe\njane.doe@example.com"), "{text}");
    let resume = resume_of(&invented()).unwrap().unwrap();
    assert_eq!(resume.document.basics.name, "Jane Doe");
    assert_eq!(resume.document.work[0].position, "Backend Engineer");
}

#[cfg(target_os = "linux")]
fn it_reads_however_the_program_was_started() {
    for start in [
        // With less than the reader asks for.
        r#"ulimit -v 500000 && exec "$0""#,
        // With an argument that is no text.
        r#"exec "$0" "$(printf '\377')""#,
        // From a file that a newer program has replaced since.
        r#"cp "$0" "$0.copy" && READ_ONCE=gone exec "$0.copy""#,
    ] {
        let mut shell = std::process::Command::new("sh");
        shell.args(["-c", start]).arg(env::current_exe().unwrap());
        assert!(shell.env(ONCE, "yes").status().unwrap().success(), "{start}");
    }
}

fn a_damaged_pdf_is_no_text_and_the_next_one_is_read_as_ever() {
    assert_eq!(text_of(b"%PDF-1.4 broken").unwrap(), None);
    assert_eq!(resume_of(b"").unwrap(), None);
    assert!(text_of(&invented()).unwrap().is_some());
}

fn a_file_that_unpacks_without_end_is_stopped() {
    for (words, megabytes) in [("BT /F1 11 Tf (engineer) Tj ET\n", 100), (" ", 4000)] {
        let file = huge(words, megabytes);
        assert!(file.len() < contract::MAX_RESUME_BYTES, "{}", file.len());
        let start = Instant::now();
        match text_of(&file) {
            Err(GivenUp::Slow | GivenUp::Ended(_)) => {}
            // A fast computer gets through the words, and keeps few of them.
            Ok(Some(read)) => assert!(megabytes == 100 && read.text.len() <= 500_000),
            other => panic!("{other:?}"),
        }
        assert!(start.elapsed() < Duration::from_secs(6), "{:?}", start.elapsed());
        assert!(text_of(&invented()).unwrap().is_some());
    }
}

fn many_at_once_are_all_read() {
    let file = invented();
    std::thread::scope(|scope| {
        let read = || text_of(&file).unwrap().is_some();
        let all = [(); 8].map(|()| scope.spawn(read));
        assert!(all.into_iter().all(|one| one.join().unwrap()));
    });
}
