//! Applying for a person, following what became of it, and the review they read before anything is sent.

mod answer;
mod edits;
mod form;
mod read;
mod refresh;
mod review;
mod row;
mod send;
mod start;
#[cfg(test)]
mod tests;
mod words;

use serde_json::Value;
use store::log::{facts, log_failure};
use tokio::sync::oneshot;

pub use answer::answer;
pub use read::{applications_for, list_applications, read_application};
pub use refresh::refresh_due;
pub use review::{approve, read_review, reject, save_draft};
pub use start::apply;

use crate::{Error, Result, Server};

/// For work that sends something: it goes on to its end when whoever asked for it has closed the page meanwhile. What
/// breaks off is mended later too, but nobody should have to wait for that.
async fn to_its_end<T: Send + 'static>(
    server: &Server,
    work: impl Future<Output = Result<T>> + Send + 'static,
) -> Result<T> {
    let (tell, told) = oneshot::channel();
    let run = async move {
        // Nobody else would hear that something broke. A refusal was only for them.
        match tell.send(work.await) {
            Ok(()) | Err(Ok(_) | Err(Error::Refused(_))) => {}
            Err(Err(error)) => _ = log_failure("answer_not_heard", &error, Value::Null),
        }
    };
    server.later.run(Box::pin(run));
    let stopped = |_| Error::Broken(facts([("error", Some("stopped".into()))]));
    told.await.map_err(stopped)?
}
