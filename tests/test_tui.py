"""The app, driven key by key against a scripted API: the jobs a page at a time, applying, and the applications as they move."""

from __future__ import annotations

import asyncio
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import httpx
import pytest
from openai import APIConnectionError, APIStatusError, AuthenticationError
from textual.widgets import DataTable, Input

from aihawk import scored as scored_module
from aihawk import screens
from aihawk import tui as tui_module
from aihawk.config import KEY_ENV, KEY_URL
from aihawk.forms import DRAFTS
from aihawk.screens import Choice, Confirm, Form, Inbox, JobDetails, SendBatch, SentDetails, SentList, Settings, TextPrompt, Waiting
from aihawk.store import Store
from fake_api import ADDRESS, FakeApi, field, form, job, message
from person import Person, at_the_app

DOWN = httpx.ConnectError("no route")
REQUEST = httpx.Request("POST", "https://api.orcarouter.ai/v1/systemone")


@pytest.fixture(autouse=True)
def looks_at_once(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(screens.Waiting, "EVERY", 0.01)
    monkeypatch.setattr(tui_module, "SOON", 0.02)
    monkeypatch.setattr(tui_module, "SELDOM", 0.05)


@pytest.fixture
def sure(monkeypatch: pytest.MonkeyPatch) -> dict[str, Any]:
    """The person's own AI: how sure it is of a job, by the company; what it raises, under "raise"."""
    given: dict[str, Any] = {}

    async def fits(client: Any, model: str, cv: str, jobs: list[Any], asked: str, why: Any) -> list[Any]:
        given["asked"] = asked
        if "raise" in given:
            raise given["raise"]
        return [given.get(posting.company, 0.5) for posting in jobs]

    monkeypatch.setenv(KEY_ENV, "sk-orca-invented")
    monkeypatch.setattr(scored_module, "fits", fits)
    monkeypatch.setattr(scored_module, "pdf_text", lambda data: "Jane Doe, Python")
    return given


async def jobs_shown(person: Person) -> None:
    await person.until(lambda: person.rows(), "the jobs")


async def to_the_key(person: Person) -> None:
    """From the settings to the question for an OrcaRouter key."""
    await person.press(*["down"] * 5, "enter")
    await person.on(Choice)
    assert "Everything else works without." in person.reads()
    await person.press("down", "enter")
    await person.on(TextPrompt)


# The list.


def test_a_second_start_goes_straight_to_the_jobs_in_the_searchs_order_with_no_score_column(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            assert [row[1:] for row in person.rows()[:2]] == [["Northwind Robotics", "Backend Engineer", "Berlin, Germany"], ["Harbor Analytics", "Platform Engineer", "Berlin, Germany"]]
            assert person.heading() == "AIHawk · Backend Engineer · Berlin | Page 1 · 25 applications left"
            assert not isinstance(person.app.screen, Choice | TextPrompt | Form)

    asyncio.run(run())


def test_with_an_ai_of_their_own_a_page_is_scored_and_sorted_once(home: Path, fake: FakeApi, sure: dict[str, Any]) -> None:
    sure.update({"Maple Health": 0.95, "Juniper Labs": 0.8, "Harbor Analytics": None})

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            assert [row[1:3] for row in person.rows()[:3]] == [["4.8", "Maple Health"], ["4.2", "Juniper Labs"], ["3.0", "Northwind Robotics"]]
            # One it could not judge is there all the same, last.
            assert person.rows()[-1][1:3] == ["-", "Harbor Analytics"]
            assert "Backend Engineer" in sure["asked"] and "Berlin" in sure["asked"]

    asyncio.run(run())


@pytest.mark.parametrize(
    ("error", "words"),
    [
        (APIConnectionError(request=REQUEST), "8 of 8 jobs have no score. The AI service did not answer."),
        (APIStatusError("no credit", response=httpx.Response(402, request=REQUEST), body=None), "These jobs have no scores. Your OrcaRouter account has no credit yet."),
    ],
)
def test_scores_that_cannot_be_had_never_keep_the_jobs_from_the_person(home: Path, fake: FakeApi, sure: dict[str, Any], error: Exception, words: str) -> None:
    fake.jobs = [job(number) for number in range(120)]
    sure["raise"] = error

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.until(lambda: len(person.app.pages) == 2)
            assert person.rows()[0][1] == "Northwind Robotics"
            # Said once, and not again for the page after.
            assert person.log().count("score") == 1 if "no scores" not in words else person.log().count("no scores") == 1
            assert words.replace("8 of 8", "50 of 50") in person.log()

    asyncio.run(run())


def test_a_wrong_orcarouter_key_is_forgotten_and_said_and_the_account_is_not_touched(
    home: Path, fake: FakeApi, sure: dict[str, Any], monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.delenv(KEY_ENV)
    (home / "key").write_text("sk-orca-wrong", encoding="utf-8")
    sure["raise"] = AuthenticationError("no", response=httpx.Response(401, request=REQUEST), body=None)

    async def refused(self: Any, key: str) -> bool:
        return False

    monkeypatch.setattr(scored_module.ScoredSession, "key_accepted", refused)

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            assert "OrcaRouter refused the key, so AIHawk forgot it. Press e to paste a new one: the jobs have no scores until then." in person.log()

    asyncio.run(run())
    assert not (home / "key").exists() and (home / "account").exists()


def test_the_side_arrows_turn_the_pages_and_the_next_one_is_there_before_it_is_asked_for(home: Path, fake: FakeApi) -> None:
    fake.jobs = [job(number, company=f"Company {number:03d}") for number in range(120)]

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            assert len(person.rows()) == 50 and person.rows()[0][1] == "Company 000"
            await person.until(lambda: len(person.app.pages) == 2)
            assert len(fake.called("GET", "/jobs")) == 2
            await person.press("right")
            assert person.rows()[0][1] == "Company 050" and "Page 2" in person.heading()
            await person.until(lambda: len(person.app.pages) == 3)
            await person.press("right", "right")
            assert person.rows()[0][1] == "Company 100" and len(person.rows()) == 20
            await person.sees("No more jobs for this search.")
            await person.press("left", "left", "left")
            assert person.rows()[0][1] == "Company 000" and len(fake.called("GET", "/jobs")) == 3
            # Down on the last row stays on the page.
            await person.press("end", "down")
            assert "Page 1" in person.heading() and person.app.query_one(DataTable).cursor_row == 49

    asyncio.run(run())


def test_a_page_that_could_not_be_had_says_so_and_the_arrow_asks_again(home: Path, fake: FakeApi) -> None:
    fake.instead["GET /jobs"] = [DOWN] * 4

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.sees("Cannot reach AIHawk. Check your internet connection and try again. Press → to go on.")
            await person.press("right")
            await jobs_shown(person)

    asyncio.run(run())


def test_a_search_that_finds_nothing_says_what_to_change_and_a_place_nobody_knows_is_named(home: Path, fake: FakeApi) -> None:
    fake.jobs, fake.unknown_places = [], ["Atlantis"]

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.sees("No jobs found for this. Press e, then What you look for, to change it.")
            assert "AIHawk does not know Atlantis as a place." in person.log()

    asyncio.run(run())


def test_at_80_columns_the_location_gives_way_and_quit_is_on_the_footer_whatever_waits(home: Path, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")

    async def run() -> None:
        async with at_the_app(home, size=(80, 24)) as person:
            await jobs_shown(person)
            await person.foot("v Review", ends="q Quit")
            assert len(person.rows()[0]) == 3
            assert "1 to review · 25 left" in person.heading()
            fake.move("app_1", "sent")
            await person.foot("b Packs", hides="v Review", ends="q Quit")
            await person.pilot.resize_terminal(120, 30)
            await person.pilot.pause()
            await person.foot("b Packs")
            assert len(person.rows()[0]) == 4 and person.footer().count("b Packs") == 1

    asyncio.run(run())


def test_a_posting_whose_words_look_like_markup_is_shown_as_it_is(home: Path, fake: FakeApi) -> None:
    fake.jobs = [job(0, title="[/x] Engineer [red]", company="[b]Acme")]

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            assert person.rows()[0][1:3] == ["[b]Acme", "[/x] Engineer [red]"]
            await person.press("i")
            await person.on(JobDetails)
            await person.sees("[b]Acme looks for a [/x] Engineer [red].")

    asyncio.run(run())


def test_i_shows_the_posting_and_space_there_selects_it(home: Path, fake: FakeApi, opened: list[str]) -> None:
    fake.jobs[1]["url"] = "javascript:alert(1)"

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("i")
            await person.sees("Northwind Robotics looks for a Backend Engineer.")
            assert "Berlin, Germany · hybrid · Full time · €70k to €90k a year · posted Dec 20" in person.reads()
            await person.press("o", "space")
            assert person.rows()[0][0] == "●" and "1 selected" in person.heading()
            # An address that is not the web's is never opened.
            await person.press("o")
            assert opened == ["https://jobs.example.com/0"]

    asyncio.run(run())


def test_home_and_end_take_the_cursor_and_enter_selects_as_space_does(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("end", "enter", "home", "space")
            assert [index for index, row in enumerate(person.rows()) if row[0] == "●"] == [0, 7]
            await person.press("home", "enter")
            assert "1 selected" in person.heading()

    asyncio.run(run())


# Applying.


def test_apply_asks_once_with_the_list_and_what_it_uses_and_prepares_each_form_for_review(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("space", "space", "a")
            await person.on(SendBatch)
            said = person.reads()
            assert "Prepare 2 applications?" in said and "Uses 2 of your 25 applications." in said
            assert "1. Northwind Robotics: Backend Engineer 2. Harbor Analytics: Platform Engineer" in said
            assert "Nothing is submitted until you approve." in said
            assert not fake.called("POST", "/applications")
            await person.press("enter")
            await person.sees("2 applications started. AIHawk tells you when a form is ready to read. You can close AIHawk meanwhile.")
            assert person.rows()[0][0] == "…" and "selected" not in person.heading() and "23 applications left" in person.heading()

    asyncio.run(run())
    (body,) = fake.called("POST", "/applications")
    assert body["review"] is True and body["jobs"] == [{"listingId": "lst_0"}, {"listingId": "lst_1"}]


@pytest.mark.parametrize("size", [(80, 24), (60, 20), (80, 15)])
def test_what_happens_to_a_long_list_is_said_whole_in_a_small_window_too(home: Path, fake: FakeApi, size: tuple[int, int]) -> None:
    fake.jobs = [job(number) for number in range(30)]
    fake.left = {"free": 0, "paid": 30, "total": 30}

    async def run() -> None:
        async with at_the_app(home, size=size) as person:
            await jobs_shown(person)
            await person.press(*["space"] * 25, "a")
            await person.on(SendBatch)
            assert "Prepare 25 applications?" in person.dialog() and "esc Cancel" in person.dialog()
            assert f"Review: on. Each company's form is filled in, and you read it before it is sent. {DRAFTS}" in person.dialog()
            await person.press("v")
            assert "Review: off. Each company's form is filled in with your resume and your details, and sent in your name without showing it to you first." in person.dialog()
            # The list is what gives way, and it can be read to its end.
            assert "25. " not in person.dialog()
            await person.press("end")
            await person.until(lambda: "25. Northwind Robotics" in person.dialog(), "the end of the list")

    asyncio.run(run())


def test_sending_without_review_takes_a_choice_that_says_so_and_is_never_kept(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("a")
            await person.on(SendBatch)
            await person.press("v")
            assert "Send 1 application without review?" in person.reads() and "sent in your name without showing it to you first" in person.reads()
            await person.press("enter")
            await person.sees("1 application started. They are sent as soon as the forms are filled in.")
            await person.press("down", "a")
            await person.on(SendBatch)
            assert "Prepare 1 application?" in person.reads()

    asyncio.run(run())
    assert [body["review"] for body in fake.called("POST", "/applications")] == [False]


def test_escape_on_the_list_sends_nothing_and_the_selection_stays(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("space", "a")
            await person.on(SendBatch)
            await person.press("escape")
            await person.sees("Nothing was sent.")
            assert "1 selected" in person.heading()

    asyncio.run(run())
    assert not fake.called("POST", "/applications") and Store(home / "data" / "jobs.db").requests() == []


def test_a_job_with_an_application_is_skipped_and_one_that_failed_can_be_tried_again(home: Path, fake: FakeApi) -> None:
    fake.add("lst_0", "sent")
    fake.add("lst_1", "failed")

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: person.rows() and person.rows()[1][0] == "✗")
            assert person.rows()[0][0] == "✓"
            await person.press("a")
            await person.sees("Northwind Robotics: Backend Engineer: sent already, skipped.")
            assert not isinstance(person.app.screen, SendBatch)
            await person.press("down", "a")
            await person.on(SendBatch)
            assert "Harbor Analytics: Platform Engineer" in person.reads()

    asyncio.run(run())


def test_a_job_an_earlier_version_sent_is_marked_and_never_sent_again_under_another_link(home: Path, fake: FakeApi) -> None:
    import sqlite3

    (home / "data").mkdir()
    connection = sqlite3.connect(home / "data" / "jobs.db")
    connection.executescript((Path(__file__).parent / "stores" / "v6.sql").read_text(encoding="utf-8"))
    connection.close()
    fake.jobs[0]["url"] = "https://acme.wd5.myworkdayjobs.com/Careers/job/Munich/Backend-Engineer_R-7?source=board"

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            assert person.rows()[0][0] == "✓"
            await person.press("a")
            await person.sees("Northwind Robotics: Backend Engineer: sent and confirmed already, skipped.")

    asyncio.run(run())
    assert not fake.called("POST", "/applications")


def test_a_form_that_cannot_be_shown_first_goes_only_with_a_yes_of_its_own(home: Path, fake: FakeApi) -> None:
    fake.refused = {"lst_0": "not_reviewable", "lst_2": "job_closed"}

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("space", "space", "space", "a")
            await person.on(SendBatch)
            await person.press("enter")
            await person.on(Confirm)
            assert "This company's form cannot be shown before it is sent. Send without review? Northwind Robotics: Backend Engineer" in person.reads()
            assert "Juniper Labs: This one cannot go: job closed." in person.log()
            assert [body["review"] for body in fake.called("POST", "/applications")] == [True]
            await person.press("enter")
            await person.until(lambda: len(fake.called("POST", "/applications")) == 2)
            await person.sees("1 application started. They are sent as soon as the forms are filled in.")

    asyncio.run(run())
    asked, again = fake.called("POST", "/applications")
    assert again["review"] is False and again["jobs"] == [{"listingId": "lst_0"}] and again["requestId"] != asked["requestId"]


@pytest.mark.parametrize("size", [(80, 24), (60, 20), (80, 15)])
def test_that_question_says_what_enter_does_and_names_every_job_in_a_small_window_too(home: Path, fake: FakeApi, size: tuple[int, int]) -> None:
    fake.jobs = [{**job(number), "company": f"Company {number}"} for number in range(12)]
    fake.refused = {f"lst_{number}": "not_reviewable" for number in range(12)}

    async def run() -> None:
        async with at_the_app(home, size=size) as person:
            await jobs_shown(person)
            await person.press(*["space"] * 12, "a")
            await person.on(SendBatch)
            await person.press("enter")
            await person.on(Confirm)
            assert "Enter sends in your name, with your resume and your details · Esc leaves out" in person.dialog()
            await person.press("end")
            await person.until(lambda: "Company 11: " in person.dialog(), "the last of the jobs")
            assert "Enter sends in your name" in person.dialog()

    asyncio.run(run())


def test_escape_on_that_question_leaves_those_jobs_out(home: Path, fake: FakeApi) -> None:
    fake.refused = {"lst_0": "not_reviewable"}

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("a")
            await person.on(SendBatch)
            await person.press("enter")
            await person.on(Confirm)
            await person.press("escape")
            await person.until(lambda: not isinstance(person.app.screen, Confirm))

    asyncio.run(run())
    assert len(fake.called("POST", "/applications")) == 1 and fake.applications == {}


def test_an_answer_that_never_came_is_asked_about_and_the_same_request_is_finished(home: Path, fake: FakeApi) -> None:
    fake.instead["POST /applications"] = ["done", DOWN, DOWN, DOWN, DOWN]

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("a")
            await person.on(SendBatch)
            await person.press("enter")
            await person.on(Confirm)
            assert "AIHawk did not hear back about 1 application: Northwind Robotics" in person.reads()
            await person.press("enter")
            await person.sees("1 application started.")

    asyncio.run(run())
    assert len({body["requestId"] for body in fake.called("POST", "/applications")}) == 1 and len(fake.applications) == 1


def test_what_was_asked_before_a_crash_is_asked_about_at_the_next_start_and_never_sent_unasked(home: Path, fake: FakeApi) -> None:
    store = Store(home / "data" / "jobs.db")
    request = store.add_request([{"listingId": "lst_3", "title": "Engineer", "company": "Cobalt Freight"}], True)
    store.close()

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.on(Confirm)
            assert "AIHawk did not hear back about 1 application: Cobalt Freight" in person.reads()
            assert not fake.called("POST", "/applications")
            await person.press("enter")
            await person.sees("1 application started.")

    asyncio.run(run())
    assert fake.called("POST", "/applications")[0]["requestId"] == request.id
    store = Store(home / "data" / "jobs.db")
    assert store.requests() == []
    store.add_request([{"listingId": "lst_4", "title": "Engineer", "company": "Maple Health"}], True)
    store.close()

    async def leave() -> None:
        async with at_the_app(home) as person:
            await person.on(Confirm)
            await person.press("escape")
            await person.until(lambda: not isinstance(person.app.screen, Confirm))

    asyncio.run(leave())
    assert len(fake.called("POST", "/applications")) == 1 and Store(home / "data" / "jobs.db").requests() == []


def test_a_refusal_of_the_whole_batch_says_why_and_leaves_nothing_to_be_asked_later(home: Path, fake: FakeApi) -> None:
    fake.jobs = [job(number) for number in range(30)]
    fake.left = {"free": 0, "paid": 40, "total": 40}
    fake.instead["POST /applications"] = [(403, "on_hold", "Your account is on hold. Write to support.")]

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press(*["space"] * 30, "a")
            await person.on(SendBatch)
            await person.press("enter")
            await person.sees("Your account is on hold. Write to support.")

    asyncio.run(run())
    assert len(fake.called("POST", "/applications")) == 1 and Store(home / "data" / "jobs.db").requests() == []


def test_with_no_application_left_the_packs_come_first_and_paying_goes_on_to_the_list(home: Path, fake: FakeApi, opened: list[str], tracked: list[dict[str, Any]]) -> None:
    fake.left = {"free": 0, "paid": 0, "total": 0}

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("a")
            await person.on(Choice)
            assert "You have 0 applications left" in person.reads() and "Packs do not expire." in person.reads()
            assert "100 applications for $6 250 applications for $15 1,000 applications for $60" in person.reads()
            fake.looks = 10_000
            await person.press("down", "enter")
            await person.on(Waiting)
            assert "Pay in your browser: 250 applications for $15. https://pay.example.com/pur_1" in person.reads()
            assert opened == ["https://pay.example.com/pur_1"]
            fake.looks = 0
            await person.on(SendBatch)
            assert "Uses 1 of your 250 applications." in person.reads()

    asyncio.run(run())
    # That a pack was opened and paid is counted; which one, and for how much, is not.
    steps = [event["properties"] for event in tracked if event["properties"].get("step") in ("packs_seen", "checkout_opened", "pack_paid")]
    assert [step["step"] for step in steps] == ["packs_seen", "checkout_opened", "pack_paid"] and "250" not in str([{**step, "seconds": 0} for step in steps])


def test_while_packs_are_not_on_sale_it_says_so_with_what_is_left_and_opens_nothing(home: Path, fake: FakeApi, opened: list[str]) -> None:
    fake.packs_on_sale = False

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("b")
            await person.on(Confirm)
            assert person.reads() == "You have 25 applications left 25 free. An application uses one only when it is sent. Packs are not on sale yet. Esc goes back"
            await person.press("escape")
            # With none left, applying says the same, and nothing starts.
            fake.left = {"free": 0, "paid": 0, "total": 0}
            await person.press("a")
            await person.sees("You have 0 applications left An application uses one only when it is sent. Packs are not on sale yet.")
            await person.press("enter")
            assert person.app.screen is person.app.screen_stack[0]

    asyncio.run(run())
    assert opened == [] and not fake.called("POST", "/purchases") and not fake.called("POST", "/applications")


def test_over_ssh_the_payment_page_is_shown_and_no_browser_starts_over_the_app(home: Path, fake: FakeApi, opened: list[str], monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("SSH_CONNECTION", "10.0.0.1 22")
    fake.looks = 10_000

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("b")
            await person.on(Choice)
            await person.press("enter")
            await person.on(Waiting)
            assert "https://pay.example.com/pur_1" in person.reads()
            await person.press("escape")

    asyncio.run(run())
    assert opened == []


def test_the_first_application_makes_the_address_companies_write_to_and_m_reads_their_mail(home: Path, fake: FakeApi) -> None:
    fake.address = None
    fake.messages = [message(1, text="Thank you.\n\n[/b] We read [red]every[/red] application."), message(2, fromName=None, subject=None, preview="Your code is 123456")]

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.foot(hides="m Mail")
            await person.press("m")
            await person.sees("No mail yet. The address companies write to is made with your first application.")
            await person.press("a")
            await person.on(SendBatch)
            await person.press("enter")
            await person.until(lambda: "m Mail" in person.footer(), "the key in the footer")
            await person.press("m")
            await person.sees("Your code is 123456")
            assert ADDRESS in person.reads()
            await person.press("enter")
            # A company's words are shown as they are, and are never markup.
            await person.sees("[/b] We read [red]every[/red] application.")
            assert "Northwind Robotics <jobs@northwind.example.com>" in person.reads()
            await person.press("escape", "escape", "e", "down", "down", "down")
            # The same from the settings.
            await person.press("enter")
            await person.on(Inbox)

    asyncio.run(run())


def test_more_jobs_than_applications_left_takes_the_first_ones_and_says_so(home: Path, fake: FakeApi) -> None:
    fake.left = {"free": 2, "paid": 0, "total": 2}

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("space", "space", "space", "a")
            await person.on(SendBatch)
            assert "Uses 2 of your 2 applications." in person.reads() and "Juniper" not in person.reads()
            await person.press("enter")
            await person.sees("2 applications started.")
            assert "so these are the first of the 3 jobs you selected" in person.log() and "1 selected" in person.heading()

    asyncio.run(run())


def test_a_dry_run_goes_all_the_way_and_sends_nothing(home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch, tracked: list[dict[str, Any]]) -> None:
    monkeypatch.setenv("AIHAWK_DRY_RUN", "1")
    fake.add("lst_1", "needs_review")
    fake.forms["app_1"]["fields"] = [field("name", "Full name", value="Jane Doe")]

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            assert "This is a trial, because AIHAWK_DRY_RUN is set: nothing is sent and nothing is bought." in person.log()
            await person.press("a")
            await person.on(SendBatch)
            await person.press("enter")
            await person.sees("This is a dry run: nothing was sent.")
            await person.press("b")
            await person.on(Choice)
            await person.press("enter")
            await person.until(lambda: person.log().count("This is a dry run: nothing was sent.") == 2)
            await person.until(lambda: person.app.session.waiting())
            await person.press("v")
            await person.sees("Full name")
            await person.press("a")
            await person.on(Confirm)
            await person.press("enter")
            await person.sees("This is a dry run: nothing was sent.")

    asyncio.run(run())
    assert [call[:2] for call in fake.calls if call[0] != "GET"] == [] and tracked == []


# The applications on their way.


def test_an_application_is_followed_wherever_it_was_started_and_each_move_is_said_once(home: Path, fake: FakeApi) -> None:
    fake.add("lst_0")

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: person.rows() and person.rows()[0][0] == "…")
            # On the website, or by the person's agent, while the app is open.
            fake.add("lst_1", "needs_review")
            await person.until(lambda: person.rows()[1][0] == "!")
            assert "1 to review" in person.heading()
            fake.move("app_1", "needs_review")
            await person.sees("Northwind Robotics: the form is filled in. Press v to read it.")
            fake.move("app_1", "sending")
            fake.move("app_2", "failed")
            await person.sees("Harbor Analytics: not sent. The company closed this job before the application was sent.")
            fake.move("app_1", "sent")
            await person.sees("Northwind Robotics: sent.")
            assert person.rows()[0][0] == "✓" and person.rows()[1][0] == "✗"
            assert person.log().count("Northwind Robotics: sent.") == 1

    asyncio.run(run())


def test_what_moved_while_aihawk_was_closed_is_said_at_the_next_start(home: Path, fake: FakeApi) -> None:
    fake.add("lst_0")

    async def first() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: person.rows() and person.rows()[0][0] == "…")

    async def second() -> None:
        async with at_the_app(home) as person:
            await person.sees("Northwind Robotics: the form is filled in. Press v to read it.")
            await person.sees("1 application waits for you. Press v.")

    asyncio.run(first())
    fake.move("app_1", "needs_review")
    asyncio.run(second())


def test_a_look_that_fails_is_made_again_and_says_nothing(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            fake.instead["GET /applications"] = [DOWN] * 4
            fake.add("lst_0", "sent")
            await person.until(lambda: person.rows()[0][0] == "✓")
            assert "Cannot reach" not in person.log()

    asyncio.run(run())


def test_a_key_the_api_no_longer_takes_is_forgotten_and_nothing_of_the_person_stays_on_the_screen(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            # Removed on the website.
            fake.key = "ahk_another"
            await person.sees("You are signed out. Sign in again.")
            await person.sees("Sign in to see the jobs and apply. Press k.")
            assert person.rows() == [] and not (home / "account").exists()
            assert person.heading() == "AIHawk | "
            await person.foot(hides="a Apply")
            await person.press("k")
            await person.sees("Sign in by email")

    asyncio.run(run())


def test_a_key_of_the_environment_that_is_no_longer_good_is_named(home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("AIHAWK_KEY", "ahk_revoked")
    words = "The key in AIHAWK_KEY is no longer good. Remove or replace it, and start AIHawk again."

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: words in person.log() and words in person.reads())
            await person.press("k")
            await person.until(lambda: person.log().count(words) == 2)
            assert "Sign in again" not in person.log() and "Press k" not in person.reads() and (home / "account").exists()

    asyncio.run(run())


def test_your_files_opens_the_folder_and_where_no_window_can_open_says_where_it_is(home: Path, fake: FakeApi, opened: list[str], monkeypatch: pytest.MonkeyPatch) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("e")
            await person.on(Settings)
            await person.press("end", "enter")
            await person.until(lambda: opened == [home.as_uri()], "the folder")
            assert str(home) not in person.log()
            monkeypatch.setenv("SSH_CONNECTION", "192.0.2.1 1 192.0.2.2 22")
            await person.on(Settings)
            await person.press("end", "enter")
            await person.sees(str(home))
            assert len(opened) == 1

    asyncio.run(run())


def test_s_lists_every_application_what_waits_first_and_shows_one_in_full(home: Path, fake: FakeApi) -> None:
    import sqlite3

    (home / "data").mkdir()
    connection = sqlite3.connect(home / "data" / "jobs.db")
    connection.executescript((Path(__file__).parent / "stores" / "v6.sql").read_text(encoding="utf-8"))
    connection.close()
    fake.add("lst_0", "needs_review")
    fake.add("lst_1", "sent")
    fake.add("lst_2", "failed")

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.until(lambda: len(person.app.session.applications) == 3)
            await person.press("s")
            listed = (await person.on(SentList)).query_one(DataTable)
            rows = [[str(cell) for cell in listed.get_row_at(row)] for row in range(listed.row_count)]
            assert [(row[1], row[3]) for row in rows[:3]] == [("Northwind Robotics", "! ready to review"), ("Juniper Labs", "✗ not sent"), ("Harbor Analytics", "✓ sent")]
            # What an earlier version did from this computer comes after, and Acme was sent by one.
            assert ("Acme", "✓ sent and confirmed") in [(row[1], row[3]) for row in rows[3:]] and len(rows) == 8
            await person.press("down", "down", "enter")
            await person.on(SentDetails)
            await person.sees("Full name")
            assert "Platform Engineer Harbor Analytics" in person.reads() and "Jane Doe" in person.reads()
            await person.press("escape", "up", "enter")
            await person.sees("The company closed this job before the application was sent.")
            assert "It did not use one of your applications." in person.reads()

    asyncio.run(run())


def test_s_with_nothing_tried_says_how_to_apply(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("s")
            await person.sees("No applications yet. Select jobs with space, then press a.")

    asyncio.run(run())


def test_a_key_pressed_while_applications_are_being_started_does_not_break_them_off(home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            session, going = person.app.session, asyncio.Event()
            finish = session.finish

            async def slow(request: Any) -> Any:
                await going.wait()
                return await finish(request)

            monkeypatch.setattr(session, "finish", slow)
            await person.press("a")
            await person.on(SendBatch)
            await person.press("enter")
            await person.sees("Starting 1 application…")
            await person.press("s")
            await person.sees("One moment…")
            going.set()
            await person.sees("1 application started.")

    asyncio.run(run())


# The settings.


def test_what_to_look_for_changes_in_the_settings_and_the_jobs_are_listed_anew(home: Path, fake: FakeApi, sure: dict[str, Any]) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("space", "e")
            await person.on(Settings)
            assert "Backend Engineer · Berlin" in person.reads() and "Jane-Doe.pdf" in person.reads() and ADDRESS in person.reads()
            await person.press("enter")
            await person.on(Form)
            person.app.screen.query_one("#postedWithinDays", Input).value = "sixty"
            await person.press("ctrl+s")
            await person.sees("Type a whole number of days, from 1 to 30.")
            person.app.screen.query_one("#postedWithinDays", Input).value = "7"
            person.app.screen.query_one("#titles", Input).value = "Data Engineer"
            await person.press("ctrl+s")
            await person.until(lambda: person.heading().startswith("AIHawk · Data Engineer · Berlin | Page 1") and person.rows())
            assert "selected" not in person.heading() and "Data Engineer" in sure["asked"]

    asyncio.run(run())
    assert fake.search["postedWithinDays"] == 7


def test_what_the_api_finds_wrong_with_the_details_is_said_on_the_line_it_is_about(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("e", "down", "down", "enter")
            await person.on(Form)
            person.app.screen.query_one("#postalCode", Input).value = "60x"
            await person.press("ctrl+s")
            await person.sees("This is not a postal code of that country.")
            assert person.app.focused and person.app.focused.id == "postalCode"
            person.app.screen.query_one("#postalCode", Input).value = "60602"
            await person.press("ctrl+s")
            await person.on(Settings)

    asyncio.run(run())
    assert fake.details["postalCode"] == "60602"


def test_a_key_for_the_scores_is_given_in_the_settings_and_the_jobs_are_scored(home: Path, fake: FakeApi, sure: dict[str, Any], monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv(KEY_ENV)
    accepted = {"sk-orca-good"}

    async def tried(self: Any, key: str) -> bool:
        return key in accepted

    monkeypatch.setattr(scored_module.ScoredSession, "key_accepted", tried)

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("e")
            await person.sees("off: use your ChatGPT plan (new), or a key")
            await to_the_key(person)
            await person.type("sk-orca-bad")
            assert "sk-orca-bad" not in person.reads()
            await person.press("enter")
            await person.sees("OrcaRouter did not accept that key. Check it and paste it again.")
            await person.type("sk-orca-good")
            await person.press("enter")
            await person.until(lambda: person.rows() and person.rows()[0][1] == "3.0", "the scores")

    asyncio.run(run())
    assert (home / "key").read_text(encoding="utf-8") == "sk-orca-good" and "sk-orca" not in str(fake.calls)


def test_the_key_question_opens_orcarouter_and_a_key_whose_account_is_empty_says_so_until_there_is_credit(
    home: Path, fake: FakeApi, sure: dict[str, Any], opened: list[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.delenv(KEY_ENV)
    left = [0, 0.0, 3.5]

    async def balance(path: str, cast_to: type) -> dict[str, Any]:
        return {"success": True, "data": {"wallet_usd": 9, "spendable_usd": left.pop(0)}} if path == "/tools/balance" else {}

    monkeypatch.setattr(scored_module.ScoredSession, "key_client", lambda self, key: SimpleNamespace(get=balance))

    async def run() -> None:
        async with at_the_app(home, size=(80, 24)) as person:
            await jobs_shown(person)
            await person.press("e")
            await to_the_key(person)
            assert "Ctrl+O opens it in your browser" in person.reads()
            await person.press("ctrl+o")
            await person.type("sk-orca-new")
            await person.press("enter")
            for _ in range(2):
                await person.on(Confirm)
                assert "This key works, but its OrcaRouter account has no credit yet." in person.reads()
                await person.press("enter")
                await person.until(lambda: not isinstance(person.app.screen, Confirm) or len(left) == 1)
            await person.until(lambda: person.rows() and person.rows()[0][1] == "3.0", "the scores")

    asyncio.run(run())
    assert opened == [KEY_URL] and left == []


def test_an_empty_account_at_orcarouter_never_keeps_the_person_from_going_on(home: Path, fake: FakeApi, sure: dict[str, Any], monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv(KEY_ENV)

    async def empty(path: str, cast_to: type) -> dict[str, Any]:
        return {"success": True, "data": {"spendable_usd": 0}}

    monkeypatch.setattr(scored_module.ScoredSession, "key_client", lambda self, key: SimpleNamespace(get=empty))

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("e")
            await to_the_key(person)
            await person.type("sk-orca-new")
            await person.press("enter")
            await person.on(Confirm)
            await person.press("escape")
            await jobs_shown(person)
            assert not isinstance(person.app.screen, Confirm)

    asyncio.run(run())
    assert (home / "key").exists()


def test_ctrl_c_on_a_key_never_copies_it(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("e")
            await to_the_key(person)
            await person.type("sk-orca-new")
            await person.press("shift+home", "ctrl+c")
            assert "sk-orca" not in person.app.clipboard

    asyncio.run(run())


def test_signing_out_asks_once_and_takes_the_list_away(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("e", *["down"] * 6, "enter")
            await person.sees("Sign jane@example.com out of this computer?")
            await person.press("enter")
            await person.sees("Sign in to see the jobs and apply. Press k.")
            assert person.rows() == []

    asyncio.run(run())
    assert fake.called("DELETE", "/keys/current") and not (home / "account").exists()


# Leaving, and what nobody foresaw.


def test_ctrl_c_copies_what_is_selected_and_stays_and_with_nothing_selected_it_leaves(home: Path, fake: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("e", "enter")
            await person.on(Form)
            await person.press("home", "shift+end", "ctrl+c")
            assert person.app.clipboard == "Backend Engineer" and person.app.is_running
            await person.press("escape", "ctrl+c")
        assert not person.app.is_running

    asyncio.run(run())


def test_quitting_with_applications_on_their_way_asks_nothing_since_they_go_on(home: Path, fake: FakeApi) -> None:
    fake.add("lst_0")

    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("q")
        assert not person.app.is_running

    asyncio.run(run())


def test_an_unexpected_error_says_where_the_details_are_and_shows_none_of_them(home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)

            async def broken() -> None:
                raise KeyError("Jane Doe's secret")

            monkeypatch.setattr(person.app, "ask_pack", broken)
            await person.press("b")
            await person.sees("Something went wrong. Try again in a moment. Details are in errors.log.")
            assert "secret" not in person.log()

    asyncio.run(run())
    assert "Jane Doe's secret" in (home / "data" / "errors.log").read_text(encoding="utf-8")


def test_no_event_carries_anything_about_the_person_the_job_or_the_company(home: Path, fake: FakeApi, sure: dict[str, Any], tracked: list[dict[str, Any]]) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await jobs_shown(person)
            await person.press("a")
            await person.on(SendBatch)
            await person.press("enter")
            await person.sees("1 application started.")
            fake.move("app_1", "sent")
            await person.sees("Northwind Robotics: sent.")
            # Why the API refused a whole batch is about applications too.
            fake.instead["POST /applications"] = [(403, "on_hold", "Applying is on hold for this account.")]
            await person.press("down", "a")
            await person.on(SendBatch)
            await person.press("enter")
            await person.sees("Applying is on hold for this account.")

    asyncio.run(run())
    assert {event["event"] for event in tracked} == {"app_started", "start_step", "search", "jobs_scored", "app_closed"}
    said = str([event["properties"] for event in tracked]).lower()
    for private in ("jane", "northwind", "backend", "berlin", "lst_", "app_1", "ahk_", "example.com", "sent", "on_hold"):
        assert private not in said
    # The id that counts computers is for the counters: the API never hears it.
    assert tracked[0]["distinct_id"] not in str(fake.calls)


def test_the_form_the_tests_play_has_one_of_each_kind() -> None:
    assert {item["kind"] for item in form()} == {"text", "email", "file", "single_select", "multi_select", "boolean", "textarea", "checkbox"}
