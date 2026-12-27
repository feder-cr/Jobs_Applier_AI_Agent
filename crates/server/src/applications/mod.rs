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

use store::log::facts;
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
    let run = async move { _ = tell.send(work.await) };
    server.later.run(Box::pin(run));
    let stopped = |_| Error::Broken(facts([("error", Some("stopped".into()))]));
    told.await.map_err(stopped)?
}
