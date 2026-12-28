//! What the pages ask of the person's own AI, apart from how it looks.

use contract::{
    AiPlan, AiProviderId, AiStatus, AiTaskInput, AiTaskKind, DeviceKey, Job, ListingId, Offered, PlanState,
};

/// What one press asks for. Every job counts toward the person's plan, so there is no button for all of them.
const MOST: usize = 20;
/// The contract's.
const IN_ONE_TASK: usize = 10;

pub const fn plan_name(plan: AiPlan) -> &'static str {
    match plan {
        AiPlan::Chatgpt => "ChatGPT",
        AiPlan::Claude => "Claude",
    }
}

/// "Your ChatGPT plan".
pub const fn name_of(provider: AiProviderId) -> &'static str {
    match provider {
        AiProviderId::ChatgptPlan => "Your ChatGPT plan",
        AiProviderId::ClaudePlan => "Your Claude plan",
    }
}

pub const fn is_offered(plan: AiPlan, offered: &Offered) -> bool {
    match plan {
        AiPlan::Chatgpt => offered.chatgpt,
        AiPlan::Claude => offered.claude,
    }
}

/// "ChatGPT", "Claude", or "ChatGPT or Claude": the plans this site takes work from.
pub fn offered_words(offered: &Offered) -> String {
    let plans = AiPlan::ALL.iter().filter(|plan| is_offered(**plan, offered));
    plans.map(|plan| plan_name(*plan)).collect::<Vec<_>>().join(" or ")
}

/// Whether each plan has a computer that can take work now. Only then does the one linked last decide which plan works.
pub fn both_plans_work(status: &AiStatus) -> bool {
    let works = |plan: AiPlan| {
        let mut computers = status.computers.iter().filter(|computer| computer.plan == plan);
        is_offered(plan, &status.offered) && computers.any(|one| one.online && one.state == PlanState::Ready)
    };
    AiPlan::ALL.iter().copied().all(works)
}

/// The first jobs of a list that have no score, without those that were applied to.
pub fn to_score(jobs: &[Job]) -> Vec<ListingId> {
    let open = jobs
        .iter()
        .filter(|job| job.score.is_none() && job.application.is_none());
    open.take(MOST).map(|job| job.listing_id.clone()).collect()
}

pub fn score_tasks(listings: &[ListingId]) -> impl Iterator<Item = AiTaskInput> {
    listings.chunks(IN_ONE_TASK).map(|part| AiTaskInput::ScoreJobs {
        listing_ids: part.to_vec(),
    })
}

/// The page that says how a task goes. None for a resume: that stands with its job, and another one may be open.
pub fn place_of(asked: &AiTaskInput) -> Option<String> {
    match asked {
        AiTaskInput::ScoreJobs { .. } => Some("/jobs".into()),
        AiTaskInput::TailorResume { .. } => None,
        AiTaskInput::DraftAnswers { application_id } => Some(format!("/applications/{application_id}/review")),
    }
}

/// What the person hears when it is done.
pub const fn done_words(kind: AiTaskKind) -> &'static str {
    match kind {
        AiTaskKind::ScoreJobs => "Your AI has scored the jobs.",
        AiTaskKind::TailorResume => "Your AI has made a resume for the job. It goes along only once you approve it.",
        AiTaskKind::DraftAnswers => "Your AI has proposed answers. They wait beside the questions.",
    }
}

/// Apps the person let in, by the name each gave itself: "Claude", from "Claude (MCP)".
pub fn apps_in(keys: &[DeviceKey]) -> impl Iterator<Item = (&DeviceKey, &str)> {
    keys.iter().filter_map(|key| {
        let name = key.device.strip_suffix(" (MCP)").filter(|name| !name.is_empty())?;
        Some((key, name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{Computer, Time};
    use serde_json::json;

    fn job(id: &str, score: bool, applied: bool) -> Job {
        serde_json::from_value(json!({
            "listingId": id, "title": "", "company": "", "logo": null, "locations": [], "workplace": null,
            "employment": null, "salary": null, "postedAt": null, "url": "",
            "application": applied.then(|| json!({ "applicationId": "app_1", "status": "sent" })),
            "score": score.then(|| json!({ "value": 4, "reason": "Fits." })),
        }))
        .unwrap()
    }

    fn ids(count: usize) -> Vec<ListingId> {
        (0..count).map(|at| format!("lst_{at}").into()).collect()
    }

    #[test]
    fn one_press_scores_the_first_twenty_jobs_that_have_no_score_and_were_not_applied_to() {
        let mut jobs = vec![job("scored", true, false), job("applied", false, true)];
        jobs.extend(ids(30).iter().map(|id| job(id.as_str(), false, false)));
        assert_eq!(to_score(&jobs), ids(20));
        assert!(to_score(&[]).is_empty());
    }

    #[test]
    fn many_jobs_are_split_into_tasks_the_server_takes_and_none_is_lost() {
        let mut found = vec![];
        for task in score_tasks(&ids(23)) {
            assert!(contract::read::<AiTaskInput>(json!(task)).is_ok());
            let AiTaskInput::ScoreJobs { listing_ids } = task else {
                panic!("a task of another kind")
            };
            found.extend(listing_ids);
        }
        assert_eq!(found, ids(23));
        assert_eq!(score_tasks(&[]).count(), 0);
    }

    #[test]
    fn what_went_wrong_is_told_everywhere_but_on_the_page_that_says_it_already() {
        let score = AiTaskInput::ScoreJobs { listing_ids: ids(1) };
        let draft = AiTaskInput::DraftAnswers {
            application_id: "app_1".into(),
        };
        let tailor = AiTaskInput::TailorResume {
            listing_id: "lst_1".into(),
        };
        let places = [score, draft, tailor].map(|asked| place_of(&asked));
        assert_eq!(
            places,
            [Some("/jobs".into()), Some("/applications/app_1/review".into()), None]
        );
    }

    #[test]
    fn of_the_signed_in_devices_those_that_are_apps_go_by_the_name_they_gave_themselves() {
        let keys = [
            "Claude (MCP)",
            "Chrome on Linux",
            "My (own) app (MCP)",
            "(MCP)",
            " (MCP)",
        ]
        .map(|device| DeviceKey {
            key_id: device.into(),
            device: device.into(),
            created_at: Time::new(""),
            last_used_at: None,
            current: false,
        });
        let names: Vec<_> = apps_in(&keys).map(|(_, name)| name).collect();
        assert_eq!(names, ["Claude", "My (own) app"]);
    }

    #[test]
    fn what_is_done_says_what_is_left_to_the_person() {
        let words = AiTaskKind::ALL.iter().map(|kind| done_words(*kind));
        let words: Vec<_> = words.collect();
        assert!(words.iter().all(|words| words.starts_with("Your AI has ")));
        assert!(done_words(AiTaskKind::TailorResume).ends_with("only once you approve it."));
        assert!(done_words(AiTaskKind::DraftAnswers).ends_with("beside the questions."));
    }

    #[test]
    fn the_plans_go_by_their_own_names_in_plain_words() {
        for (plan, provider) in AiPlan::ALL.iter().zip(AiProviderId::ALL) {
            assert_eq!(name_of(*provider), format!("Your {} plan", plan_name(*plan)));
        }
        let said = [(true, true), (false, true), (false, false)]
            .map(|(chatgpt, claude)| offered_words(&Offered { chatgpt, claude }));
        assert_eq!(said, ["ChatGPT or Claude", "Claude", ""]);
    }

    #[test]
    fn the_computer_linked_last_is_said_to_decide_only_when_a_computer_on_each_plan_could_do_the_work() {
        let computer = |plan: AiPlan, online, state| Computer {
            computer_id: plan.as_str().into(),
            name: plan.as_str().into(),
            online,
            last_seen_at: None,
            plan,
            state,
        };
        let work = |claude: Option<Computer>, offered_claude| {
            let chatgpt = computer(AiPlan::Chatgpt, true, PlanState::Ready);
            let computers = claude.into_iter().chain([chatgpt]).collect();
            let offered = Offered {
                chatgpt: true,
                claude: offered_claude,
            };
            both_plans_work(&AiStatus {
                active: None,
                computers,
                offered,
            })
        };
        let claude = |online, state| Some(computer(AiPlan::Claude, online, state));
        assert!(work(claude(true, PlanState::Ready), true));
        // There is none on the other plan, or it is closed, at its limit, signed out, or its plan is switched off.
        assert!(!work(None, true));
        assert!(!work(claude(false, PlanState::Ready), true));
        assert!(!work(claude(true, PlanState::Limit), true));
        assert!(!work(claude(true, PlanState::SignedOut), true));
        assert!(!work(claude(true, PlanState::Ready), false));
    }
}
