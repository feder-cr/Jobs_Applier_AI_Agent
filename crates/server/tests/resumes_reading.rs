//! Files are read by this same program, started again, so the test that does it has a `main` of its own.

use std::time::{Duration, Instant};

use contract::{File, Language, Paper, PersonApi, ResumeDocument, ResumeLook, Template};
use futures_util::future::join_all;
use miniz_oxide::deflate::compress_to_vec_zlib;
use paper::Drawing;
use resume::samples::{buyer, engineer, nurse, scripts};
use resume::texts;
use server::resumes::child;
use server::testing::{TestServer, invented_resume};
use store::testing::heard;

fn main() {
    if child() {
        return;
    }
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    runtime.expect("a runtime starts").block_on(async {
        every_sample_drawn_here_is_read_with_the_same_facts().await;
        slow_files_of_several_people_at_once_hold_up_nobody_for_long().await;
    });
    println!("files are read in a process of their own");
}

/// An address is printed without its scheme.
fn facts_in(document: &ResumeDocument) -> Vec<(String, String)> {
    let bare = |text: String| {
        let text = text.trim_start_matches("https://").trim_start_matches("www.");
        text.to_owned()
    };
    let texts = texts(document).into_iter();
    texts.map(|(path, text)| (path, bare(text))).collect()
}

async fn every_sample_drawn_here_is_read_with_the_same_facts() {
    let test = TestServer::new().await;
    let people = [
        (nurse(), Language::En),
        (engineer(), Language::En),
        (buyer(), Language::De),
    ];
    let scripts = scripts().map(|person| (person, Language::En));
    let ways = Template::ALL
        .iter()
        .flat_map(|&template| Paper::ALL.iter().map(move |&paper| (template, paper)));
    for (person, language) in people.into_iter().chain(scripts) {
        let mut facts = facts_in(&person);
        // The one city that no version of the reader has ever known for one.
        facts.retain(|(_, text)| text != "Đà Nẵng");
        let me = test.signed_in("someone@example.com").await.api;
        for (template, paper) in ways.clone() {
            let look = ResumeLook {
                template,
                paper,
                language,
            };
            test.run("TRUNCATE rate_limits").await;
            let file = File {
                bytes: Drawing::new(&person, &look).unwrap().pdf("2026-09-14".parse().unwrap()),
                file_name: "mine.pdf".into(),
            };
            me.put_resume(file).await.unwrap();
            let read = me.resumes().read_upload().await.unwrap().document;
            assert_eq!(facts_in(&read), facts, "{look:?}");
        }
    }
}

/// A small file whose one page unpacks to gigabytes.
fn slow() -> File {
    let page = compress_to_vec_zlib(&vec![b' '; 1 << 30], 6);
    let mut bytes =
        b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] \
        /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >> endobj\n"
            .to_vec();
    bytes.extend(format!("4 0 obj << /Filter /FlateDecode /Length {} >>\nstream\n", page.len()).bytes());
    bytes.extend(page);
    bytes.extend(b"\nendstream endobj\ntrailer << /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    File {
        bytes,
        file_name: "slow.pdf".into(),
    }
}

async fn slow_files_of_several_people_at_once_hold_up_nobody_for_long() {
    let test = TestServer::new().await;
    let slow = slow();
    let several = join_all((0..4).map(|_| test.signed_in("someone@example.com"))).await;
    let jane = test.signed_in("jane.doe@example.com").await.api;
    let _ = heard();
    let start = Instant::now();
    let slow_ones = join_all(several.iter().map(async |someone| {
        let refused = someone.api.put_resume(slow.clone()).await.unwrap_err();
        assert_eq!((refused.status, refused.code.as_str()), (422, "resume_not_pdf"));
    }));
    let hers = async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        jane.put_resume(invented_resume()).await.unwrap();
    };
    let meanwhile = async {
        for _ in 0..10 {
            let asked = Instant::now();
            jane.profile().await.unwrap();
            assert!(asked.elapsed() < Duration::from_millis(500), "{:?}", asked.elapsed());
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::join!(slow_ones, hers, meanwhile);
    assert!(start.elapsed() < Duration::from_secs(22), "{:?}", start.elapsed());
    let heard = heard();
    assert_eq!(heard.len(), 4);
    for line in heard {
        assert_eq!(
            (&line["event"], &line["bytes"]),
            (&"pdf_stopped".into(), &slow.bytes.len().into())
        );
    }
}
