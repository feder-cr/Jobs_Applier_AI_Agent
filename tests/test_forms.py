"""A company's form as a person reads it: what each field says, what still needs them, and what their words mean for it."""

from __future__ import annotations

from typing import Any

import pytest

from aihawk.forms import NotAnAnswer, Sheet, find_field, from_questions, from_review, parse
from fake_api import ADDRESS, FakeApi, field, form, options


@pytest.fixture
def sheet() -> Sheet:
    fake = FakeApi()
    return from_review(fake.review(fake.add("lst_0", "needs_review")["applicationId"]))


def test_the_form_says_every_field_in_words(sheet: Sheet) -> None:
    said = {item["fieldId"]: sheet.words(item) for item in sheet.fields}
    assert said == {
        "name": "Jane Doe", "email": ADDRESS, "resume": "Jane-Doe.pdf", "letter": "Letter.pdf", "start": "", "salary": "", "tools": "Python", "relocate": "No",
        "why": "I like robots.\nAnd warehouses.", "terms": "Yes",
    }  # fmt: skip


def test_a_value_the_api_puts_in_words_is_said_in_them_until_it_is_changed() -> None:
    item = field("where", "Where?", "typeahead", "place:123", shown="Berlin, Germany")
    sheet = Sheet("app", "", "", [item])
    assert sheet.words(item) == "Berlin, Germany"
    sheet.set(item, "Munich")
    assert sheet.words(item) == "Munich"


def test_what_needs_the_person_is_what_the_form_could_not_answer_and_a_required_field_they_emptied(sheet: Sheet) -> None:
    assert [item["fieldId"] for item in sheet.open_fields()] == ["start"]
    sheet.set(find_field(sheet, "start"), "later")
    assert sheet.open_fields() == []
    sheet.set(find_field(sheet, "name"), None)
    sheet.set(find_field(sheet, "salary"), None)
    assert [item["fieldId"] for item in sheet.open_fields()] == ["name"]


def test_an_answer_changed_back_is_no_change(sheet: Sheet) -> None:
    name = find_field(sheet, "name")
    sheet.set(name, "Jane Q. Doe")
    assert sheet.as_edits() == [{"fieldId": "name", "value": "Jane Q. Doe"}]
    sheet.set(name, "Jane Doe")
    assert sheet.as_edits() == []


def test_a_file_that_may_be_left_out_is_and_goes_along_again(sheet: Sheet) -> None:
    letter = find_field(sheet, "letter")
    sheet.leave_out(letter)
    assert sheet.words(letter) == "left out" and sheet.as_edits() == [{"fieldId": "letter", "value": None}]
    sheet.leave_out(letter)
    assert sheet.words(letter) == "Letter.pdf" and sheet.as_edits() == []


def test_when_the_form_changes_only_the_answers_to_the_same_questions_are_kept(sheet: Sheet) -> None:
    sheet.set(find_field(sheet, "start"), "later")
    sheet.set(find_field(sheet, "name"), "Jane Q. Doe")
    fields = form()
    # The same words under another id is the same question; another list of choices makes it another one.
    fields[0]["fieldId"] = "full_name"
    fields[4]["options"] = options("Now", "Never")
    changed = Sheet("app", "", "", fields, "rev_2")
    assert changed.keep_from(sheet) == 1
    assert changed.as_edits() == [{"fieldId": "full_name", "value": "Jane Q. Doe"}]
    assert [item["fieldId"] for item in changed.open_fields()] == ["start"]


@pytest.mark.parametrize(
    ("field_id", "given", "value"),
    [
        ("name", ["  Jane "], "Jane"), ("start", ["In one month"], "in_one_month"), ("start", ["in_one_month"], "in_one_month"), ("tools", ["go", "Rust"], ["go", "rust"]),
        ("tools", [""], []), ("relocate", ["yes"], True), ("relocate", ["No"], False), ("salary", [""], None), ("salary", ["90000"], "90000"),
    ],
)  # fmt: skip
def test_an_answer_typed_is_what_the_field_takes(sheet: Sheet, field_id: str, given: list[str], value: Any) -> None:
    assert parse(find_field(sheet, field_id), given) == value


def test_a_number_stays_a_number() -> None:
    item = field("years", "Years", value=5)
    assert parse(item, ["7"]) == 7 and parse(item, ["7.5"]) == 7.5
    with pytest.raises(NotAnAnswer, match="Give a number"):
        parse(item, ["seven"])


def test_what_is_not_one_of_the_choices_is_refused_with_the_choices(sheet: Sheet) -> None:
    with pytest.raises(NotAnAnswer, match="'Tomorrow' is not one of the choices. They are: Right away, In one month, Later$"):
        parse(find_field(sheet, "start"), ["Tomorrow"])
    with pytest.raises(NotAnAnswer, match="Give one answer"):
        parse(find_field(sheet, "start"), ["Later", "Right away"])


def test_a_field_is_found_by_its_id_or_by_its_words_and_never_guessed(sheet: Sheet) -> None:
    assert find_field(sheet, "when can you start?")["fieldId"] == "start"
    with pytest.raises(NotAnAnswer, match="No field is called 'Shoe size'"):
        find_field(sheet, "Shoe size")
    sheet.fields.append(field("name2", "Full name"))
    with pytest.raises(NotAnAnswer, match="Several fields are called 'Full name'. Use the field's id"):
        find_field(sheet, "Full name")


def test_the_questions_of_a_form_that_is_not_reviewed_are_answered_with_texts() -> None:
    fake = FakeApi()
    sheet = from_questions(fake.add("lst_0", "needs_answers"))
    licence, notice = sheet.open_fields()
    # The API takes a text for a yes or no here, and not a true or false.
    sheet.set(licence, parse(licence, ["Yes"]))
    sheet.set(notice, parse(notice, ["One month"]))
    assert sheet.as_edits() == [{"fieldId": "q1", "value": "yes"}, {"fieldId": "q2", "value": "One month"}]
