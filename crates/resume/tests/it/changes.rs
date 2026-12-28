use contract::{ResumeChange, ResumeDocument, Spoken};
use resume::samples::{engineer, nurse};
use resume::{Kind, change_key, changes_between, without_changes, word_changes};
use std::collections::HashSet;

fn change(path: &str, before: Option<&str>, after: Option<&str>) -> ResumeChange {
    ResumeChange {
        path: path.into(),
        before: before.map(Into::into),
        after: after.map(Into::into),
    }
}

/// The changes found when a copy of the resume is edited.
fn changes(base: &ResumeDocument, edit: impl FnOnce(&mut ResumeDocument)) -> Vec<ResumeChange> {
    let mut copy = base.clone();
    edit(&mut copy);
    changes_between(base, &copy)
}

fn dropped<const N: usize>(keys: [&str; N]) -> HashSet<String> {
    keys.map(Into::into).into()
}

const TRIAGE: &str = "Triage up to 40 patients a shift in a 32-bed emergency department.";
const REWORDED: &str = "Triage of up to 40 patients a shift.";

/// The three lines of the nurse's job: triage, orders and new nurses.
fn lines() -> [String; 3] {
    nurse().work[0].highlights.clone().try_into().unwrap()
}

#[test]
fn nothing_changed_nothing_listed() {
    assert_eq!(changes_between(&nurse(), &nurse()), []);
}

#[test]
fn a_line_in_other_words_is_shown_with_the_line_it_was() {
    let found = changes(&nurse(), |copy| copy.work[0].highlights[0] = REWORDED.into());
    assert_eq!(found, [change("work.0.highlights.0", Some(TRIAGE), Some(REWORDED))]);
}

#[test]
fn a_line_left_out_has_no_after_and_a_new_one_no_before() {
    let found = changes(&nurse(), |copy| drop(copy.work[0].highlights.remove(0)));
    assert_eq!(found, [change("work.0.highlights.0", Some(TRIAGE), None)]);
    let new = "Speak at the regional meeting of emergency teams.";
    let found = changes(&nurse(), |copy| copy.work[0].highlights.insert(1, new.into()));
    assert_eq!(found, [change("work.0.highlights.1", None, Some(new))]);
}

#[test]
fn another_order_is_one_change_with_the_lines_before_and_after() {
    let [triage, orders, nurses] = lines();
    let found = changes(&nurse(), |copy| {
        copy.work[0].highlights = vec![nurses.clone(), REWORDED.into()]
    });
    let moved = [format!("{triage}\n{nurses}"), format!("{nurses}\n{triage}")];
    assert_eq!(
        found,
        [
            change("work.0.highlights", Some(&moved[0]), Some(&moved[1])),
            change("work.0.highlights.1", Some(&triage), Some(REWORDED)),
            change("work.0.highlights.1", Some(&orders), None),
        ]
    );
}

#[test]
fn each_new_line_gets_the_old_line_it_has_the_most_of() {
    // The second one has words of both old lines, and the first has only one it can come from.
    let new = [
        "Mentor three engineers.",
        "Raised API availability to 99.95% with three engineers.",
    ];
    let found = changes(&engineer(), |copy| copy.work[0].highlights = new.map(Into::into).into());
    let source = |line: &str| {
        let change = found
            .iter()
            .find(|change| change.after.as_deref() == Some(line))
            .unwrap();
        change.before.clone().unwrap()
    };
    assert!(source(new[0]).starts_with("Mentor three engineers;"));
    assert!(source(new[1]).starts_with("Raised API"));
}

#[test]
fn of_two_old_lines_that_are_alike_the_more_alike_one_counts_wherever_it_stood() {
    let [short, long] = [
        "Ran the wound care workshop.",
        "Ran the wound care workshop for the night team.",
    ];
    let new = "Wound care workshop for the night team.";
    let mut base = nurse();
    base.work[1].highlights = vec![short.into(), long.into()];
    let found = changes(&base, |copy| copy.work[1].highlights = vec![new.into()]);
    let path = "work.1.highlights.0";
    assert_eq!(
        found,
        [change(path, Some(long), Some(new)), change(path, Some(short), None)]
    );
}

#[test]
fn between_two_that_are_the_same_the_one_in_the_same_place_counts() {
    let line = "Ran the wound care workshop.";
    let mut base = nurse();
    base.work[1].highlights = vec![line.into(); 3];
    let new = "Ran the wound care workshop daily.";
    let found = changes(&base, |copy| copy.work[1].highlights[2] = new.into());
    assert_eq!(found, [change("work.1.highlights.2", Some(line), Some(new))]);
}

#[test]
fn skills_are_one_line_for_each_group() {
    let found = changes(&nurse(), |copy| copy.skills[1].keywords.reverse());
    assert_eq!(
        found,
        [change("skills.1.keywords", Some("Epic, Pyxis"), Some("Pyxis, Epic"))]
    );
}

#[test]
fn what_a_person_edits_freely_is_listed_too() {
    let found = changes(&nurse(), |copy| {
        copy.basics.summary = None;
        copy.basics.location.city = Some("Dallas".into());
        copy.certificates.pop();
        copy.work[1].position = "Charge Nurse".into();
        copy.languages.push(Spoken {
            language: "French".into(),
            fluency: Some("Basic".into()),
        });
    });
    assert_eq!(
        found,
        [
            change("basics.summary", nurse().basics.summary.as_deref(), None),
            change("basics.location.city", Some("Austin"), Some("Dallas")),
            change("work.1.position", Some("Staff Nurse"), Some("Charge Nurse")),
            change(
                "certificates.1",
                Some("Registered Nurse License, Texas Board of Nursing, 2018-07"),
                None
            ),
            change("languages.2", None, Some("French, Basic")),
        ]
    );
    let empty = ResumeDocument::default();
    assert!(
        changes_between(&empty, &nurse())
            .iter()
            .all(|change| change.before.is_none())
    );
    assert!(
        changes_between(&nurse(), &empty)
            .iter()
            .all(|change| change.after.is_none())
    );
}

#[test]
fn word_by_word_what_went_what_came_and_what_stayed() {
    let (before, after) = (
        "Triage up to 40 patients a shift.",
        "Triage of up to 40 patients per shift.",
    );
    let pieces = word_changes(Some(before), Some(after));
    let found: Vec<_> = pieces.iter().map(|piece| (piece.kind, piece.text.as_str())).collect();
    assert_eq!(
        found,
        [
            (Kind::Same, "Triage "),
            (Kind::Added, "of "),
            (Kind::Same, "up to 40 patients "),
            (Kind::Removed, "a "),
            (Kind::Added, "per "),
            (Kind::Same, "shift."),
        ]
    );
    let without = |kind| {
        found
            .iter()
            .filter(|(other, _)| *other != kind)
            .map(|(_, text)| *text)
            .collect::<String>()
    };
    assert_eq!([without(Kind::Added), without(Kind::Removed)], [before, after]);
    let one = |before, after| {
        word_changes(before, after)
            .into_iter()
            .map(|piece| piece.kind)
            .collect::<Vec<_>>()
    };
    assert_eq!(one(None, Some("New.")), [Kind::Added]);
    assert_eq!(one(Some("Old."), None), [Kind::Removed]);
    assert_eq!(one(None, None), []);
}

#[test]
fn two_texts_too_long_to_compare_are_shown_whole() {
    assert_eq!(
        word_changes(Some(&"a ".repeat(2000)), Some(&"a ".repeat(2000))).len(),
        2
    );
    assert_eq!(word_changes(Some(&"a ".repeat(500)), Some(&"a ".repeat(500))).len(), 1);
}

/// The engineer's resume with a change of every kind.
fn rewritten() -> ResumeDocument {
    let mut copy = engineer();
    copy.basics.summary = Some("Backend engineer with nine years in payments and logistics.".into());
    let first = &mut copy.work[0].highlights;
    *first = vec![first[2].clone(), "Mentor three engineers.".into(), first[0].clone()];
    copy.work[1].highlights.pop();
    copy.work[2].highlights.reverse();
    copy.skills.reverse();
    copy.skills.pop();
    copy.skills[0].keywords.pop();
    copy.projects.clear();
    copy
}

#[test]
fn each_change_can_be_dropped_all_of_them_give_the_old_resume_and_none_the_new_one() {
    let (before, after) = (engineer(), rewritten());
    let changes = changes_between(&before, &after);
    let keys: HashSet<_> = changes.iter().map(change_key).collect();
    assert_eq!(keys.len(), changes.len());
    assert!(changes.len() > 8);
    assert_eq!(without_changes(&before, &after, &HashSet::new()), after);
    assert_eq!(without_changes(&before, &after, &keys), before);
    for change in &changes {
        let kept = without_changes(&before, &after, &[change_key(change)].into());
        let left = changes_between(&before, &kept);
        let same = |other: &ResumeChange| other.before == change.before && other.after == change.after;
        assert!(!left.iter().any(same), "{change:?}");
    }
}

#[test]
fn a_dropped_line_goes_back_between_its_neighbors_and_the_rest_stays_new() {
    let [triage, orders, nurses] = lines();
    let mut after = nurse();
    after.work[0].highlights = vec![REWORDED.into(), nurses.clone()];
    let kept = |keys| without_changes(&nurse(), &after, &keys).work.swap_remove(0).highlights;
    assert_eq!(kept(dropped(["-work.0.highlights.1"])), [REWORDED, &orders, &nurses]);
    assert_eq!(kept(dropped(["+work.0.highlights.0"])), [triage, nurses]);
}

#[test]
fn with_nothing_dropped_the_new_resume_is_left_as_it_is_being_typed() {
    let mut typing = engineer();
    typing.basics.summary = Some("I ship ".into());
    assert_eq!(without_changes(&nurse(), &typing, &HashSet::new()), typing);
}
