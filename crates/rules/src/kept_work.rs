//! What the person's own AI is doing, kept in their browser, so that a page or a tab opened later still follows it.
//!
//! Both take what is kept now, which another tab may have added to, and know nothing of where that is.

use contract::{AiTaskInput, AiTaskState, TaskId};
use serde::{Deserialize, Serialize};

/// The name it is kept under.
pub const PLACE: &str = "aihawk-ai";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiWork {
    pub task_id: TaskId,
    pub state: AiTaskState,
    pub message: Option<String>,
    pub asked: AiTaskInput,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    /// The sign-in it belongs to: the next person at this browser is not told what the last one asked for.
    who: String,
    work: Vec<AiWork>,
}

/// The work of `who`. None of it when nothing is there, or something another version wrote.
pub fn kept_work(kept: Option<&str>, who: &str) -> Vec<AiWork> {
    let read = kept.and_then(|kept| serde_json::from_str::<Kept>(kept).ok());
    read.filter(|read| read.who == who)
        .map(|read| read.work)
        .unwrap_or_default()
}

/// What to keep after a change of it.
pub fn changed_work(kept: Option<&str>, who: &str, change: impl FnOnce(&mut Vec<AiWork>)) -> String {
    let mut work = kept_work(kept, who);
    change(&mut work);
    serde_json::to_string(&Kept { who: who.into(), work }).expect("plain data is always JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(task: &str) -> AiWork {
        let asked = AiTaskInput::ScoreJobs {
            listing_ids: vec!["lst_1".into()],
        };
        AiWork {
            task_id: task.into(),
            state: AiTaskState::Working,
            message: None,
            asked,
        }
    }

    #[test]
    fn two_tabs_add_to_what_is_kept_and_take_away_from_it_and_neither_loses_what_the_other_has() {
        let first = changed_work(None, "key_1", |work| work.push(one("first tab")));
        let both = changed_work(Some(&first), "key_1", |work| work.push(one("second tab")));
        assert_eq!(kept_work(Some(&both), "key_1"), [one("first tab"), one("second tab")]);
        let less = changed_work(Some(&both), "key_1", |work| {
            work.retain(|one| one.task_id.as_str() != "first tab")
        });
        assert_eq!(kept_work(Some(&less), "key_1"), [one("second tab")]);
    }

    #[test]
    fn the_next_person_at_this_browser_does_not_see_what_the_last_one_asked_for() {
        let kept = changed_work(None, "key_1", |work| work.push(one("a")));
        assert_eq!(kept_work(Some(&kept), "key_2"), []);
        let next = changed_work(Some(&kept), "key_2", |work| work.push(one("b")));
        assert_eq!(kept_work(Some(&next), "key_2"), [one("b")]);
    }

    #[test]
    fn a_browser_that_keeps_nothing_or_something_else_is_no_reason_for_the_page_not_to_open() {
        let unfinished = r#"{"who":"key_1","work":[{"taskId":"a","state":"working"}]}"#;
        for other in [None, Some(""), Some("{oops"), Some("[1,null]"), Some(unfinished)] {
            assert_eq!(kept_work(other, "key_1"), []);
        }
    }

    #[test]
    fn what_the_site_kept_before_is_read_on() {
        let kept = r#"{"who":"key_1","work":[{"taskId":"a","state":"working","message":null,"asked":{"kind":"score_jobs","listingIds":["lst_1"]}}]}"#;
        assert_eq!(kept_work(Some(kept), "key_1"), [one("a")]);
        assert_eq!(changed_work(Some(kept), "key_1", |_| {}), kept);
    }
}
