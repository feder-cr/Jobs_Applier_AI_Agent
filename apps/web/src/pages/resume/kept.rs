//! What was written and is not on the server yet, kept in the tab: a reload, a page that was left and a connection that is
//! gone lose none of it.
use contract::{ResumeChange, ResumeDocument, ResumeDraft, ResumeLook, Time};
use resume::{change_key, clean_document};
use rules::resume_form::with_value;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Where the draft is kept.
pub const DRAFT: &str = "aihawk-resume";

/// Where the choices about the version for a job are kept.
pub fn place_for(listing: &str) -> String {
    format!("{DRAFT}-for {listing}")
}

/// All of a draft that a person changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Written {
    pub document: ResumeDocument,
    pub look: ResumeLook,
    pub unsure: Vec<String>,
}

impl From<&ResumeDraft> for Written {
    fn from(draft: &ResumeDraft) -> Self {
        Self {
            document: draft.document.clone(),
            look: draft.look,
            unsure: draft.unsure.clone(),
        }
    }
}

impl Written {
    /// Whether that is what the server made of this. It keeps no blank at the end of a text.
    pub fn became(&self, saved: &ResumeDraft) -> bool {
        self.look == saved.look && clean_document(&self.document) == clean_document(&saved.document)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unsaved {
    /// Whose it is: the address they sign in with.
    pub who: String,
    /// The saved draft that it was written from.
    pub replaces: Option<Time>,
    pub written: Written,
    /// What was on its way to the server when this was kept. It may have arrived without anyone here hearing of it.
    pub on_its_way: Option<Written>,
}

/// What to go on with when the page opens: the words that are not saved, and the draft they take the place of. Where
/// another one was saved meanwhile, that is an older one, and the server asks before it takes them. None when nothing is
/// left to save, or it is somebody else's.
pub fn left_over(kept: Option<&str>, who: &str, saved: &ResumeDraft) -> Option<(Written, Option<Time>)> {
    let kept: Unsaved = serde_json::from_str(kept?).ok()?;
    if kept.who != who || (kept.written.became(saved) && kept.written.unsure == saved.unsure) {
        return None;
    }
    let is_ours = kept.on_its_way.is_some_and(|sent| sent.became(saved));
    let replaces = if is_ours {
        saved.updated_at.clone()
    } else {
        kept.replaces
    };
    Some((kept.written, replaces))
}

/// What a person changed about a version for one job and has not approved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choices {
    pub who: String,
    /// When the version was made: another one is read from its beginning.
    pub made: Time,
    /// Their own resume at that time. The names of changes mean something only against the same one.
    pub own: ResumeDocument,
    pub proposal: ResumeDocument,
    pub dropped: HashSet<String>,
    /// What came of it all.
    pub result: ResumeDocument,
}

/// The proposal and the dropped changes to go on with. When their own resume is another one by now, the words are what
/// they left, and nothing is unticked.
pub fn choices_left(
    kept: Option<&str>,
    who: &str,
    made: &Time,
    own: &ResumeDocument,
) -> Option<(ResumeDocument, HashSet<String>)> {
    let kept: Choices = serde_json::from_str(kept?).ok()?;
    if kept.who != who || kept.made != *made {
        return None;
    }
    Some(if kept.own == *own {
        (kept.proposal, kept.dropped)
    } else {
        (kept.result, HashSet::new())
    })
}

/// The proposal with the words that are still being written for its changes, as their places name them. What is unticked
/// stays as it was, and a field that was emptied says nothing.
pub fn with_words(
    proposal: &ResumeDocument,
    changes: &[ResumeChange],
    dropped: &HashSet<String>,
    words: &BTreeMap<String, String>,
) -> ResumeDocument {
    let taken = |change: &&ResumeChange| change.after.is_some() && !dropped.contains(&change_key(change));
    changes.iter().filter(taken).fold(proposal.clone(), |document, change| {
        match words.get(&change.path).map(|words| on_one_line(words)) {
            Some(words) if !words.is_empty() => with_value(&document, &change.path, &words),
            _ => document,
        }
    })
}

pub fn on_one_line(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use resume::changes_between;
    use resume::samples::{engineer, nurse};

    fn at(minute: u32) -> Time {
        Time::new(format!("2026-12-24T09:{minute:02}:00.000Z"))
    }

    fn draft(document: ResumeDocument, minute: u32) -> ResumeDraft {
        ResumeDraft {
            document,
            look: ResumeLook::default(),
            unsure: vec!["basics.label".into()],
            updated_at: Some(at(minute)),
        }
    }

    fn unsaved(change: impl FnOnce(&mut Unsaved)) -> String {
        let mut kept = Unsaved {
            who: "ada".into(),
            replaces: Some(at(1)),
            written: Written::from(&draft(nurse(), 1)),
            on_its_way: None,
        };
        kept.written.document.basics.name = "Ada".into();
        change(&mut kept);
        serde_json::to_string(&kept).unwrap()
    }

    #[test]
    fn words_still_being_written_count_unless_unticked_or_emptied() {
        let own = nurse();
        let mut proposal = own.clone();
        proposal.basics.label = Some("Head nurse".into());
        proposal.basics.summary = Some("Runs a ward.".into());
        let changes = changes_between(&own, &proposal);
        let written = |typed: &str| BTreeMap::from([("basics.label".to_owned(), typed.to_owned())]);
        let of = |dropped: &[&str], typed: &str| {
            let dropped = dropped.iter().map(|key| (*key).to_owned()).collect();
            with_words(&proposal, &changes, &dropped, &written(typed)).basics
        };
        assert_eq!(of(&[], " Senior\nnurse ").label.as_deref(), Some("Senior nurse"));
        assert_eq!(of(&[], " Senior nurse ").summary.as_deref(), Some("Runs a ward."));
        assert_eq!(of(&[], "  ").label.as_deref(), Some("Head nurse"));
        assert_eq!(
            of(&["+basics.label"], "Senior nurse").label.as_deref(),
            Some("Head nurse")
        );
    }

    fn found(kept: &str, saved: &ResumeDraft) -> Option<(String, Option<Time>)> {
        let left = left_over(Some(kept), "ada", saved);
        left.map(|(written, replaces)| (written.document.basics.name, replaces))
    }

    #[test]
    fn what_was_not_saved_is_there_again_and_says_what_it_was_written_from() {
        let now = draft(nurse(), 1);
        assert_eq!(found(&unsaved(|_| {}), &now), Some(("Ada".into(), Some(at(1)))));
        // Someone saved another one meanwhile. The server is told of the older one, and refuses to replace the newer.
        assert_eq!(
            found(&unsaved(|_| {}), &draft(engineer(), 5)),
            Some(("Ada".into(), Some(at(1))))
        );
    }

    #[test]
    fn a_save_whose_answer_never_came_is_known_as_our_own() {
        let now = draft(nurse(), 5);
        let mut sent = Written::from(&now);
        sent.document.work[0].position.push(' ');
        let kept = unsaved(|kept| kept.on_its_way = Some(sent));
        assert_eq!(found(&kept, &now), Some(("Ada".into(), Some(at(5)))));
    }

    #[test]
    fn nothing_is_brought_back_when_it_was_saved_or_is_somebody_elses() {
        let mut saved = draft(nurse(), 5);
        saved.document.basics.name = "Ada".into();
        assert_eq!(found(&unsaved(|_| {}), &saved), None);
        let now = draft(nurse(), 1);
        assert_eq!(found(&unsaved(|kept| kept.who = "bea".into()), &now), None);
        assert_eq!(found("{}", &now), None);
        assert_eq!(left_over(None, "ada", &now), None);
    }

    #[test]
    fn choices_about_a_version_are_for_that_version_and_that_resume() {
        let kept = Choices {
            who: "ada".into(),
            made: at(1),
            own: nurse(),
            proposal: engineer(),
            dropped: HashSet::from(["+basics.label".into()]),
            result: nurse(),
        };
        let text = serde_json::to_string(&kept).unwrap();
        let left = |who: &str, made: u32, own: &ResumeDocument| choices_left(Some(&text), who, &at(made), own);
        assert_eq!(left("ada", 1, &nurse()), Some((engineer(), kept.dropped.clone())));
        assert_eq!(left("ada", 1, &engineer()), Some((nurse(), HashSet::new())));
        assert_eq!(left("bea", 1, &nurse()), None);
        assert_eq!(left("ada", 2, &nurse()), None);
    }
}
