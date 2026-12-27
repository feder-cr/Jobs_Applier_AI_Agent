//! The two halves of the site, built together: the program that is the server, and what runs in the browser.
use crate::dx::dx;
use crate::{Result, run, site, target};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const TARGET: &str = "x86_64-unknown-linux-gnu";

/// What `dx` left.
pub struct Built {
    /// The files that a browser fetches.
    pub public: PathBuf,
    pub server: PathBuf,
}

/// Builds the site and shows it, and again each time a file changes.
pub fn dev() -> Result<()> {
    let mut serve = Command::new(dx()?);
    serve
        .current_dir(site())
        .args(["serve", "--web", "--port", "3012"])
        // Changing the program while it runs is an experiment, and fails for the server here. A change of what is drawn
        // shows at once all the same, and any other builds again.
        .args(["--hot-patch", "false"]);
    serve.args(["@client", "--web", "--no-default-features", "--features", "web dev"]);
    serve.args(["@server", "--server", "--features", "invented dev"]);
    for_this_computer(&mut serve);
    run(&mut serve)
}

/// The `dx` that is fetched for Linux would build the server for its own C library.
fn for_this_computer(dx: &mut Command) {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        dx.args(["--target", TARGET]);
    }
}

/// As people get it: the program, and beside it the files that a browser fetches.
pub fn release() -> Result<Built> {
    // What an earlier build left there would be sent along.
    for old in found()? {
        fs::remove_dir_all(old.join("public"))?;
    }
    let mut dx = Command::new(dx()?);
    dx.current_dir(site())
        .args(["build", "--release", "--debug-symbols", "false", "--web"]);
    dx.args(["@client", "--web", "--no-default-features", "--features", "web"]);
    dx.args(["@server", "--server", "--profile", "server-release"]);
    for_this_computer(&mut dx);
    run(&mut dx)?;
    match found()?.as_slice() {
        [one] => {
            let public = one.join("public");
            name_program(&public)?;
            Ok(Built {
                public,
                server: one.join("server"),
            })
        }
        others => Err(format!("dx left {} builds", others.len()).into()),
    }
}

/// Names the program in the page. Otherwise a browser hears of it from the script, when that is there, and asks for the
/// larger of the two last.
fn name_program(public: &Path) -> Result<()> {
    let files = fs::read_dir(public.join("assets"))?
        .flatten()
        .map(|file| file.file_name());
    let program = files
        .filter_map(|name| name.into_string().ok())
        .find(|name| name.starts_with("site_bg-") && name.ends_with(".wasm"))
        .ok_or("dx left no program for the browser")?;
    let page = public.join("index.html");
    let link =
        format!("<link rel=\"preload\" as=\"fetch\" type=\"application/wasm\" href=\"/assets/{program}\" crossorigin>");
    let html = fs::read_to_string(&page)?.replacen("</head>", &format!("{link}</head>"), 1);
    Ok(fs::write(page, html)?)
}

/// `dx` puts a folder for the workspace in between when the target folder is not in it.
fn found() -> Result<Vec<PathBuf>> {
    const SITE: &str = "site/release/web";
    let dx = target().join("dx");
    let inside = |folder: &Path| Ok::<_, std::io::Error>(folder.read_dir()?.flatten().map(|entry| entry.path()));
    let mut found = vec![dx.join(SITE)];
    if dx.is_dir() {
        found.extend(inside(&dx)?.map(|folder| folder.join(SITE)));
    }
    found.retain(|path| path.join("public").is_dir());
    Ok(found)
}
