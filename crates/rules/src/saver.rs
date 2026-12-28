//! Saves what someone writes: one save waits for the other, and one that got no answer is tried again.
//!
//! The saver decides, and whoever holds it does the work, because a page, a phone and a test each have their own way to
//! send, to wait and to go on after a page was left:
//!
//! ```text
//! let mut now = saver.flush();                  // when the person stops writing, leaves, or goes on
//! while let Some(text) = now {
//!     now = match saver.answered(save(text).await) {
//!         Next::Save(text) => Some(text),
//!         Next::Rest { again } => { /* after `again`, flush once more */ None }
//!     };
//! }
//! ```

use crate::answer::passes;
use contract::Reply;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);

/// What the page says about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Saved {
    /// Nothing was written yet.
    #[default]
    Quiet,
    Saving,
    Saved,
    /// Why, and what happens next.
    NotSaved(String),
}

impl Saved {
    pub fn words(&self) -> &'static str {
        match self {
            Self::Quiet => "",
            Self::Saving => "Saving",
            Self::Saved => "Saved",
            Self::NotSaved(_) => "Not saved",
        }
    }
}

/// What to do once a save was answered.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Newer words wait already.
    Save(String),
    /// Nothing is on its way any more. `again` says when to flush once more, after a trouble that passes by itself.
    Rest { again: Option<Duration> },
}

#[derive(Debug, Clone)]
pub struct Saver {
    /// All of what the person wrote, as one text.
    written: String,
    kept: String,
    /// What is on its way.
    flying: Option<String>,
    /// Somebody asked for a save while another was on its way.
    wanted: bool,
    /// Off, nothing is saved.
    on: bool,
    says: Saved,
}

impl Saver {
    /// `written` is what the server has.
    pub fn new(written: String) -> Self {
        Self {
            kept: written.clone(),
            written,
            flying: None,
            wanted: false,
            on: true,
            says: Saved::Quiet,
        }
    }

    pub fn write(&mut self, written: String) {
        self.written = written;
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
    }

    pub fn says(&self) -> &Saved {
        &self.says
    }

    /// Everything is saved, and nothing is on its way.
    pub fn is_done(&self) -> bool {
        self.flying.is_none() && self.is_kept()
    }

    fn is_kept(&self) -> bool {
        !self.on || self.kept == self.written
    }

    /// Saves now what has not been saved yet: what to send, or None when there is nothing or one is on its way already.
    /// That one is then followed by the newer words. To call it once too often does no harm.
    pub fn flush(&mut self) -> Option<String> {
        if self.is_done() {
            return None;
        }
        self.wanted = true;
        if self.flying.is_some() {
            return None;
        }
        self.next()
    }

    pub fn answered(&mut self, answer: Reply<()>) -> Next {
        let sent = self.flying.take();
        match answer {
            Ok(()) => {
                self.kept = sent.unwrap_or_default();
                if let Some(text) = self.next() {
                    return Next::Save(text);
                }
                if self.is_kept() {
                    self.says = Saved::Saved;
                }
                Next::Rest { again: None }
            }
            Err(error) if passes(&error) => {
                self.says = Saved::NotSaved(format!("{error} We try again by ourselves."));
                Next::Rest { again: Some(WAIT) }
            }
            Err(error) => {
                self.says = Saved::NotSaved(error.message);
                Next::Rest { again: None }
            }
        }
    }

    fn next(&mut self) -> Option<String> {
        if !self.wanted || self.is_kept() {
            return None;
        }
        self.wanted = false;
        self.says = Saved::Saving;
        self.flying = Some(self.written.clone());
        self.flying.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::answer::no_answer;
    use contract::ApiError;

    const REST: Next = Next::Rest { again: None };

    #[test]
    fn one_save_waits_for_the_other_and_what_was_written_meanwhile_follows() {
        let mut saver = Saver::new("a".into());
        assert_eq!((saver.flush(), saver.is_done()), (None, true));
        saver.write("ab".into());
        assert_eq!(saver.flush().as_deref(), Some("ab"));
        saver.write("abc".into());
        assert_eq!((saver.flush(), saver.is_done()), (None, false));
        assert_eq!(saver.answered(Ok(())), Next::Save("abc".into()));
        assert_eq!(saver.says(), &Saved::Saving);
        assert_eq!(saver.answered(Ok(())), REST);
        assert_eq!((saver.says(), saver.is_done()), (&Saved::Saved, true));
    }

    #[test]
    fn every_state_but_the_first_has_words() {
        let states = [
            Saved::Quiet,
            Saved::Saving,
            Saved::Saved,
            Saved::NotSaved("Why.".into()),
        ];
        assert_eq!(states.map(|state| state.words()), ["", "Saving", "Saved", "Not saved"]);
    }

    #[test]
    fn nothing_is_called_saved_while_newer_words_wait() {
        let mut saver = Saver::new("a".into());
        saver.write("ab".into());
        assert_eq!(saver.flush().as_deref(), Some("ab"));
        saver.write("abc".into());
        assert_eq!(saver.answered(Ok(())), REST);
        assert_eq!((saver.says(), saver.is_done()), (&Saved::Saving, false));
    }

    #[test]
    fn a_save_without_an_answer_is_tried_again_and_a_refusal_is_said_in_its_own_words_and_not_repeated() {
        let mut saver = Saver::new("a".into());
        saver.write("ab".into());
        assert_eq!(saver.flush().as_deref(), Some("ab"));
        assert_eq!(saver.answered(Err(no_answer())), Next::Rest { again: Some(WAIT) });
        let why = "AIHawk did not answer. We try again by ourselves.";
        assert_eq!(saver.says(), &Saved::NotSaved(why.into()));
        assert_eq!(saver.flush().as_deref(), Some("ab"));
        let refused = ApiError::new(422, "resume_too_long", "Shorten it.");
        assert_eq!(saver.answered(Err(refused)), REST);
        assert_eq!(
            (saver.says(), saver.is_done()),
            (&Saved::NotSaved("Shorten it.".into()), false)
        );
    }

    #[test]
    fn nothing_is_saved_once_saving_is_off() {
        let mut saver = Saver::new("a".into());
        saver.write("ab".into());
        saver.set_on(false);
        assert_eq!((saver.flush(), saver.is_done()), (None, true));
    }
}
