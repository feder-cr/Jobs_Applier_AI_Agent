//! Work nobody waits for: it starts once the answer is out.
use std::pin::Pin;

use serde_json::Value;
use tokio_util::task::TaskTracker;

use crate::log::{Failure, log_failure};

pub type Work = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Whoever runs the server knows how work may go on after an answer. On Vercel a plain task would be frozen with the
/// instance, so there the program has to say that it is still busy.
pub trait Later: Send + Sync + 'static {
    fn run(&self, work: Work);
}

/// For a server that stays: a task of its own, which a shutdown can wait for.
#[derive(Debug, Clone, Default)]
pub struct AtOnce(TaskTracker);

impl Later for AtOnce {
    fn run(&self, work: Work) {
        self.0.spawn(work);
    }
}

impl AtOnce {
    /// Resolves once nothing is running any more. New work may still come, before and after.
    pub async fn idle(&self) {
        self.0.close();
        self.0.wait().await;
    }
}

/// Hands `work` over, and what goes wrong in it goes to the log under `event`.
pub fn later<Wrong: Failure>(
    on: &dyn Later,
    event: &'static str,
    work: impl Future<Output = Result<(), Wrong>> + Send + 'static,
) {
    on.run(Box::pin(async move {
        if let Err(error) = work.await {
            log_failure(event, &error, Value::Null);
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::heard;

    #[tokio::test]
    async fn what_goes_wrong_later_is_in_the_log_and_harms_nobody() {
        let tasks = AtOnce::default();
        for _ in 0..2 {
            later(&tasks, "news_not_sent", async { Err(sqlx::Error::PoolTimedOut) });
            later(&tasks, "refresh_failed", async { Ok::<_, sqlx::Error>(()) });
            assert_eq!(heard().len(), 0, "nobody waited for it");
            tasks.idle().await;
            let [line] = &heard()[..] else {
                panic!("one of them went wrong")
            };
            assert_eq!(
                (&line["event"], &line["error"]),
                (&"news_not_sent".into(), &"no_connection_free".into())
            );
        }
    }
}
