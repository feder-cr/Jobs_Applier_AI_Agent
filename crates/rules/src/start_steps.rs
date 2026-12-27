//! What someone new sets up once, step by step.

use contract::{Profile, Ready};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    Resume,
    Details,
}

impl Step {
    pub const ALL: [Self; 2] = [Self::Resume, Self::Details];

    /// Its name in the address.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Resume => "resume",
            Self::Details => "details",
        }
    }

    pub const fn is_done(self, ready: &Ready) -> bool {
        match self {
            Self::Resume => ready.resume,
            Self::Details => ready.details,
        }
    }

    /// What the person gave for it, in one line.
    pub fn summary(self, profile: &Profile) -> String {
        let details = &profile.details;
        match self {
            Self::Resume => profile
                .resume
                .as_ref()
                .map(|resume| resume.file_name.clone())
                .unwrap_or_default(),
            Self::Details => format!("{} {}, {}", details.first_name, details.last_name, details.phone),
        }
    }
}

/// The step to show: the one that was asked for, or the first that is still open. None when nothing is.
pub fn current_step(ready: &Ready, asked: Option<&str>) -> Option<Step> {
    let asked = Step::ALL.into_iter().find(|step| Some(step.as_str()) == asked);
    asked.or_else(|| Step::ALL.into_iter().find(|step| !step.is_done(ready)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_up_goes_on_at_the_first_thing_missing_or_at_the_one_asked_for() {
        let ready = |resume, details| Ready {
            resume,
            details,
            missing: vec![],
        };
        assert_eq!(current_step(&ready(true, false), None), Some(Step::Details));
        assert_eq!(current_step(&ready(true, false), Some("resume")), Some(Step::Resume));
        assert_eq!(current_step(&ready(true, false), Some("payment")), Some(Step::Details));
        assert_eq!(current_step(&ready(true, true), None), None);
    }
}
