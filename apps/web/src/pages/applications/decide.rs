//! What a form decides without a screen: what an answer to the person's yes means, which question is next, what the foot
//! says, and which answers go on to another version of the form.
use contract::{ApiError, Application, ApplicationStatus, FieldId, Place, Review, ReviewField};
use rules::review_form::{Edits, edits_from, what_changed};
use rules::words::plural;
use std::slice::from_ref;
use ui::Saved;

/// What comes after the server's answer to a yes.
#[derive(Debug, PartialEq)]
pub enum AfterYes {
    Sent,
    /// The company asks something else now. Nothing was sent.
    ReadAgain,
    /// The company does not take some of the answers.
    Fix {
        words: String,
        problems: Vec<(FieldId, String)>,
    },
    /// Somebody may have decided on another device. If it still waits, these are the words.
    Look(String),
    /// It may have gone. Nothing can be pressed until that is known, and nothing is sent again.
    Check,
    Say(String),
}

/// The inner answer is the server's own. One around it that is no plain refusal says only that the answer got lost.
pub fn after_yes(answer: Result<Result<Application, ApiError>, ApiError>) -> AfterYes {
    let refusal = match answer {
        Ok(Ok(_)) => return AfterYes::Sent,
        Err(lost) if !(400..500).contains(&lost.status) => return AfterYes::Check,
        Ok(Err(refusal)) | Err(refusal) => refusal,
    };
    match refusal.code.as_str() {
        "form_changed" => AfterYes::ReadAgain,
        "fix_answers" => {
            let problems = refusal.extra.problems.into_iter();
            let in_the_form = problems.filter_map(|problem| match problem.at {
                Place::FieldId(id) => Some((id, problem.message)),
                Place::Path(_) => None,
            });
            AfterYes::Fix {
                problems: in_the_form.collect(),
                words: refusal.message,
            }
        }
        "already_deciding" | "not_waiting" => AfterYes::Look(refusal.message),
        "unknown_outcome" => AfterYes::Check,
        _ => AfterYes::Say(refusal.message),
    }
}

/// How long to wait before each look at what became of a yes without an answer, in seconds. After the last one that found
/// it still waiting, the person can press again.
pub const CHECKS: [u64; 4] = [2, 3, 5, 10];

/// What a look found.
#[derive(Debug, PartialEq)]
pub enum Found {
    /// It went.
    Sent,
    /// It ended another way, and its own page tells how.
    Other,
    /// It still waits for the person.
    Waits,
    /// Nobody answered, so nothing is known yet.
    Nothing,
}

pub fn found(status: Option<ApplicationStatus>) -> Found {
    match status {
        Some(ApplicationStatus::Sending | ApplicationStatus::Sent) => Found::Sent,
        Some(ApplicationStatus::NeedsReview) => Found::Waits,
        Some(_) => Found::Other,
        None => Found::Nothing,
    }
}

/// The next open question after where the person is, or the first. A `step` of -1 goes the other way. After the last
/// comes the first.
pub fn next_open(open: &[bool], here: Option<usize>, step: isize) -> Option<usize> {
    let count = isize::try_from(open.len()).ok()?;
    let start = here.and_then(|here| isize::try_from(here).ok());
    let start = start.unwrap_or(if step > 0 { -1 } else { count });
    let places = (1..=count).map(|by| (start + by * step).rem_euclid(count));
    let mut open_ones = places.filter_map(|at| usize::try_from(at).ok()).filter(|at| open[*at]);
    open_ones.next()
}

/// The words beside the button of a form.
#[derive(Clone, Debug, PartialEq)]
pub struct Foot {
    pub count: String,
    pub says: String,
    pub is_wrong: bool,
}

pub fn count(open: usize) -> String {
    match open {
        0 => "All answered".into(),
        _ => format!("{} left", plural(i64::try_from(open).unwrap_or(i64::MAX), "question")),
    }
}

/// `left` is how many applications they have. This one was taken from them when it was prepared.
pub fn foot(open: usize, saved: &Saved, trouble: Option<&str>, left: Option<u32>) -> Foot {
    let count = count(open);
    let wrong = |says| Foot {
        count: count.clone(),
        says,
        is_wrong: true,
    };
    if let Some(trouble) = trouble {
        return wrong(trouble.to_owned());
    }
    if let Some(why) = saved.why() {
        return wrong(format!("{}. {why}", saved.words()));
    }
    let says = match (open, left) {
        (0, Some(left)) => format!("This is the yes. It uses one application, and you have {left} more."),
        (0, None) => "This is the yes. It uses one application.".into(),
        _ if *saved == Saved::Untouched => "Nothing is sent before your yes.".into(),
        _ => format!("{}. Nothing is sent before your yes.", saved.words()),
    };
    Foot {
        count,
        says,
        is_wrong: false,
    }
}

/// Whether two lines ask the same, word for word.
fn asks_the_same(one: &ReviewField, other: &ReviewField) -> bool {
    one.field_id == other.field_id && what_changed(from_ref(one), from_ref(other)).added.is_empty()
}

/// The answers for another version of the form: what the server has for it, and over that what was answered here to
/// questions that are still the same.
pub fn carried(before: &[ReviewField], edits: &Edits, now: &Review) -> Edits {
    let mut all = edits_from(now.edits.clone());
    for field in &now.fields {
        if let Some(value) = edits.get(&field.field_id)
            && before.iter().any(|old| asks_the_same(old, field))
        {
            all.insert(field.field_id.clone(), value.clone());
        }
    }
    all
}

/// The answers when they changed here and elsewhere, on a phone or in another tab, since both had `known`. What was
/// changed here stays, and of the rest the server has the newer one.
pub fn joined(known: &Edits, here: &Edits, there: &Edits) -> Edits {
    let mut all = there.clone();
    for id in known.keys().chain(here.keys()) {
        let mine = here.get(id);
        if mine == known.get(id) {
            continue;
        }
        match mine {
            Some(value) => all.insert(id.clone(), value.clone()),
            None => all.remove(id),
        };
    }
    all
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::data::applications::tests::app;
    use contract::{Edit, Extra, FieldValue, Problem, SentWithIt, Time};

    pub(crate) fn field(id: &str, label: &str) -> ReviewField {
        ReviewField {
            field_id: id.into(),
            section: None,
            label: label.into(),
            kind: "text".into(),
            value: None,
            shown: None,
            options: None,
            required: true,
            editable: true,
            needs_answer: true,
            file_name: None,
            removable: false,
            links: vec![],
            draft: None,
        }
    }

    pub(crate) fn text(words: &str) -> Option<FieldValue> {
        Some(FieldValue::Text(words.into()))
    }

    #[test]
    fn answers_given_in_two_places_are_joined() {
        let edits =
            |all: &[(&str, &str)]| -> Edits { all.iter().map(|(id, words)| ((*id).into(), text(words))).collect() };
        let known = edits(&[("a", "Bread"), ("b", "1000"), ("c", "May")]);
        // Here the first was written on and the second taken back. There the third was changed, and a fourth is new.
        let here = edits(&[("a", "Bread, since ever"), ("c", "May")]);
        let there = edits(&[("a", "Bread"), ("b", "1000"), ("c", "June"), ("d", "Yes")]);
        let all = edits(&[("a", "Bread, since ever"), ("c", "June"), ("d", "Yes")]);
        assert_eq!(joined(&known, &here, &there), all);
        assert_eq!(joined(&known, &known, &there), there);
        assert_eq!(joined(&known, &here, &known), here);
        // Both changed the same one: what the person has before them stays.
        assert_eq!(
            joined(&known, &here, &edits(&[("a", "Rye")]))["a"],
            text("Bread, since ever")
        );
    }

    fn review(fields: Vec<ReviewField>, edits: Vec<Edit>) -> Review {
        Review {
            application: app("app_1", ApplicationStatus::NeedsReview, "2026-12-23T08:00:00.000Z"),
            review_id: "rev_2".into(),
            fields,
            sent_with_it: SentWithIt {
                name: "Ada Rossi".into(),
                email: "ada@example.com".into(),
                phone: String::new(),
                place: String::new(),
                resume_file_name: "resume.pdf".into(),
                tailored: false,
            },
            edits,
            expires_at: Time::new("2026-12-30T08:00:00.000Z"),
        }
    }

    #[test]
    fn only_a_plain_refusal_means_that_nothing_went() {
        let refused = |status, code: &str| ApiError::new(status, code, "Words.");
        let sent = app("app_1", ApplicationStatus::Sending, "2026-12-23T08:00:00.000Z");
        assert_eq!(after_yes(Ok(Ok(sent))), AfterYes::Sent);
        // What the server says of its own is believed, and that it does not know is one of those.
        assert_eq!(after_yes(Ok(Err(refused(503, "unknown_outcome")))), AfterYes::Check);
        assert_eq!(
            after_yes(Ok(Err(refused(503, "unavailable")))),
            AfterYes::Say("Words.".into())
        );
        assert_eq!(after_yes(Ok(Err(refused(409, "form_changed")))), AfterYes::ReadAgain);
        for code in ["already_deciding", "not_waiting"] {
            assert_eq!(after_yes(Ok(Err(refused(409, code)))), AfterYes::Look("Words.".into()));
        }
        // An answer that got lost looks like this, and then it may have gone.
        assert_eq!(after_yes(Err(refused(0, "unreached"))), AfterYes::Check);
        assert_eq!(after_yes(Err(refused(503, "unavailable"))), AfterYes::Check);
        assert_eq!(after_yes(Err(refused(500, "anything"))), AfterYes::Check);
        assert_eq!(
            after_yes(Err(refused(401, "signed_out"))),
            AfterYes::Say("Words.".into())
        );
    }

    #[test]
    fn what_the_company_does_not_take_is_said_at_its_line() {
        let problem = |at| Problem {
            at,
            message: "A number only.".into(),
        };
        let refusal = ApiError::new(422, "fix_answers", "Look again.").with(Extra {
            problems: vec![
                problem(Place::FieldId("q_salary".into())),
                problem(Place::Path("work.0".into())),
            ],
            ..Extra::default()
        });
        assert_eq!(
            after_yes(Ok(Err(refusal))),
            AfterYes::Fix {
                words: "Look again.".into(),
                problems: vec![("q_salary".into(), "A number only.".into())],
            }
        );
    }

    #[test]
    fn it_is_called_sent_only_when_the_server_says_so() {
        use ApplicationStatus::{Failed, NeedsReview, NotConfirmed, Sending, Sent};
        assert_eq!(found(Some(Sending)), Found::Sent);
        assert_eq!(found(Some(Sent)), Found::Sent);
        assert_eq!(found(Some(NeedsReview)), Found::Waits);
        assert_eq!(found(Some(NotConfirmed)), Found::Other);
        assert_eq!(found(Some(Failed)), Found::Other);
        assert_eq!(found(None), Found::Nothing);
    }

    #[test]
    fn next_goes_on_from_where_they_are_and_begins_again_after_the_last() {
        let open = [true, false, true, false, true];
        assert_eq!(next_open(&open, None, 1), Some(0));
        assert_eq!(next_open(&open, Some(0), 1), Some(2));
        assert_eq!(next_open(&open, Some(1), 1), Some(2));
        assert_eq!(next_open(&open, Some(4), 1), Some(0));
        assert_eq!(next_open(&open, None, -1), Some(4));
        assert_eq!(next_open(&open, Some(0), -1), Some(4));
        assert_eq!(next_open(&open, Some(3), -1), Some(2));
        assert_eq!(next_open(&[false, false], Some(0), 1), None);
        assert_eq!(next_open(&[false, true], Some(1), 1), Some(1), "the only one");
        assert_eq!(next_open(&[], None, 1), None);
    }

    #[test]
    fn the_foot_says_what_is_missing_and_what_the_yes_costs() {
        let says = |open, saved: Saved, trouble, left| {
            let foot = foot(open, &saved, trouble, left);
            (foot.count, foot.says, foot.is_wrong)
        };
        let calm = |count: &str, says: &str| (count.to_owned(), says.to_owned(), false);
        assert_eq!(
            says(2, Saved::Untouched, None, Some(14)),
            calm("2 questions left", "Nothing is sent before your yes.")
        );
        assert_eq!(
            says(1, Saved::Saved, None, Some(14)),
            calm("1 question left", "Saved. Nothing is sent before your yes.")
        );
        assert_eq!(
            says(0, Saved::Saved, None, Some(14)),
            calm(
                "All answered",
                "This is the yes. It uses one application, and you have 14 more."
            )
        );
        assert_eq!(
            says(0, Saved::Untouched, None, None),
            calm("All answered", "This is the yes. It uses one application.")
        );
        let why = "AIHawk did not answer. We try again by ourselves.";
        let (_, words, is_wrong) = says(0, Saved::NotSaved(why.into()), None, Some(1));
        assert_eq!((words, is_wrong), (format!("Not saved. {why}"), true));
        let (_, words, is_wrong) = says(0, Saved::Saved, Some("Try again."), Some(1));
        assert_eq!((words.as_str(), is_wrong), ("Try again.", true));
    }

    #[test]
    fn answers_go_on_only_to_the_same_question() {
        let before = [
            field("a", "Why us?"),
            field("b", "Your notice period?"),
            field("c", "When could you start?"),
        ];
        let edits: Edits = [("a", "Bread"), ("b", "A month"), ("c", "Today")]
            .map(|(id, words)| (FieldId::new(id), text(words)))
            .into();
        // The second asks something else now, the third is gone, and the server has kept an answer to the fourth.
        let now = review(
            vec![
                field("a", "Why us?"),
                field("b", "Your salary?"),
                field("d", "Your city?"),
            ],
            vec![Edit {
                field_id: "d".into(),
                value: text("Lyon"),
            }],
        );
        let carried = carried(&before, &edits, &now);
        let kept: Vec<_> = carried.keys().map(FieldId::as_str).collect();
        assert_eq!(kept, ["a", "d"]);
        assert_eq!(carried["a"], text("Bread"));
    }
}
