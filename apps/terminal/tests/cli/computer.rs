//! A computer with AIHawk on it: the program itself is run, as a person or a script runs it, with a folder, a site, a
//! browser and a Claude Code of its own. Nothing it says leaves this computer.

use crate::site::{KEY, Site};
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// Nobody answers there: a test that reaches for the network finds nothing.
const NOWHERE: &str = "http://127.0.0.1:9";

pub struct Computer {
    folder: TempDir,
    pub site: Site,
}

#[derive(Debug)]
pub struct Ended {
    pub exit: i32,
    pub out: String,
    pub err: String,
}

impl Ended {
    fn of(output: Output) -> Self {
        let text = |bytes| String::from_utf8(bytes).unwrap().replace("\r\n", "\n");
        let ended = Self {
            exit: output.status.code().unwrap_or(-1),
            out: text(output.stdout),
            err: text(output.stderr),
        };
        assert!(
            !ended.out.contains(KEY) && !ended.err.contains(KEY),
            "the key was printed"
        );
        ended
    }

    /// The JSON on stdout, which must be all there is on it.
    #[track_caller]
    pub fn json(&self) -> Value {
        assert_eq!(self.exit, 0, "{self:?}");
        serde_json::from_str(&self.out).unwrap()
    }

    /// What a program reads of an error.
    #[track_caller]
    pub fn error(&self) -> Value {
        assert_ne!(self.exit, 0, "{self:?}");
        serde_json::from_str(&self.err).unwrap()
    }

    #[track_caller]
    pub fn is(&self, exit: i32, out: &str, err: &str) {
        assert_eq!((self.exit, self.out.as_str(), self.err.as_str()), (exit, out, err));
    }

    #[track_caller]
    pub fn says(&self, exit: i32, words: &str) {
        assert!(
            self.exit == exit && self.err.contains(words),
            "{exit}, {words}: {self:?}"
        );
    }
}

impl Computer {
    /// The person is signed in.
    pub fn new() -> Self {
        let computer = Self::of_nobody();
        computer.write("account", KEY);
        computer
    }

    pub fn of_nobody() -> Self {
        let computer = Self {
            folder: tempfile::tempdir().unwrap(),
            site: Site::new(),
        };
        fs::create_dir(computer.bin()).unwrap();
        let opened = computer.path("opened").display().to_string();
        computer.install("browser", &format!("echo \"$1\" >> '{opened}'"));
        computer
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn bin(&self) -> PathBuf {
        self.path("bin")
    }

    /// In AIHawk's own folder.
    pub fn file(&self, name: &str) -> PathBuf {
        self.path(".aihawk").join(name)
    }

    pub fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        let path = self.file(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.file(name)).ok()
    }

    /// A program of this computer, as a script.
    pub fn install(&self, name: &str, script: &str) {
        let path = self.bin().join(name);
        fs::write(&path, format!("#!/bin/sh\nPATH=/usr/bin:/bin\n{script}\n")).unwrap();
        #[cfg(unix)]
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }

    /// The addresses opened in the person's browser.
    pub fn opened(&self) -> Vec<String> {
        let opened = fs::read_to_string(self.path("opened")).unwrap_or_default();
        opened.lines().map(str::to_owned).collect()
    }

    /// The program with the environment of this computer and nothing of the one the tests run on.
    pub fn program(&self, words: &[&str]) -> Command {
        self.at_home(env!("CARGO_BIN_EXE_aihawk"), words)
    }

    pub fn at_home(&self, program: impl AsRef<Path>, words: &[&str]) -> Command {
        let mut command = Command::new(program.as_ref());
        command.args(words).env_clear().current_dir(self.folder.path());
        // Without it a program on Windows opens no connection at all.
        command.envs(std::env::var_os("SystemRoot").map(|folder| ("SystemRoot", folder)));
        command
            .env("HOME", self.folder.path())
            .env("USERPROFILE", self.folder.path());
        command.env("PATH", self.bin()).env("TMPDIR", self.folder.path());
        command.env("DISPLAY", ":0").env("BROWSER", self.bin().join("browser"));
        command.env("AIHAWK_API", &self.site.base).env("HTTPS_PROXY", NOWHERE);
        command
    }

    /// As a script does: with no terminal.
    pub fn run(&self, words: &[&str]) -> Ended {
        self.run_with(words, &[])
    }

    pub fn run_with(&self, words: &[&str], environment: &[(&str, &str)]) -> Ended {
        let mut command = self.program(words);
        command.envs(environment.iter().copied()).stdin(Stdio::null());
        Ended::of(command.output().unwrap())
    }

    /// A program that goes on until it is told to end.
    pub fn start(&self, words: &[&str]) -> Started {
        self.start_with(words, &[])
    }

    pub fn start_with(&self, words: &[&str], environment: &[(&str, &str)]) -> Started {
        let mut command = self.program(words);
        command.envs(environment.iter().copied());
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Started(Some(command.spawn().unwrap()))
    }
}

/// Killed when a test ends before it does.
pub struct Started(Option<Child>);

impl Started {
    pub fn id(&self) -> u32 {
        self.0.as_ref().unwrap().id()
    }

    pub fn ends(mut self) -> Ended {
        let mut program = self.0.take().unwrap();
        wait_until("the program ends", || program.try_wait().unwrap().is_some());
        Ended::of(program.wait_with_output().unwrap())
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        if let Some(program) = &mut self.0 {
            let _ = program.kill();
            let _ = program.wait();
        }
    }
}

#[track_caller]
pub fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !is_so() {
        assert!(Instant::now() < until, "waited in vain until {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A real terminal, with a person at it.
#[cfg(target_os = "linux")]
pub mod terminal {
    use super::{Computer, Ended, Read};
    use rustix::io::ioctl_fionbio;
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    use rustix::termios::{Winsize, tcsetwinsize};
    use std::fs::File;
    use std::io::Write;
    use std::process::{Child, Command, Stdio};
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    pub const CTRL_C: &str = "\x03";

    pub struct Terminal {
        /// The person's side of it.
        screen: File,
        program: Child,
        pub said: String,
    }

    impl Computer {
        /// Run by a person, with everything it prints on their screen.
        pub fn at_a_terminal(&self, words: &[&str]) -> Terminal {
            Terminal::open(&self.program(words), 100, false)
        }

        /// Run by a person who answers each question, with the output going to a file.
        #[track_caller]
        pub fn answered(&self, words: &[&str], answers: &[(&str, &str)]) -> Ended {
            let mut terminal = Terminal::open(&self.program(words), 100, true);
            for (question, answer) in answers {
                terminal.sees(question);
                terminal.types(&format!("{answer}\n"));
            }
            terminal.ends()
        }
    }

    impl Terminal {
        pub fn open(command: &Command, width: u16, has_its_output_elsewhere: bool) -> Self {
            let screen = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC).unwrap();
            grantpt(&screen).unwrap();
            unlockpt(&screen).unwrap();
            ioctl_fionbio(&screen, true).unwrap();
            let size = Winsize {
                ws_row: 40,
                ws_col: width,
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            tcsetwinsize(&screen, size).unwrap();
            let name = ptsname(&screen, Vec::new()).unwrap();
            let theirs = File::options()
                .read(true)
                .write(true)
                .open(name.to_str().unwrap())
                .unwrap();
            // The terminal becomes the program's own, so that Ctrl+C reaches it.
            let mut inside = Command::new("/usr/bin/setsid");
            inside
                .arg("--ctty")
                .arg(command.get_program())
                .args(command.get_args())
                .env_clear();
            inside.envs(command.get_envs().filter_map(|(name, value)| Some((name, value?))));
            inside
                .env("TERM", "xterm")
                .current_dir(command.get_current_dir().unwrap());
            inside
                .stdin(theirs.try_clone().unwrap())
                .stderr(theirs.try_clone().unwrap());
            inside.stdout(if has_its_output_elsewhere {
                Stdio::piped()
            } else {
                theirs.into()
            });
            Self {
                screen: screen.into(),
                program: inside.spawn().unwrap(),
                said: String::new(),
            }
        }

        fn look(&mut self) {
            let mut some = [0; 4096];
            while let Ok(size @ 1..) = self.screen.read(&mut some) {
                self.said += &String::from_utf8_lossy(&some[..size]).replace("\r\n", "\n");
            }
        }

        #[track_caller]
        fn looks_until(&mut self, what: &str, is_so: impl Fn(&mut Self) -> bool) {
            let until = Instant::now() + Duration::from_secs(30);
            while !is_so(self) {
                assert!(
                    Instant::now() < until,
                    "waited in vain until {what}, on the screen: {}",
                    self.said
                );
                sleep(Duration::from_millis(20));
                self.look();
            }
        }

        #[track_caller]
        pub fn sees(&mut self, words: &str) {
            self.looks_until(words, |terminal| terminal.said.contains(words));
        }

        pub fn types(&mut self, text: &str) {
            // No person is quicker than the program begins to listen.
            sleep(Duration::from_millis(100));
            self.screen.write_all(text.as_bytes()).unwrap();
        }

        #[track_caller]
        pub fn ends(mut self) -> Ended {
            self.looks_until("it ends", |terminal| terminal.program.try_wait().unwrap().is_some());
            self.look();
            let mut out = String::new();
            if let Some(output) = &mut self.program.stdout {
                output.read_to_string(&mut out).unwrap();
            }
            Ended {
                exit: self.program.wait().unwrap().code().unwrap_or(-1),
                out,
                err: std::mem::take(&mut self.said),
            }
        }

        /// The window is closed while the program runs. The system tells it so, and it ends with this.
        pub fn closes(mut self) -> i32 {
            self.screen = File::open("/dev/null").unwrap();
            self.looks_until("it ends", |terminal| terminal.program.try_wait().unwrap().is_some());
            self.program.wait().unwrap().code().unwrap_or(-1)
        }
    }

    impl Drop for Terminal {
        fn drop(&mut self) {
            let _ = self.program.kill();
            let _ = self.program.wait();
        }
    }
}
