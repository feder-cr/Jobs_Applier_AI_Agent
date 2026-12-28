//! `dx`, the tool of Dioxus that builds the server and the browser's part of the site together.
use crate::{Result, run, target};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const VERSION: &str = "0.8.0-alpha.4";
/// The build that brings its own C library: Vercel's machine has an older one than the other build asks for.
const ARCHIVE: &str =
    "https://github.com/DioxusLabs/dioxus/releases/download/v0.8.0-alpha.4/dx-x86_64-unknown-linux-musl.tar.gz";
const SHA256: &str = "f702c1c0267aa1de4f054884ac22bbb5fc4c78364e7458dac91cfd9b3f2c41e1";

/// The one that is installed if it is the right one, or else, on Linux, one that is fetched once.
pub fn dx() -> Result<PathBuf> {
    let installed = Command::new("dx").arg("--version").output();
    let says = |output: &[u8]| String::from_utf8_lossy(output).split(' ').any(|word| word == VERSION);
    if installed.is_ok_and(|output| says(&output.stdout)) {
        return Ok("dx".into());
    }
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err(format!("Install dx first: cargo install dioxus-cli --version {VERSION} --locked").into());
    }
    let folder = target().join("dx-tool").join(VERSION);
    let program = folder.join("dx");
    if !program.exists() {
        fs::create_dir_all(&folder)?;
        let archive = folder.join("dx.tar.gz");
        run(Command::new("curl")
            .args(["-sSfL", "--retry", "3", "-o"])
            .arg(&archive)
            .arg(ARCHIVE))?;
        let sum = Command::new("sha256sum").arg(&archive).output()?;
        if !sum.stdout.starts_with(SHA256.as_bytes()) {
            return Err("dx is not the file it was when it was pinned".into());
        }
        run(Command::new("tar").arg("xzf").arg(&archive).arg("-C").arg(&folder))?;
        fs::remove_file(archive)?;
    }
    Ok(program)
}
