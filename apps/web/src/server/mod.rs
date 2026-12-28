//! The server: it draws the pages, answers the API, and does what the schedule calls for.
mod api;
mod apps;
mod downloads;
#[cfg(any(feature = "invented", test))]
mod drawn;
mod fitting;
mod headers;
mod host;
mod others;
mod session;

pub use fitting::search_for;
pub use headers::Nonce;
pub use session::{Session, call, draws_dark, fit, forget_key, given_email, invalid, keep_dark, keep_key};

use crate::app::App;
use crate::route::Route;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware::{from_fn, from_fn_with_state};
use axum::routing::{any, get, post};
use contract::PublicApi;
use dioxus::server::{DioxusRouterExt, FullstackState, ServeConfig, render_handler};
use host::{Background, Failure};
use server::Server;
use std::process::ExitCode;
use std::sync::Arc;
use store::settings::{Hidden, Settings};

/// What every request is answered with.
#[derive(Clone)]
pub struct Site {
    pub api: Arc<dyn PublicApi>,
    /// The same with what only the schedule and the payment company call. None on the invented site.
    pub server: Option<Server>,
    pub background: Background,
}

pub fn main() -> ExitCode {
    // This program reads the files of strangers in another process of itself, which does that and nothing else.
    if ::server::resumes::child() {
        return ExitCode::SUCCESS;
    }
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build();
    let command = std::env::args().nth(1);
    let done = runtime
        .map_err(Into::into)
        .and_then(|runtime| runtime.block_on(run(command.as_deref())));
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("{failure}");
            ExitCode::FAILURE
        }
    }
}

/// One program, so that nothing else has to be deployed to change the tables.
async fn run(command: Option<&str>) -> Result<(), Failure> {
    match command {
        None => {
            // What a panic says can quote what someone sent.
            std::panic::set_hook(Box::new(|panic| {
                let place = panic.location().map(ToString::to_string);
                store::log::log("panicked", serde_json::json!({ "where": place }));
            }));
            let background = Background::here();
            let site = Site::open(background.clone())?;
            host::run(router(site), background).await
        }
        Some("migrate") => {
            let address = std::env::var("DATABASE_URL").map_err(|_| "Set DATABASE_URL to the database to migrate.")?;
            let applied = store::migrations::migrate(&store::db::options(&Hidden::new(address))?).await?;
            match applied[..] {
                [] => println!("The database is up to date."),
                _ => println!("Applied {}", applied.join(", ")),
            }
            Ok(())
        }
        Some(other) => {
            Err(format!("There is no command {other}. There is migrate, and none to serve the site.").into())
        }
    }
}

impl Site {
    fn open(background: Background) -> Result<Self, Failure> {
        #[cfg(feature = "invented")]
        if std::env::var("AIHAWK_FAKE").as_deref() == Ok("1") {
            return Ok(Self::invented(background));
        }
        let server = Server::new(Settings::from_env()?, Arc::new(background.clone()))?;
        Ok(Self::with(server, background))
    }

    fn with(server: Server, background: Background) -> Self {
        Self {
            api: Arc::new(server.clone()),
            server: Some(server),
            background,
        }
    }

    /// Invented people and jobs in memory, to work on the pages without a database.
    #[cfg(any(feature = "invented", test))]
    fn invented(background: Background) -> Self {
        let offered = contract::Offered {
            chatgpt: true,
            claude: true,
        };
        Self {
            api: Arc::new(invented::Invented::new(drawn::Drawn, offered)),
            server: None,
            background,
        }
    }
}

#[cfg(all(feature = "invented", not(debug_assertions)))]
compile_error!("The invented site opens for everyone, so it is never part of an optimised build.");

/// Everything the site answers.
fn router(site: Site) -> Router {
    let others = Router::<FullstackState>::new()
        .nest("/api", api::router(site.clone()))
        .merge(for_apps(site.clone()));
    let pages = others
        .route("/robots.txt", get(others::robots))
        .route("/sitemap.xml", get(others::sitemap))
        // Who presses the button before the program is there gets the page again, with their address in it.
        .route("/sign-in", get(render_handler).post(others::with_email));
    let pages = pages.register_server_functions();
    // Behind a CDN, and in a test, there are no files beside the program.
    let pages = if host::has_files() {
        pages.serve_static_assets()
    } else {
        pages
    };
    // A page goes out whole. In pieces, its head and status would be sent before it is known whether
    // it opens, and without scripts its pieces would never come together.
    let pages = pages
        .fallback(get(headers::page_or_nothing))
        .with_state(FullstackState::new(ServeConfig::new(), App));
    let site = pages
        // A resume may have 4 MB, and the form around it takes a little more.
        .layer(DefaultBodyLimit::max(contract::MAX_RESUME_BYTES + 400_000))
        .layer(from_fn(headers::same_origin))
        .layer(from_fn_with_state(site, headers::around));
    // Around all of it, because Axum says which methods an address takes only when every layer is done.
    Router::new()
        .fallback_service(site)
        .layer(from_fn(headers::which_methods))
}

/// What AI apps call, and the files a person opens. Each looks for itself who is asking.
fn for_apps(site: Site) -> Router<FullstackState> {
    let all = Router::new()
        .route("/oauth/decision", post(apps::decided))
        .route("/profile/resume.pdf", get(downloads::resume))
        .route("/resume/for/{listing}/resume.pdf", get(downloads::resume_for));
    let addresses = ::server::agents::ADDRESSES.into_iter();
    addresses
        .fold(all, |all, address| all.route(address, any(apps::asked)))
        .with_state(site)
}

/// The page at an address, as the router reads it.
fn page_at(address: &str) -> Option<Route> {
    address.parse().ok()
}

#[cfg(test)]
mod tests;
