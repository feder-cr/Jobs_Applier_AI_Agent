//! A program that goes on, such as the link, until it is told to end.

use crate::computer::{Computer, Ended};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

impl Computer {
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
