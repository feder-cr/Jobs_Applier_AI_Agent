"""An employer's form, filled in and waiting for the person: what each field says in words, what still needs an answer, and what
an answer typed as text means. The review screen and `aihawk review` both read it from here."""

from __future__ import annotations

from dataclasses import dataclass, field

from aihawk.shapes import ApplicationDetail, Edit, Option, Question, Review, ReviewField, SentWithIt, Value

DRAFTS = "Some companies' sites save a draft while you review it. Nothing is submitted until you approve."
YES_NO: list[Option] = [{"label": "Yes", "value": "yes"}, {"label": "No", "value": "no"}]
# The kinds written on several lines.
LONG = ("textarea", "cover_letter")
# A question of a form that is not reviewed, as the kind of field it is.
KINDS = {"choice": "single_select", "choices": "multi_select", "yes_no": "single_select"}


class NotAnAnswer(ValueError):
    """What was typed does not fit the field, said in words."""


@dataclass
class Sheet:
    """A form to read before it is sent, or the questions of one that is being filled in without a review."""

    application_id: str
    title: str
    company: str
    fields: list[ReviewField]
    # Names exactly this version of the form, and goes with the yes to it. Empty when there are only questions to answer.
    review_id: str = ""
    edits: dict[str, Value | None] = field(default_factory=dict)
    sent_with_it: SentWithIt | None = None
    expires_at: str = ""

    def value(self, item: ReviewField) -> Value | None:
        """The field as it would be sent now."""
        return self.edits.get(item["fieldId"], item["value"])

    def set(self, item: ReviewField, value: Value | None) -> None:
        """The person's answer; one that is what the form already had is no change, unless the form waits to hear it."""
        if value == item["value"] and not item["needsAnswer"]:
            self.edits.pop(item["fieldId"], None)
        else:
            self.edits[item["fieldId"]] = value

    def leave_out(self, item: ReviewField) -> None:
        """A file that may be left out of the application is; asked again, it goes with it after all."""
        if item["fieldId"] in self.edits:
            del self.edits[item["fieldId"]]
        else:
            self.edits[item["fieldId"]] = None

    def words(self, item: ReviewField) -> str:
        """The field as a person reads it, as it would be sent now."""
        if item["fileName"]:
            return "left out" if item["fieldId"] in self.edits else item["fileName"]
        return words(item, self.value(item))

    def open_fields(self) -> list[ReviewField]:
        """What still needs the person: a field the form could not answer, or a required one they emptied."""
        return [
            item for item in self.fields
            if (item["needsAnswer"] and item["fieldId"] not in self.edits) or (item["required"] and item["editable"] and item["fieldId"] in self.edits and empty(self.value(item)))
        ]

    def as_edits(self) -> list[Edit]:
        return [{"fieldId": key, "value": value} for key, value in self.edits.items()]

    def keep_from(self, before: Sheet) -> int:
        """The answers given on an earlier version of the form, for the questions that are word for word the same; how many."""
        same = {_question(item): item["fieldId"] for item in before.fields if item["fieldId"] in before.edits}
        kept = {item["fieldId"]: before.edits[same[_question(item)]] for item in self.fields if _question(item) in same}
        self.edits = {**kept, **self.edits}
        return len(self.edits)


def _question(item: ReviewField) -> str:
    return repr((item["section"], item["label"], item["kind"], item["options"]))


def from_review(review: Review) -> Sheet:
    item = review["application"]
    edits = {edit["fieldId"]: edit["value"] for edit in review["edits"]}
    return Sheet(item["applicationId"], item["title"] or "", item["company"] or "", review["fields"], review["reviewId"], edits, review["sentWithIt"], review["expiresAt"])


def from_questions(item: ApplicationDetail) -> Sheet:
    return Sheet(item["applicationId"], item["title"] or "", item["company"] or "", [_as_field(question) for question in item["questions"]])


def _as_field(question: Question) -> ReviewField:
    return {
        "fieldId": question["questionId"], "section": question["context"], "label": question["label"], "kind": KINDS.get(question["kind"], question["kind"]),
        "value": None, "shown": None, "options": question["choices"] or (YES_NO if question["kind"] == "yes_no" else None), "required": True, "editable": True,
        "needsAnswer": True, "fileName": None, "removable": False, "links": [], "draft": None,
    }  # fmt: skip


def empty(value: Value | None) -> bool:
    return value is None or value == [] or (isinstance(value, str) and not value.strip())


def options(item: ReviewField) -> list[Option]:
    """What the field can be, when it is picked and not typed. A yes or no that comes with no list has its own."""
    if item["options"]:
        return item["options"]
    return YES_NO if item["kind"] in ("boolean", "checkbox") else []


def several(item: ReviewField) -> bool:
    """Whether the field holds several values."""
    return item["kind"] == "multi_select" or isinstance(item["value"], list)


def words(item: ReviewField, value: Value | None) -> str:
    """A value of this field as a person reads it."""
    if empty(value):
        return ""
    if item["shown"] and value == item["value"]:
        return item["shown"]
    labels = {option["value"]: option["label"] for option in item["options"] or []}
    if isinstance(value, bool):
        return "Yes" if value else "No"
    if isinstance(value, list):
        return ", ".join(labels.get(part, part) for part in value)
    return labels.get(str(value), str(value))


def parse(item: ReviewField, given: list[str]) -> Value | None:
    """What a typed answer means for this field: `given` has one text, or several for a field that holds several. A choice is named
    by its words or by its value."""
    many = several(item)
    if not many and len(given) > 1:
        raise NotAnAnswer(f"{_asked(item)} Give one answer.")
    given = [text.strip() for text in given if text.strip()]
    if not given:
        return [] if many else None
    if choices := options(item):
        picked = [_pick(item, choices, text) for text in given]
        if not item["options"]:
            return picked[0] == "yes"
        return picked if many else picked[0]
    if isinstance(item["value"], int | float) and not isinstance(item["value"], bool):
        try:
            return float(given[0]) if "." in given[0] else int(given[0])
        except ValueError:
            raise NotAnAnswer(f"{_asked(item)} Give a number.") from None
    return given if many else given[0]


def _asked(item: ReviewField) -> str:
    """The field's words, as the start of a line about it."""
    label = item["label"].strip(" *")
    return label if label.endswith(("?", ".", ":")) else f"{label}:"


def _pick(item: ReviewField, choices: list[Option], text: str) -> str:
    for match in (lambda option: option["value"] == text, lambda option: option["label"].casefold() == text.casefold()):
        if found := next((option for option in choices if match(option)), None):
            return found["value"]
    named = ", ".join(option["label"] for option in choices[:12])
    raise NotAnAnswer(f"{_asked(item)} {text!r} is not one of the choices. They are: {named}{'…' if len(choices) > 12 else ''}")


def find_field(sheet: Sheet, name: str) -> ReviewField:
    """The field a person names, by its id or by its label."""
    for item in sheet.fields:
        if item["fieldId"] == name:
            return item
    alike = [item for item in sheet.fields if item["label"].strip(" *").casefold() == name.strip(" *").casefold()]
    if len(alike) != 1:
        raise NotAnAnswer(f"{'Several fields are' if alike else 'No field is'} called {name!r}. Use the field's id.")
    return alike[0]
