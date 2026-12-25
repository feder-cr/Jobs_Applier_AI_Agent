"""The review screen: a company's form as it stands filled in, read, changed and decided on, key by key."""

from __future__ import annotations

import asyncio
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from pathlib import Path
from typing import Any

import httpx
import pytest
from textual.widgets import OptionList

from aihawk import tui as tui_module
from aihawk.review import Field, Line, Lines, Pick, PickSeveral, ReviewScreen
from aihawk.screens import Choice, Confirm
from aihawk.store import Store
from fake_api import FakeApi, field
from person import Person, at_the_app

DOWN = httpx.ConnectError("no route")
APPROVE = "/applications/app_1/review/approve"
DRAFT = "/applications/app_1/review/draft"


@pytest.fixture(autouse=True)
def looks_at_once(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(tui_module, "SOON", 0.05)
    monkeypatch.setattr(tui_module, "SELDOM", 0.05)


@asynccontextmanager
async def at_the_form(home: Path, fake: FakeApi, status: str = "needs_review", size: tuple[int, int] = (110, 60)) -> AsyncIterator[Person]:
    """The person at the first form that waits, already read."""
    if not fake.applications:
        fake.add("lst_0", status)
    async with at_the_app(home, size=size) as person:
        await person.until(lambda: person.rows() and person.app.session.waiting())
        await person.press("v")
        await person.on(ReviewScreen)
        await person.until(lambda: person.app.screen.query(Field), "the form")
        yield person


def on(person: Person) -> str:
    """The field that has the cursor, by its id."""
    focused = person.app.focused
    assert isinstance(focused, Field), focused
    return focused.item["fieldId"]


def at(person: Person, name: str) -> Field:
    return next(item for item in person.app.screen.query(Field) if item.item["fieldId"] == name)


async def go_to(person: Person, name: str) -> Field:
    at(person, name).focus()
    await person.pilot.pause()
    return at(person, name)


def said(widget: Field, part: str) -> str:
    return str(widget.query_one(f".{part}").render())


def test_the_form_reads_by_section_with_what_needs_an_answer_first_and_what_goes_with_it(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            assert [item.item["fieldId"] for item in person.app.screen.query(Field)] == ["start", "name", "email", "resume", "letter", "salary", "tools", "relocate", "why", "terms"]
            reads = person.reads()
            assert reads.index("Needs your answer first") < reads.index("About you") < reads.index("Application questions")
            assert "Backend Engineer · Northwind Robotics Goes with it: Jane Doe · jane.doe@inbox.example.com · +13125550142 · Chicago, IL · Jane-Doe.pdf" in reads
            assert "1 answer needed before it can go. It waits for you until Dec 30." in reads
            assert "Some companies' sites save a draft while you review it. Nothing is submitted until you approve." in reads
            assert "When can you start? * needs your answer" in reads and "Would you relocate? * No" in reads and "Which of these do you use? * Python" in reads
            assert "I have read the privacy notice * Yes Privacy notice https://jobs.example.com/privacy" in reads
            assert on(person) == "start"
            assert [call for call in fake.calls if call[0] != "GET"] == []

    asyncio.run(run())


def test_each_field_is_changed_with_what_suits_it_and_every_change_is_kept_by_the_api(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            # A list: the arrows and Enter.
            await person.press("enter")
            assert isinstance(person.app.focused.parent, Pick)
            await person.press("down", "enter")
            assert said(at(person, "start"), "value") == "● In one month" and on(person) == "start"
            assert "Read it, change what is not right, then press a to send it." in person.reads()
            # A line.
            await go_to(person, "name")
            await person.press("enter")
            assert isinstance(person.app.focused, Line) and person.app.focused.value == "Jane Doe"
            await person.type("Jane R. Doe")
            await person.press("enter")
            # Several choices: space ticks, Enter keeps.
            await go_to(person, "tools")
            await person.press("enter")
            assert isinstance(person.app.focused, PickSeveral)
            await person.press("down", "space", "enter")
            assert said(at(person, "tools"), "value") == "● Python, Go"
            # Yes or no, narrowed by typing.
            await go_to(person, "relocate")
            await person.press("enter", "y", "enter")
            assert said(at(person, "relocate"), "value") == "● Yes"
            # A letter, on several lines.
            await go_to(person, "why")
            await person.press("enter")
            assert isinstance(person.app.focused, Lines)
            person.app.focused.text = "Robots.\n\nWarehouses."
            await person.press("ctrl+s")
            await person.until(lambda: len(fake.forms["app_1"]["edits"]) == 5)

    asyncio.run(run())
    assert {edit["fieldId"]: edit["value"] for edit in fake.forms["app_1"]["edits"]} == {
        "start": "in_one_month", "name": "Jane R. Doe", "tools": ["python", "go"], "relocate": True, "why": "Robots.\n\nWarehouses.",
    }  # fmt: skip
    assert not fake.called("POST", APPROVE)


def test_the_screen_can_be_painted_while_a_letter_that_was_kept_is_taken_away(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await go_to(person, "why")
            await person.press("enter")
            letter = person.app.focused
            assert isinstance(letter, Lines)
            layout = person.app.screen._compositor
            await person.until(lambda: letter in layout.visible_widgets)
            with person.app.batch_update():
                await letter.remove()
                assert letter in layout.visible_widgets
                assert "Why this company?" in "\n".join(person.drawn())

    asyncio.run(run())


def test_escape_in_a_field_leaves_it_as_it_was_and_enter_on_what_it_says_changes_nothing(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await go_to(person, "name")
            await person.press("enter")
            await person.type("Somebody Else")
            await person.press("escape")
            assert said(at(person, "name"), "value") == "Jane Doe" and on(person) == "name"
            for name in ("relocate", "terms", "name", "tools"):
                await go_to(person, name)
                await person.press("enter", "enter")
                assert "●" not in said(at(person, name), "value"), name
            assert isinstance(person.app.screen, ReviewScreen)

    asyncio.run(run())
    assert not fake.called("PUT", DRAFT) or fake.called("PUT", DRAFT)[-1]["edits"] == []


def test_a_field_that_the_company_fixed_does_not_open_and_a_file_can_be_left_out_and_put_back(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await go_to(person, "email")
            await person.press("enter")
            assert on(person) == "email" and not person.app.screen.query(".editor")
            await person.foot(hides="Change")
            await go_to(person, "resume")
            await person.press("delete")
            assert said(at(person, "resume"), "value") == "Jane-Doe.pdf"
            await go_to(person, "letter")
            await person.foot("Leave out")
            await person.press("delete")
            assert said(at(person, "letter"), "value") == "● left out"
            await person.until(lambda: fake.forms["app_1"]["edits"] == [{"fieldId": "letter", "value": None}])
            await person.press("delete")
            assert said(at(person, "letter"), "value") == "Letter.pdf"
            await person.until(lambda: fake.forms["app_1"]["edits"] == [])

    asyncio.run(run())


def test_a_suggestion_is_only_a_suggestion_until_u_takes_it(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            salary = await go_to(person, "salary")
            assert said(salary, "value") == "empty" and said(salary, "under") == "Your AI suggests: 85000  (from your last answer) · u uses it"
            await person.press("u")
            assert said(salary, "value") == "● 85000" and not salary.query_one(".under").display

    asyncio.run(run())


def test_the_links_of_a_field_open_in_the_browser_and_only_web_addresses_do(home: Path, fake: FakeApi, opened: list[str]) -> None:
    fake.add("lst_0", "needs_review")
    links = [{"label": "Terms", "url": "https://jobs.example.com/terms"}, {"label": "Odd", "url": "file:///etc/hosts"}]
    fake.forms["app_1"]["fields"].append(field("both", "I agree to these", "checkbox", True, links=links))

    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await go_to(person, "terms")
            await person.press("o")
            await go_to(person, "both")
            await person.press("o")
            await person.on(Choice)
            await person.press("enter")
            await person.on(ReviewScreen)
            await person.press("o", "down", "enter")
            await person.on(ReviewScreen)

    asyncio.run(run())
    assert opened == ["https://jobs.example.com/privacy", "https://jobs.example.com/terms"]


def test_a_sends_only_once_all_is_answered_and_the_person_said_yes_to_this_very_form(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await go_to(person, "why")
            await person.press("a")
            # Not ready: it goes to what is missing, and asks nothing.
            assert on(person) == "start" and isinstance(person.app.screen, ReviewScreen)
            await person.press("enter", "enter", "a")
            await person.on(Confirm)
            assert "Send this application to Northwind Robotics? With 1 answer of yours. Enter sends it in your name · Esc goes back" in person.reads()
            await person.press("escape")
            await person.on(ReviewScreen)
            assert not fake.called("POST", APPROVE)
            await person.press("a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("Northwind Robotics: on its way.")
            await person.sees("That was the last one.")
            assert person.rows()[0][0] == "…"

    asyncio.run(run())
    assert fake.called("POST", APPROVE) == [{"reviewId": "rev_app_1_1", "edits": [{"fieldId": "start", "value": "right_away"}]}]


def test_a_pressed_twice_sends_once(home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            session, going = person.app.session, asyncio.Event()
            approve = session.approve

            async def slow(*given: Any) -> Any:
                await going.wait()
                return await approve(*given)

            monkeypatch.setattr(session, "approve", slow)
            await person.press("enter", "enter", "a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("Sending…")
            await person.press("a", "x")
            assert isinstance(person.app.screen, ReviewScreen)
            going.set()
            await person.sees("Northwind Robotics: on its way.")

    asyncio.run(run())
    assert len(fake.called("POST", APPROVE)) == 1


def test_x_drops_it_after_one_question_and_nothing_is_sent(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await person.press("x")
            await person.on(Confirm)
            assert "Not apply to Northwind Robotics? Nothing is sent, and it does not use one of your applications" in person.reads()
            await person.press("enter")
            await person.sees("Northwind Robotics: dropped, nothing was sent.")
            assert person.rows()[0][0] == "✗"

    asyncio.run(run())
    assert fake.called("POST", "/applications/app_1/review/reject") == [{"reviewId": "rev_app_1_1"}] and not fake.called("POST", APPROVE)


def test_escape_keeps_it_for_later_with_the_changes_made_just_before(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await person.press("enter", "enter", "escape")
            assert not isinstance(person.app.screen, ReviewScreen) and "1 to review" in person.heading()
            await person.until(lambda: fake.forms["app_1"]["edits"] == [{"fieldId": "start", "value": "right_away"}])
            await person.press("v")
            await person.on(ReviewScreen)
            await person.until(lambda: person.app.screen.query(Field))
            assert said(at(person, "start"), "value") == "● Right away"
            assert "Read it, change what is not right, then press a to send it." in person.reads()

    asyncio.run(run())
    assert not fake.called("POST", APPROVE)


def test_n_goes_to_the_next_form_that_waits_the_oldest_first_and_the_last_one_says_so(home: Path, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    fake.add("lst_1", "needs_review")

    async def run() -> None:
        async with at_the_form(home, fake) as person:
            assert "Northwind Robotics" in person.reads()
            await person.press("n")
            await person.sees("Platform Engineer · Harbor Analytics")
            await person.until(lambda: person.app.screen.query(Field))
            await person.press("n")
            await person.sees("That was the last one.")

    asyncio.run(run())


def test_one_sent_brings_the_next_and_what_waits_is_not_counted_out_again_each_time(home: Path, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    fake.add("lst_1", "needs_review")

    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await person.press("enter", "enter", "a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("Platform Engineer · Harbor Analytics")
            await person.until(lambda: person.app.screen.query(Field))
            await person.press("escape")
            await person.until(lambda: person.rows()[0][0] == "…")
            assert person.log().count("wait for you") == 1 and "waits for you" not in person.log()

    asyncio.run(run())


def test_a_form_that_changed_is_shown_again_with_the_answers_that_still_fit_and_is_not_sent(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await person.press("enter", "enter")
            await person.until(lambda: fake.forms["app_1"]["edits"])
            fake.change_form("app_1")
            await person.press("a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("Nothing was sent: the company's form has changed. Your answers to the questions that are the same were kept. Read it again.")
            await person.until(lambda: on(person) == "visa")
            assert said(at(person, "start"), "value") == "● Right away" and "1 answer needed before it can go." in person.reads()
            await person.press("enter", "enter", "a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("Northwind Robotics: on its way.")

    asyncio.run(run())
    refused, sent = fake.called("POST", APPROVE)
    assert refused["reviewId"] == "rev_app_1_1" and sent["reviewId"] == "rev_app_1_1b"
    assert sent["edits"] == [{"fieldId": "start", "value": "right_away"}, {"fieldId": "visa", "value": True}]


def test_a_form_that_changed_is_noticed_as_soon_as_a_change_is_saved(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            fake.change_form("app_1")
            await person.press("enter", "enter")
            await person.sees("The company's form has changed. Your answers to the questions that are the same were kept.")
            await person.until(lambda: on(person) == "visa" and said(at(person, "start"), "value") == "● Right away")

    asyncio.run(run())


def test_the_answers_the_company_would_refuse_are_marked_with_why_and_nothing_is_sent(home: Path, fake: FakeApi) -> None:
    wrong = {"problems": [{"fieldId": "name", "message": "Write your name as in your passport."}]}
    fake.instead[f"POST {APPROVE}"] = [(422, "fix_answers", "Some answers need another look.", wrong)]

    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await person.press("enter", "enter", "a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("Nothing was sent. Some answers need another look.")
            assert on(person) == "name" and said(at(person, "name"), "problem") == "Write your name as in your passport."
            await person.press("enter")
            await person.type("Jane Doe Roe")
            await person.press("enter")
            assert not at(person, "name").query_one(".problem").display

    asyncio.run(run())


def test_an_approval_that_was_never_answered_is_looked_at_and_never_made_twice(home: Path, fake: FakeApi) -> None:
    fake.instead[f"POST {APPROVE}"] = ["done", DOWN]

    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await person.press("enter", "enter", "a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("Northwind Robotics: on its way.")

    asyncio.run(run())
    assert len(fake.called("POST", APPROVE)) == 1


def test_an_approval_nobody_knows_the_end_of_says_so_and_stays_on_the_screen(home: Path, fake: FakeApi) -> None:
    fake.instead[f"POST {APPROVE}"] = [DOWN]

    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await person.press("enter", "enter", "a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("it is not known yet whether this one went. It is not sent again by itself: look at it again in a minute.")
            assert isinstance(person.app.screen, ReviewScreen)

    asyncio.run(run())
    assert len(fake.called("POST", APPROVE)) == 1


def test_a_form_decided_elsewhere_meanwhile_is_left_and_the_list_says_how_it_stands(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            fake.move("app_1", "sending")
            await person.press("enter", "enter", "a")
            await person.on(Confirm)
            await person.press("enter")
            await person.until(lambda: not isinstance(person.app.screen, ReviewScreen | Confirm))
            await person.until(lambda: person.rows()[0][0] == "…")

    asyncio.run(run())


def test_questions_of_a_form_that_is_not_reviewed_are_answered_on_the_same_screen(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake, "needs_answers") as person:
            assert "2 answers needed before it can go." in person.reads() and "Nothing is submitted until you approve" not in person.reads()
            assert "Do you hold a driving licence? * needs your answer" in person.reads()
            await person.press("x")
            assert "These are questions only: leave them unanswered, and this application is not sent." in person.reads()
            await person.press("enter", "enter", "down", "enter")
            await person.type("Two months")
            await person.press("enter", "a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("Northwind Robotics: on its way.")

    asyncio.run(run())
    assert fake.called("POST", "/applications/app_1/answers") == [{"answers": [{"questionId": "q1", "value": "yes"}, {"questionId": "q2", "value": "Two months"}]}]
    assert not fake.called("PUT", DRAFT)


def test_a_form_that_cannot_be_read_says_why_and_escape_leaves(home: Path, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    fake.instead["GET /applications/app_1/review"] = [DOWN] * 4

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: person.app.session.waiting())
            await person.press("v")
            await person.sees("Cannot reach AIHawk. Check your internet connection and try again.")
            await person.press("a", "x")
            assert isinstance(person.app.screen, ReviewScreen)
            await person.press("escape")
            assert not isinstance(person.app.screen, ReviewScreen)

    asyncio.run(run())


def test_a_change_that_could_not_be_saved_says_so_and_goes_with_the_approval_all_the_same(home: Path, fake: FakeApi) -> None:
    fake.instead[f"PUT {DRAFT}"] = [DOWN] * 4

    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await person.press("enter", "enter")
            await person.sees("Your change is on this screen but not saved: Cannot reach AIHawk.")
            await person.press("a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("Northwind Robotics: on its way.")

    asyncio.run(run())
    assert fake.called("POST", APPROVE)[0]["edits"] == [{"fieldId": "start", "value": "right_away"}]


def test_the_keys_of_the_list_do_nothing_under_the_form_and_a_letter_typed_in_a_field_is_only_a_letter(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await person.press("space", "e", "s", "b", "k", "r")
            assert isinstance(person.app.screen, ReviewScreen) and not person.app.selected
            await go_to(person, "name")
            await person.press("enter", "end", "a", "x", "n", "q", "down")
            assert isinstance(person.app.focused, Line) and person.app.focused.value == "Jane Doeaxnq"

    asyncio.run(run())
    assert not fake.called("POST", APPROVE)


def test_the_words_of_a_company_are_shown_as_they_are(home: Path, fake: FakeApi) -> None:
    fake.jobs[0]["title"] = "[/x] Engineer"
    fake.add("lst_0", "needs_review")
    odd = "Pick [one] of [/these]"
    fake.forms["app_1"]["fields"].append(field("odd", odd, "single_select", None, options=[{"label": "[red]A[/red]", "value": "a"}, {"label": "[/]", "value": "b"}]))

    async def run() -> None:
        async with at_the_form(home, fake) as person:
            assert "[/x] Engineer" in person.reads() and odd in person.reads()
            await go_to(person, "odd")
            await person.press("enter")
            listed = person.app.screen.query_one(OptionList)
            assert str(listed.get_option_at_index(0).prompt) == "[red]A[/red]"
            await person.press("down", "enter")
            assert said(at(person, "odd"), "value") == "● [/]"

    asyncio.run(run())


def test_on_a_small_screen_the_field_with_the_cursor_is_always_in_sight(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake, size=(80, 24)) as person:
            for _ in range(9):
                await person.press("down")
            assert on(person) == "terms"
            await person.until(lambda: any("https://jobs.example.com/privacy" in line for line in person.drawn()))
            await person.foot("a Send", "esc Later")

    asyncio.run(run())


def test_a_form_reviewed_is_remembered_as_sent_once_it_went(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_form(home, fake) as person:
            await person.press("enter", "enter", "a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("on its way.")
            fake.move("app_1", "sent")
            await person.sees("Northwind Robotics: sent.")

    asyncio.run(run())
    (kept,) = Store(home / "data" / "jobs.db").sent()
    assert (kept.company, kept.status) == ("Northwind Robotics", "sent")
    assert "Northwind Robotics" in (home / "applied.csv").read_text(encoding="utf-8-sig")
