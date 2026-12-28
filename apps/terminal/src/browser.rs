//! Opening an address in the person's own browser.

use std::env;
use url::Url;

/// Tries to. Whoever calls this shows the address too: over SSH, or on a Linux with no desktop, there is no browser for
/// the person to see, and one made of text would start over what is being said here. What is not the web's is not opened.
pub fn open(address: &str) {
    if is_the_webs(address)
        && at_a_desktop(cfg!(target_os = "linux"), |name| {
            env::var_os(name).is_some_and(|value| !value.is_empty())
        })
    {
        // The address is on the screen already, so there is nothing to say when this fails.
        let _ = show(address);
    }
}

/// In a group of its own: Ctrl+C here does not close the browser that this started.
#[cfg(target_os = "linux")]
fn show(address: &str) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    let theirs = env::var("BROWSER").unwrap_or_default();
    // The third opens Windows' browser from a Linux inside of it.
    let mut openers = [theirs.as_str(), "xdg-open", "wslview", "x-www-browser"].into_iter();
    let opener = openers.find_map(|name| which::which(name).ok()).unwrap_or_default();
    let mut opener = Command::new(opener);
    opener.arg(address).process_group(0);
    opener
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn show(address: &str) -> std::io::Result<()> {
    webbrowser::open(address)
}

fn is_the_webs(address: &str) -> bool {
    Url::parse(address).is_ok_and(|address| matches!(address.scheme(), "https" | "http"))
}

fn at_a_desktop(on_linux: bool, is_set: impl Fn(&str) -> bool) -> bool {
    let has_a_screen = !on_linux || is_set("DISPLAY") || is_set("WAYLAND_DISPLAY");
    has_a_screen && !is_set("SSH_CONNECTION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_is_opened_only_where_the_person_sees_it() {
        let at = |on_linux, set: &[&str]| at_a_desktop(on_linux, |name| set.contains(&name));
        assert!(at(true, &["DISPLAY"]) && at(true, &["WAYLAND_DISPLAY"]) && at(false, &[]));
        assert!(!at(true, &[]), "a server has no screen");
        assert!(!at(true, &["DISPLAY", "SSH_CONNECTION"]) && !at(false, &["SSH_CONNECTION"]));
    }

    #[test]
    fn only_the_webs_addresses_are_opened() {
        assert!(is_the_webs("https://aihawk.app") && is_the_webs("http://127.0.0.1:3000/link"));
        for other in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ssh://host",
            "calc.exe",
            "",
        ] {
            assert!(!is_the_webs(other), "{other}");
        }
    }
}
