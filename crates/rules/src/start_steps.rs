//! What someone new sets up once, step by step. Each can be left, and gone back to.

use crate::countries::country_name;
use contract::Profile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    Resume,
    Details,
    Search,
}

impl Step {
    pub const ALL: [Self; 3] = [Self::Resume, Self::Details, Self::Search];

    /// Its name in the address.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Resume => "resume",
            Self::Details => "details",
            Self::Search => "search",
        }
    }

    pub fn is_done(self, profile: &Profile) -> bool {
        match self {
            Self::Resume => profile.ready.resume,
            Self::Details => profile.ready.details,
            Self::Search => !profile.search.titles.is_empty(),
        }
    }

    /// What the person gave for it, in one line.
    pub fn summary(self, profile: &Profile) -> String {
        match self {
            Self::Resume => profile
                .resume
                .as_ref()
                .map(|resume| resume.file_name.clone())
                .unwrap_or_default(),
            Self::Details => {
                let details = &profile.details;
                let city = details.city.as_deref().filter(|city| !city.is_empty());
                let place = [city, country_name(&details.country)];
                place.into_iter().flatten().collect::<Vec<_>>().join(", ")
            }
            Self::Search => profile.search.titles.join(", "),
        }
    }

    /// Where it goes on once this one is done. What to look for comes last, also when the resume has said it, because that
    /// is only a guess. None after it: then come the jobs.
    pub fn next(self, profile: &Profile) -> Option<Self> {
        let open = |step: &Self| *step != self && !step.is_done(profile);
        let needed = [Self::Resume, Self::Details].into_iter().find(open);
        (self != Self::Search).then(|| needed.unwrap_or(Self::Search))
    }
}

/// The step to show: the one that was asked for, or the first that is still open. None when nothing is.
pub fn current_step(profile: &Profile, asked: Option<&str>) -> Option<Step> {
    let asked = Step::ALL.into_iter().find(|step| Some(step.as_str()) == asked);
    asked.or_else(|| Step::ALL.into_iter().find(|step| !step.is_done(profile)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::details::empty_details;
    use crate::search::empty_search;
    use contract::{Mail, Ready, ResumeFile, Time};

    fn profile(resume: bool, details: bool, titles: &[&str]) -> Profile {
        let mut profile = Profile {
            details: empty_details("ada@example.com"),
            resume: resume.then(|| ResumeFile {
                file_name: "ada.pdf".into(),
                bytes: 1,
                uploaded_at: Time::new(""),
            }),
            search: empty_search(),
            mail: Mail { address: None },
            ready: Ready {
                resume,
                details,
                missing: vec![],
            },
        };
        profile.search.titles = titles.iter().map(|title| (*title).to_owned()).collect();
        profile
    }

    #[test]
    fn setting_up_goes_on_at_the_first_thing_missing_or_at_the_one_asked_for() {
        let half = profile(true, false, &["Baker"]);
        assert_eq!(current_step(&half, None), Some(Step::Details));
        assert_eq!(current_step(&half, Some("resume")), Some(Step::Resume));
        assert_eq!(current_step(&half, Some("payment")), Some(Step::Details));
        assert_eq!(current_step(&profile(true, true, &[]), None), Some(Step::Search));
        let done = profile(true, true, &["Baker"]);
        assert_eq!(current_step(&done, None), None);
        assert_eq!(current_step(&done, Some("search")), Some(Step::Search));
    }

    #[test]
    fn a_step_leads_to_what_applying_still_needs_and_then_to_what_one_looks_for() {
        let said = &["Baker"];
        assert_eq!(Step::Resume.next(&profile(true, false, said)), Some(Step::Details));
        assert_eq!(Step::Details.next(&profile(false, true, said)), Some(Step::Resume));
        // The titles of the resume are a guess, so they are shown once.
        assert_eq!(Step::Details.next(&profile(true, true, said)), Some(Step::Search));
        assert_eq!(Step::Resume.next(&profile(true, true, said)), Some(Step::Search));
        assert_eq!(Step::Search.next(&profile(true, true, said)), None);
        assert_eq!(Step::Search.next(&profile(true, false, said)), None);
    }

    #[test]
    fn a_step_that_is_done_says_what_was_given() {
        let mut profile = profile(true, true, &["Baker", "Cook"]);
        profile.details.country = "DE".into();
        let said = |profile: &Profile| Step::ALL.map(|step| step.summary(profile));
        assert_eq!(said(&profile), ["ada.pdf", "Germany", "Baker, Cook"]);
        profile.details.city = Some("Berlin".into());
        assert_eq!(Step::Details.summary(&profile), "Berlin, Germany");
    }
}
