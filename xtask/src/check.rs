//! What has to hold before a change goes in.
use crate::{Result, build, cargo, run};
use std::fs;

pub fn check() -> Result<()> {
    run(cargo("fmt").args(["--all", "--check"]))?;
    run(cargo("clippy").args(["--workspace", "--all-targets", "--", "-D", "warnings"]))?;
    let browser = [
        "--target",
        "wasm32-unknown-unknown",
        "--no-default-features",
        "--features",
        "web",
    ];
    run(cargo("clippy")
        .args(["--package", "site"])
        .args(browser)
        .args(["--", "-D", "warnings"]))?;
    run(cargo("test").arg("--workspace"))
}

/// What the program for the browser may take on the way there with its styles, compressed as it is sent. Someone on a phone
/// waits for it. Past this it is time to send each page's code with the page: the feature `split` of the site.
const MOST: u64 = 480_000;

pub fn size() -> Result<()> {
    let built = build::browser()?;
    let mut sent = 0;
    for file in fs::read_dir(built.public.join("assets"))? {
        let file = file?;
        let name = file.file_name().to_string_lossy().into_owned();
        if name.ends_with(".wasm.br") || name.ends_with(".js.br") || name.ends_with(".css.br") {
            println!("{:>9} {name}", file.metadata()?.len());
            sent += file.metadata()?.len();
        }
    }
    println!("{sent:>9} in all, of {MOST}");
    match sent {
        0 => Err("There is nothing compressed to measure.".into()),
        _ if sent > MOST => Err("The browser's part has grown over its limit.".into()),
        _ => Ok(()),
    }
}
