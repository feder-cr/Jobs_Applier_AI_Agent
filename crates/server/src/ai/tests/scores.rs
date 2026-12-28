use contract::{AiApi, JobScore, Saved, Score};

use crate::ai::score::shortened;
use crate::ai::{save_scores, scores_for};
use crate::testing::{SignedIn, TestServer};

fn score(value: u8, reason: &str) -> JobScore {
    JobScore {
        listing_id: "job_austin".into(),
        score: Score {
            value,
            reason: reason.into(),
        },
    }
}

impl TestServer {
    pub(super) async fn score_of(&self, someone: &SignedIn, listing: &str) -> Option<(u8, String)> {
        let mut scores = scores_for(&self.server, &someone.person, &[listing.into()])
            .await
            .unwrap();
        scores.remove(listing).map(|score| (score.value, score.reason))
    }
}

#[tokio::test]
async fn a_score_is_the_persons_own_is_replaced_by_a_newer_one_and_is_sealed() {
    let test = TestServer::new().await;
    let (jane, john) = (
        test.signed_in("jane@example.com").await,
        test.signed_in("john@example.com").await,
    );
    let both = vec![score(2, "First."), score(3, "Knows\nGo.")];
    assert_eq!(jane.api.save_scores(both).await, Ok(Saved { saved: 1 }));
    assert_eq!(test.score_of(&jane, "job_austin").await, Some((3, "Knows Go.".into())));
    assert_eq!(test.score_of(&john, "job_austin").await, None);
    jane.api.save_scores(vec![score(5, "Second.")]).await.unwrap();
    assert_eq!(test.score_of(&jane, "job_austin").await, Some((5, "Second.".into())));
    let stored: Vec<Vec<u8>> = sqlx::query_scalar("SELECT content FROM job_scores")
        .fetch_all(&test.server.db)
        .await
        .unwrap();
    let [stored] = &stored[..] else { panic!("there is one") };
    assert!(!String::from_utf8_lossy(stored).contains("Second"));
}

#[tokio::test]
async fn the_oldest_scores_go_when_there_are_more_than_anyone_reads() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane@example.com").await;
    let many = (0..5000).map(|at| JobScore {
        listing_id: format!("job_{at}").into(),
        ..score(3, "Fits.")
    });
    save_scores(&test.server, &jane.person, many.collect()).await.unwrap();
    test.run("UPDATE job_scores SET scored_at = now() - interval '1 day' WHERE listing_id = 'job_7'")
        .await;
    save_scores(&test.server, &jane.person, vec![score(4, "Fits.")])
        .await
        .unwrap();
    assert_eq!(test.one::<i64>("SELECT count(*) FROM job_scores").await, 5000);
    assert_eq!(test.score_of(&jane, "job_7").await, None);
    assert!(test.score_of(&jane, "job_austin").await.is_some());
}

#[test]
fn a_text_that_is_too_long_ends_in_three_dots_and_never_in_half_a_letter() {
    assert_eq!(shortened("four", 4), "four");
    assert_eq!(shortened("Fits well.", 8), "Fits...");
    // Each eagle counts as two, and the third would be cut in half.
    assert_eq!(shortened(&"🦅".repeat(5), 8), "🦅🦅...");
}
