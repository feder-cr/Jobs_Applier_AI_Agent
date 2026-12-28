//! Everything the site does for a person. Each module keeps its tables to itself: what others may call is what it names.
//!
//! A function takes the [`Server`] and the [`Person`](people::Person) it works for. One that has to be part of someone
//! else's transaction takes the transaction. Whoever is outside goes through [`contract::PublicApi`], which the server
//! is.

pub mod agents;
pub mod ai;
mod api;
pub mod applications;
mod counts;
mod error;
pub mod jobs;
pub mod mail;
pub mod money;
mod outside;
pub mod people;
pub mod resumes;
mod schedule;
pub mod service;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use std::sync::Arc;

use store::later::Later;
use store::settings::Settings;
use store::{Db, db};

pub use api::Me;
pub use error::{Error, Result, told};
pub use schedule::every_minute;

/// What all of it needs. A clone is the same server.
#[derive(Clone)]
pub struct Server {
    pub settings: Arc<Settings>,
    pub db: Db,
    pub(crate) outside: reqwest::Client,
    pub(crate) service: Arc<dyn service::Connections>,
    pub(crate) later: Arc<dyn Later>,
    pub(crate) underway: Arc<jobs::Underway>,
}

/// Why the server cannot start.
#[derive(Debug, thiserror::Error)]
pub enum NoStart {
    #[error("DATABASE_URL is not the address of a Postgres.")]
    Database(#[source] sqlx::Error),
    #[error("There is no way to call anyone outside.")]
    Outside(#[source] reqwest::Error),
    #[error(transparent)]
    Service(#[from] service::NoConnection),
}

impl Server {
    /// Reaches for nothing yet: a server starts while its database is still away.
    pub fn new(settings: Settings, later: Arc<dyn Later>) -> Result<Self, NoStart> {
        let outside = outside::client().map_err(NoStart::Outside)?;
        Ok(Self {
            db: Db::new(db::options(&settings.database_url).map_err(NoStart::Database)?),
            service: Arc::new(service::Live::new(&settings.service, outside.clone())?),
            settings: Arc::new(settings),
            outside,
            later,
            underway: Arc::default(),
        })
    }
}
