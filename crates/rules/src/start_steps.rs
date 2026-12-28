//! What someone new sets up once, step by step. Each can be left, and gone back to.

use crate::countries::country_name;
use contract::Profile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    Resume,
    Details,
    Background,
    Search,
}

impl Step {
    pub const ALL: [Self; 4] = [Self::Resume, Self::Details, Self::Background, Self::Search];

    /// Its name in the address.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Resume => "resume",
            Self::Details => "details",
            Self::Background => "background",
            Self::Search => "search",
        }
    }

    pub fn is_done(self, profile: &Profile) -> bool {
        match self {
            Self::Resume => profile.ready.resume,
            Self::Details => profile.ready.details,
            Self::Background => profile.ready.resume && !profile.ready.to_check,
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
            Self::Background => "Checked".into(),
            Self::Search => profile.search.titles.join(", "),
        }
    }

    /// Where it goes on among `steps` once this one is done. What to look for comes last, also when the resume has said it,
    /// because that is only a guess. None after it: then come the jobs.
    pub fn next(self, profile: &Profile, steps: &[Self]) -> Option<Self> {
        let is_open = |step: &Self| *step != self && (*step == Self::Search || !step.is_done(profile));
        steps.iter().copied().find(is_open).filter(|_| self != Self::Search)
    }
}

/// The steps for someone who sets things up. On the way to one job they have found what they look for, so it is only what
/// an application needs and is not there yet.
pub fn steps(profile: &Profile, to_a_job: bool) -> Vec<Step> {
    let is_asked = |step: &Step| !to_a_job || (*step != Step::Search && !step.is_done(profile));
    Step::ALL.into_iter().filter(is_asked).collect()
}

/// The one of these steps to show: the one that was asked for, or the first that is still open. None when nothing is.
pub fn current_step(profile: &Profile, steps: &[Step], asked: Option<&str>) -> Option<Step> {
    let find = |is_it: &dyn Fn(&Step) -> bool| steps.iter().copied().find(is_it);
    find(&|step| Some(step.as_str()) == asked).or_else(|| find(&|step| !step.is_done(profile)))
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
                to_check: false,
            },
        };
        profile.search.titles = titles.iter().map(|title| (*title).to_owned()).collect();
        profile
    }

    #[test]
    fn setting_up_goes_on_at_the_first_thing_missing_or_at_the_one_asked_for() {
        let current = |profile: &Profile, asked| current_step(profile, &steps(profile, false), asked);
        let half = profile(true, false, &["Baker"]);
        assert_eq!(current(&half, None), Some(Step::Details));
        assert_eq!(current(&half, Some("resume")), Some(Step::Resume));
        assert_eq!(current(&half, Some("payment")), Some(Step::Details));
        assert_eq!(current(&profile(true, true, &[]), None), Some(Step::Search));
        let done = profile(true, true, &["Baker"]);
        assert_eq!(current(&done, None), None);
        assert_eq!(current(&done, Some("search")), Some(Step::Search));
    }

    #[test]
    fn on_the_way_to_a_job_one_is_asked_only_for_what_is_missing() {
        let new = profile(false, false, &[]);
        let asked = steps(&new, true);
        assert_eq!(asked, [Step::Resume, Step::Details, Step::Background]);
        assert_eq!(current_step(&new, &asked, None), Some(Step::Resume));
        let half = profile(true, false, &[]);
        assert_eq!(steps(&half, true), [Step::Details]);
        assert_eq!(Step::Resume.next(&half, &asked), Some(Step::Details));
        let mut ready = profile(true, true, &[]);
        ready.ready.to_check = true;
        assert_eq!(
            steps(&ready, true),
            [Step::Background],
            "who was here before it was asked"
        );
        assert_eq!(Step::Details.next(&ready, &asked), Some(Step::Background));
        ready.ready.to_check = false;
        assert_eq!(Step::Details.next(&ready, &asked), None, "then comes the job");
        assert_eq!(steps(&ready, true), []);
        assert_eq!(current_step(&ready, &[], Some("search")), None);
    }

    #[test]
    fn a_step_leads_to_what_applying_still_needs_and_then_to_what_one_looks_for() {
        let next = |step: Step, resume, details| step.next(&profile(resume, details, &["Baker"]), &Step::ALL);
        assert_eq!(next(Step::Resume, true, false), Some(Step::Details));
        assert_eq!(next(Step::Details, false, true), Some(Step::Resume));
        // The titles of the resume are a guess, so they are shown once.
        assert_eq!(next(Step::Details, true, true), Some(Step::Search));
        assert_eq!(next(Step::Resume, true, true), Some(Step::Search));
        assert_eq!(next(Step::Search, true, true), None);
        assert_eq!(next(Step::Search, true, false), None);
    }

    #[test]
    fn a_step_that_is_done_says_what_was_given() {
        let mut profile = profile(true, true, &["Baker", "Cook"]);
        profile.details.country = "DE".into();
        let said = |profile: &Profile| Step::ALL.map(|step| step.summary(profile));
        assert_eq!(said(&profile), ["ada.pdf", "Germany", "Checked", "Baker, Cook"]);
        profile.details.city = Some("Berlin".into());
        assert_eq!(Step::Details.summary(&profile), "Berlin, Germany");
    }
}
