//! What is done once a minute, whoever calls for it.

use std::time::Duration;

use store::later::later;
use tokio::time::Instant;

use crate::{Result, Server, agents, ai, applications, jobs, mail, money, people};

/// Returns how many applications were read. Every part of it can run twice at the same time, here or in the version of
/// the site before this one, because each takes its rows with a lock.
pub async fn every_minute(server: &Server) -> Result<usize> {
    for sweep in [
        "DELETE FROM rate_limits WHERE ends_at < now()",
        "DELETE FROM sign_ins WHERE expires_at < now()",
        "DELETE FROM catalog WHERE ends_at < now()",
    ] {
        sqlx::query(sweep).execute(&server.db).await?;
    }
    people::sweep_keys(server).await?;
    agents::sweep_agents(server).await?;
    ai::sweep_links(server).await?;
    ai::sweep_tasks(server).await?;
    jobs::keep_one_ready(server).await?;
    // The mail first: it is one call, and reading applications can use up what the service lets us ask in a minute.
    mail::fetch_new(server).await;
    let telling = server.clone();
    later(&*server.later, "news_not_sent", async move {
        mail::tell_people(&telling).await
    });
    let until = Instant::now() + Duration::from_secs(40);
    let (read, deleted, settled) = tokio::join!(
        applications::refresh_due(server, None, until),
        mail::finish_deletions(server),
        money::settle_open(server),
    );
    deleted.and(settled).and(read)
}
