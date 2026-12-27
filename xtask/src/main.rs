//! Builds, checks and releases AIHawk: `cargo xtask`.
mod build;
mod check;
mod dx;
mod vercel;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

const HELP: &str = "\
cargo xtask dev       the site on http://localhost:3012, built again when a file changes.
                      AIHAWK_FAKE=1 in front of it: with invented people and jobs, and nothing to set up
cargo xtask check     what has to hold before a change goes in: format, lints, tests
cargo xtask size      builds the browser's part, and fails when someone would have to download too much
cargo xtask migrate   brings the database at DATABASE_URL up to date
cargo xtask build     builds the site for a server of your own: the program, and its files beside it
cargo xtask vercel    builds the site for Vercel, into apps/web/.vercel/output";

fn main() -> ExitCode {
    let task = std::env::args().nth(1);
    let done = match task.as_deref() {
        Some("dev") => build::dev(),
        Some("check") => check::check(),
        Some("size") => check::size(),
        Some("migrate") => run(cargo("run").args(["--package", "site", "--", "migrate"])),
        Some("build") => build::release().map(|built| println!("{}", built.server.display())),
        Some("vercel") => vercel::vercel(),
        _ => {
            println!("{HELP}");
            Ok(())
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("{failure}");
            ExitCode::FAILURE
        }
    }
}

/// The folder of the whole repository.
fn root() -> &'static Path {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent().expect("xtask is a folder in the workspace")
}

fn site() -> PathBuf {
    root().join("apps/web")
}

/// Where cargo builds.
fn target() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root().join("target"), PathBuf::from)
}

fn cargo(command: &str) -> Command {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
    cargo.arg(command).current_dir(root());
    cargo
}

fn run(command: &mut Command) -> Result<()> {
    let status = command.status().map_err(|error| format!("{command:?}: {error}"))?;
    if !status.success() {
        return Err(format!("{command:?} ended with {status}").into());
    }
    Ok(())
}
