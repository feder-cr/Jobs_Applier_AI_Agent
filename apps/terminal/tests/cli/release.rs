//! How the program reaches a person: run.sh, with a release that is on this computer. The program in it is a script, which
//! says how it was started.

use crate::computer::{Computer, Ended};
use crate::wire::{Said, serve};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

const RUN: &str = include_str!("../../../../run.sh");
const FROM: &str = "https://github.com/feder-cr/Jobs_Applier_AI_Agent/releases/latest/download";
const GETTING: &str = "AIHawk: getting the newest version.\n";
const BROKEN: &str = "AIHawk's newest version did not arrive whole, so it was thrown away.\n";
const OFFLINE: &str =
    "AIHawk could not check for its newest version (no connection?). Starting the one on this computer.\n";
const NONE: &str = "AIHawk could not be installed: check your connection and run this again.\n";

struct Release {
    computer: Computer,
    from: String,
    /// The program that is out, whether all of it arrives, and what was asked for.
    out: Arc<Mutex<(String, bool, Vec<String>)>>,
}

fn name() -> &'static str {
    match (cfg!(target_os = "macos"), cfg!(target_arch = "aarch64")) {
        (true, true) => "aihawk-macos-arm64",
        (true, false) => "aihawk-macos-x64",
        (false, true) => "aihawk-linux-arm64",
        (false, false) => "aihawk-linux-x64",
    }
}

fn packed(program: &str) -> Vec<u8> {
    let gzip = Command::new("gzip")
        .arg("-c")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn();
    let mut gzip = gzip.unwrap();
    gzip.stdin.take().unwrap().write_all(program.as_bytes()).unwrap();
    gzip.wait_with_output().unwrap().stdout
}

impl Release {
    fn new() -> Self {
        let out = Arc::new(Mutex::new((String::new(), true, Vec::new())));
        let theirs = Arc::clone(&out);
        let from = serve(move |asked| {
            let (program, is_whole, calls) = &mut *theirs.lock().unwrap();
            calls.push(asked.path.clone());
            let hash: String = Sha256::digest(&*program)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            match asked.path.trim_start_matches('/') {
                "SHA256SUMS" => {
                    let other = "0".repeat(64);
                    Said::text(
                        200,
                        format!(
                            "{other}  other-{0}\n{hash}  {0}\n{other}  aihawk-windows-x64.exe\n",
                            name()
                        ),
                    )
                }
                path if path == format!("{}.gz", name()) => {
                    let packed = packed(program);
                    let size = if *is_whole { packed.len() } else { packed.len() / 2 };
                    Said::text(200, &packed[..size])
                }
                _ => Said::text(404, "Not Found"),
            }
        });
        let release = Self {
            computer: Computer::new(),
            from,
            out,
        };
        release.brings("one", true);
        release
    }

    fn brings(&self, name: &str, is_whole: bool) {
        let program = format!("#!/bin/sh\necho \"{name}, $AIHAWK_COMMAND:\"\nprintf '<%s>\\n' \"$@\"\ncat\nexit 4\n");
        *self.out.lock().unwrap() = (program, is_whole, Vec::new());
    }

    fn command(&self, program: &str, words: &[&str]) -> Command {
        assert_eq!(RUN.matches(FROM).count(), 1);
        fs::write(self.computer.path("run.sh"), RUN.replace(FROM, &self.from)).unwrap();
        let mut command = self.computer.at_home(program, words);
        command.env("PATH", "/usr/bin:/bin");
        command
    }

    /// The script run as a file, with this on its input.
    fn run(&self, words: &[&str], input: &str) -> Ended {
        let mut command = self.command("/bin/sh", &[&["run.sh"], words].concat());
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut script = command.spawn().unwrap();
        script.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        ended(script.wait_with_output().unwrap())
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.out.lock().unwrap().2)
    }
}

fn ended(output: Output) -> Ended {
    Ended {
        exit: output.status.code().unwrap(),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

/// What the program says when it is started right.
fn said(name: &str, rest: &str) -> String {
    format!("{name}, ~/.aihawk/bin/aihawk:\n{rest}")
}

#[test]
fn the_program_is_fetched_once_and_again_only_when_there_is_a_newer_one() {
    let release = Release::new();
    let packed = format!("/{}.gz", name());
    // The words, the input and the exit are the program's, and only what it prints is on its output.
    let first = release.run(&["jobs", "Backend Engineer", "", "--json"], "typed");
    first.is(
        4,
        &said("one", "<jobs>\n<Backend Engineer>\n<>\n<--json>\ntyped"),
        GETTING,
    );
    assert_eq!(release.asked(), ["/SHA256SUMS", &packed]);
    release.run(&["web"], "").is(4, &said("one", "<web>\n"), "");
    assert_eq!(release.asked(), ["/SHA256SUMS"]);
    release.brings("two", true);
    release.run(&["web"], "").is(4, &said("two", "<web>\n"), GETTING);
    // Nothing is left behind but the program.
    let files: Vec<_> = fs::read_dir(release.computer.file("bin"))
        .unwrap()
        .map(|file| file.unwrap().file_name())
        .collect();
    assert_eq!(files, ["aihawk"]);
}

#[test]
fn a_broken_download_and_a_lost_connection_leave_the_program_that_is_there() {
    let mut release = Release::new();
    release.brings("one", false);
    let none = release.run(&["web"], "");
    assert!(
        none.exit == 1 && none.out.is_empty() && none.err.ends_with(&format!("{BROKEN}{NONE}")),
        "{none:?}"
    );
    release.brings("one", true);
    release.run(&["web"], "").is(4, &said("one", "<web>\n"), GETTING);
    release.brings("two", false);
    let broken = release.run(&["web"], "");
    assert!(
        broken.out == said("one", "<web>\n") && broken.err.ends_with(BROKEN),
        "{broken:?}"
    );
    release.from = "http://127.0.0.1:9".into();
    let offline = release.run(&["web"], "");
    assert!(
        offline.exit == 4 && offline.out == said("one", "<web>\n") && offline.err.ends_with(OFFLINE),
        "{offline:?}"
    );
    fs::remove_dir_all(release.computer.file("bin")).unwrap();
    let none = release.run(&["web"], "");
    assert!(
        none.exit == 1 && none.out.is_empty() && none.err.ends_with(&format!("{OFFLINE}{NONE}")),
        "{none:?}"
    );
}

/// Fetched and run in one go, as the website says to.
#[cfg(target_os = "linux")]
const IN_ONE_GO: [&str; 2] = ["-c", "cat run.sh | sh -s -- link chatgpt"];

#[test]
fn fetched_and_run_in_one_go_without_a_terminal_the_program_has_no_input() {
    let release = Release::new();
    // A session of its own has no terminal.
    let command = ["-c", "exec setsid -w sh -c 'cat run.sh | sh -s -- link chatgpt'"];
    if cfg!(target_os = "linux") {
        let output = release
            .command("/bin/sh", &command)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        ended(output).is(4, &said("one", "<link>\n<chatgpt>\n"), GETTING);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn fetched_and_run_in_one_go_the_program_gets_the_terminal_and_what_it_says_to_type_works() {
    use crate::computer::terminal::Terminal;
    let release = Release::new();
    let mut terminal = Terminal::open(&release.command("/bin/sh", &IN_ONE_GO), 100, false);
    terminal.sees(&said("one", "<link>\n<chatgpt>\n"));
    terminal.types("typed\n\x04");
    let ended = terminal.ends();
    assert!(ended.exit == 4 && ended.err.ends_with("typed\ntyped\n"), "{ended:?}");
    let told = "~/.aihawk/bin/aihawk login";
    let output = release
        .command("/bin/sh", &["-c", told])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.stdout.ends_with(b"<login>\n"));
}

#[test]
fn every_program_that_a_script_asks_for_is_in_the_release() {
    let release = include_str!("../../../../.github/workflows/release.yml");
    let names: Vec<&str> = release
        .lines()
        .filter_map(|line| line.split_once("- { name: ")?.1.split(',').next())
        .collect();
    assert_eq!(names.len(), 6);
    assert!(names.contains(&name()) && RUN.contains(r#"NAME="aihawk-$SYSTEM-$CHIP""#));
    for (system, script) in [
        ("linux", RUN),
        ("macos", RUN),
        ("windows", include_str!("../../../../run.ps1")),
    ] {
        for chip in ["x64", "arm64"] {
            let is_ours = |name: &&&str| name.starts_with(&format!("aihawk-{system}-{chip}"));
            assert_eq!(names.iter().filter(is_ours).count(), 1, "{system} {chip}");
            assert!(script.contains(system) && script.contains(chip) && script.contains(FROM));
        }
    }
}
