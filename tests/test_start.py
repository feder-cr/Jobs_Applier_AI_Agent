"""The start: who the person is, what they are told before anything of theirs is sent, and each question an application needs."""

from __future__ import annotations

import asyncio
import shutil
import sqlite3
from pathlib import Path
from typing import Any

import httpx
import pytest
from textual.screen import ModalScreen

from aihawk import steps as steps_module
from aihawk.screens import Choice, CodePrompt, Confirm, Form, SentList, TextPrompt
from fake_api import CODE, KEY, PDF, FakeApi
from person import Person, at_the_app
from test_before import OLD_SETTINGS

KEPT = (
    "Your resume, your details and your applications are kept by AIHawk, which fills in the companies' forms for you. "
    "The company gets its own form, as you read it, with the resume you chose."
)
CHANGED = (
    "It no longer fills in forms from this computer, and applying needs no AI key. Your resume, your details and your applications are now kept by "
    "AIHawk's service, which fills in the companies' forms for you."
)


@pytest.fixture
def pdf(tmp_path: Path) -> Path:
    path = tmp_path / "Jane-Doe.pdf"
    path.write_bytes(PDF)
    return path


@pytest.fixture
def empty(tmp_path: Path) -> Path:
    folder = tmp_path / "home"
    folder.mkdir()
    return folder


@pytest.fixture
def old(empty: Path) -> Path:
    """The folder of someone who used the version before this one, with a resume in PDF."""
    (empty / "aihawk.yaml").write_text(OLD_SETTINGS, encoding="utf-8")
    (empty / "cv.md").write_text("# Ada", encoding="utf-8")
    (empty / "key").write_text("sk-orca-invented", encoding="utf-8")
    cvs = empty / "data" / "cvs"
    cvs.mkdir(parents=True)
    (cvs / "original-cv.pdf").write_bytes(PDF)
    (cvs / "cv-name.txt").write_text("Ada-Example.pdf", encoding="utf-8")
    connection = sqlite3.connect(empty / "data" / "jobs.db")
    connection.executescript((Path(__file__).parent / "stores" / "v6.sql").read_text(encoding="utf-8"))
    connection.close()
    return empty


async def sign_in(person: Person) -> None:
    await person.on(Choice)
    await person.press("enter")
    await person.on(TextPrompt)
    await person.type("jane@example.com")
    await person.press("enter")
    await person.on(CodePrompt)
    await person.type(CODE)
    await person.press("enter")


def test_the_first_screen_says_what_it_is_what_it_costs_and_where_everything_goes(empty: Path, new: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(empty, size=(80, 24)) as person:
            await person.on(Choice)
            said = person.reads()
            assert "Looking at jobs is free, and so are your first 25 applications. After that, 100 applications for $6." in said
            assert KEPT in said
            assert "Sign in by email, and accept the terms" in said
            assert "Terms: https://example.com/terms Privacy: https://example.com/privacy" in said
            # All of it, on the smallest screen: the last line of the dialog is there to be read.
            assert any("Esc later" in line for line in person.drawn())
            # Nothing was sent to anyone but the question of what AIHawk offers.
            assert [call[:2] for call in new.calls] == [("GET", "/")]

    asyncio.run(run())


def test_a_new_person_goes_from_nothing_to_the_jobs(empty: Path, new: FakeApi, pdf: Path, tracked: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(steps_module, "computer_country", lambda: "US")
    new.suggestions = {"firstName": "Jane", "lastName": "Doe", "phone": "+13125550142", "titles": ["Backend Engineer"]}

    async def run() -> None:
        async with at_the_app(empty) as person:
            await sign_in(person)
            await person.on(TextPrompt)
            await person.type(str(pdf))
            await person.press("enter")
            await person.on(Form)
            # What the resume said is filled in, and the cursor is on the first line that is not.
            assert "Jane" in person.reads() and "+13125550142" in person.reads() and person.app.focused and person.app.focused.id == "email"
            await person.type("jane@example.com")
            # The country is the computer's; whether the person may work there is only asked.
            assert person.app.screen.query_one("#country").value == "United States"  # type: ignore[attr-defined]
            person.app.screen.query_one("#postalCode").value = "60601"  # type: ignore[attr-defined]
            person.app.screen.query_one("#authorized").value = "yes"  # type: ignore[attr-defined]
            await person.press("ctrl+s")
            await person.sees("Companies ask for both answers.")
            assert not new.called("PATCH", "/profile")
            assert person.app.focused and person.app.focused.id == "needsSponsorship"
            await person.press("n", "ctrl+s")
            await person.sees("What you look for")
            await person.press("ctrl+s")
            await person.until(lambda: person.rows(), "the jobs")
            assert person.heading() == "AIHawk · Backend Engineer | Page 1 · 25 applications left"

    asyncio.run(run())
    assert (empty / "account").read_text(encoding="utf-8") == KEY
    assert new.details["workAuthorizations"] == [{"country": "US", "authorized": True, "needsSponsorship": False}]
    steps = [event["properties"]["step"] for event in tracked if event["event"] == "start_step"]
    assert steps == [
        "sign_in_asked", "code_sent", "signed_in", "resume_asked", "resume_sent", "details_asked", "details_saved", "search_asked", "search_saved", "first_jobs",
    ]  # fmt: skip
    assert "jane" not in str([event["properties"] for event in tracked]).lower()


def test_each_thing_wrong_with_a_code_is_said_where_the_code_is_typed(empty: Path, new: FakeApi) -> None:
    new.instead["POST /sign-in/start"] = [(400, "invalid_email", "That is not an email address.")]

    async def run() -> None:
        async with at_the_app(empty) as person:
            await person.on(Choice)
            await person.press("enter")
            await person.on(TextPrompt)
            await person.type("jane@example")
            await person.press("enter")
            await person.sees("That is not an email address.")
            assert "jane@example" in person.reads()
            await person.press("enter")
            await person.on(CodePrompt)
            await person.type("00000000")
            await person.press("enter")
            await person.sees("That code is not right. 4 tries left.")
            # A new code, from the same place.
            await person.press("ctrl+r")
            await person.until(lambda: len(new.called("POST", "/sign-in/start")) == 3)
            await person.until(lambda: isinstance(person.app.screen, CodePrompt) and "tries left" not in person.reads())
            new.instead["POST /sign-in/verify"] = [(410, "code_expired", "That code is too old. Ask for a new one.")]
            await person.type(CODE)
            await person.press("enter")
            # Nothing more to do with that code: back to the address, with why.
            await person.until(lambda: "That code is too old." in person.reads() and not isinstance(person.app.screen, CodePrompt))
            await person.press("escape")
            await person.sees("Sign in to see the jobs and apply. Press k.")
            await person.foot("k Sign in")

    asyncio.run(run())
    assert not (empty / "account").exists()


def test_the_first_screen_names_no_price_while_packs_are_not_on_sale(empty: Path, new: FakeApi) -> None:
    new.packs_on_sale = False

    async def run() -> None:
        async with at_the_app(empty) as person:
            await person.sees("so are your first 25 applications. Packs are not on sale yet.")
            assert "$" not in person.reads()

    asyncio.run(run())


def test_when_too_many_people_signed_up_today_it_says_so_and_the_email_stays(empty: Path, new: FakeApi) -> None:
    new.instead["POST /sign-in/verify"] = [(429, "sign_up_limit", "Too many people signed up today. Try again tomorrow.")]

    async def run() -> None:
        async with at_the_app(empty) as person:
            await sign_in(person)
            await person.until(lambda: "Too many people signed up today." in person.reads() and not isinstance(person.app.screen, CodePrompt))
            assert "jane@example.com" in person.reads()

    asyncio.run(run())


def test_with_no_connection_the_start_says_so_and_k_tries_again(empty: Path, new: FakeApi) -> None:
    new.instead["GET /"] = [httpx.ConnectError("no route")] * 4

    async def run() -> None:
        async with at_the_app(empty) as person:
            await person.sees("Cannot reach AIHawk. Check your internet connection and try again. Press k to try again.")
            await person.press("k")
            await person.sees("Find jobs and apply from here")

    asyncio.run(run())


def test_everything_can_be_left_for_later_and_the_jobs_are_there_to_look_at(empty: Path, new: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(empty, size=(80, 24)) as person:
            await sign_in(person)
            await person.sees("Where is your resume?")
            await person.press("escape")
            await person.sees("What you look for")
            await person.press("escape")
            await person.until(lambda: person.rows(), "the jobs")
            assert person.heading().startswith("AIHawk · every job |")
            await person.foot("r Resume", ends="q Quit")
            # To apply, what was left is asked again, and nothing starts without it.
            await person.press("a")
            await person.sees("Where is your resume?")
            await person.press("escape")
            await person.sees("An application needs that first. Press a when you have it.")
            assert not new.called("POST", "/applications")

    asyncio.run(run())


# Someone who knew AIHawk before.


def test_someone_from_before_reads_what_changed_before_anything_of_theirs_is_sent(old: Path, new: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(old, size=(80, 24)) as person:
            await person.on(Choice)
            said = person.reads()
            assert "AIHawk works differently now" in said and CHANGED in said
            assert "Nothing has been sent yet, and what you sent before is not sent again." in said
            assert any("Esc later" in line for line in person.drawn())
            assert [call[:2] for call in new.calls] == [("GET", "/")]
            await sign_in(person)
            # Its resume is offered by the name they gave it, and goes only with their yes.
            await person.sees("Use the resume AIHawk has here, Ada-Example.pdf?")
            assert not new.called("PUT", "/resume")
            await person.press("enter")
            await person.on(Form)
            assert new.resume and new.resume["fileName"] == "Ada-Example.pdf"
            # What AIHawk knew fills in the form, and nothing of it was sent.
            assert "+49 30 23125 123" in person.reads() and "10115" in person.reads() and "Germany" in person.reads()
            assert not new.called("PATCH", "/profile")

    asyncio.run(run())
    assert (old / "key").read_text(encoding="utf-8") == "sk-orca-invented" and "sk-orca" not in str(new.calls)


def test_what_the_version_before_sent_can_be_read_without_signing_in(old: Path, new: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(old, size=(80, 24)) as person:
            await person.on(Choice)
            await person.press("escape")
            await person.until(lambda: "s Sent" in person.footer(), "the key in the footer")
            await person.press("s")
            await person.on(SentList)
            assert "sent and confirmed" in person.reads()
            await person.press("escape")
            await person.press("e", "a", "v")
            assert not isinstance(person.app.screen, ModalScreen) and [call[:2] for call in new.calls] == [("GET", "/")]

    asyncio.run(run())


@pytest.mark.parametrize("before", [False, True])
@pytest.mark.parametrize("size", [(80, 24), (80, 20), (60, 20), (80, 15)])
def test_whoever_accepts_the_terms_sees_where_they_are_in_a_small_window_too(old: Path, new: FakeApi, before: bool, size: tuple[int, int]) -> None:
    if not before:
        shutil.rmtree(old)
        old.mkdir()

    async def run() -> None:
        async with at_the_app(old, size=size) as person:
            await person.on(Choice)
            end = "After that, 100 applications for $6." if before else "with the resume you chose."
            always = "Sign in by email, and accept the terms Later Terms: https://example.com/terms Privacy: https://example.com/privacy ↑ ↓ choose · Enter picks · Esc later"
            assert person.dialog().endswith(always)
            await person.press("pagedown", "pagedown", "pagedown", "pagedown", "pagedown")
            assert person.dialog().endswith(f"{end} {always}")

    asyncio.run(run())


def test_with_nothing_sent_before_there_is_no_such_list_until_the_sign_in(empty: Path, new: FakeApi) -> None:
    async def run() -> None:
        async with at_the_app(empty) as person:
            await person.on(Choice)
            await person.press("escape")
            await person.sees("Sign in to see the jobs and apply. Press k.")
            await person.until(lambda: person.footer() == "k Sign in  q Quit")

    asyncio.run(run())


def test_someone_from_before_whose_key_is_there_already_is_told_once_all_the_same(old: Path, fake: FakeApi) -> None:
    (old / "account").write_text(KEY, encoding="utf-8")

    async def run() -> None:
        async with at_the_app(old) as person:
            await person.on(Confirm)
            assert "AIHawk works differently now" in person.reads() and CHANGED in person.reads()
            assert fake.calls == []
            await person.press("escape")
            await person.sees("Sign in to see the jobs and apply. Press k.")
            assert fake.calls == []
            await person.press("k")
            await person.on(Confirm)
            await person.press("enter")
            await person.until(lambda: person.rows(), "the jobs")
        async with at_the_app(old) as person:
            await person.until(lambda: person.rows(), "the jobs")

    asyncio.run(run())


def test_a_word_resume_from_before_is_asked_for_as_a_pdf_with_why_once(old: Path, new: FakeApi, pdf: Path) -> None:
    (old / "data" / "cvs" / "original-cv.pdf").rename(old / "data" / "cvs" / "original-cv.docx")
    (old / "data" / "cvs" / "cv-name.txt").write_text("Ada-Example.docx", encoding="utf-8")

    async def run() -> None:
        async with at_the_app(old) as person:
            await sign_in(person)
            await person.sees("needs your resume as a PDF now, because it goes to companies as it is: Ada-Example.docx is not one.")
            await person.press("escape")
            await person.on(Form)
            await person.press("escape")
            await person.until(lambda: person.rows(), "the jobs")
            await person.press("r")
            await person.sees("Where is your resume?")
            await person.type(str(pdf))
            await person.press("enter")
            await person.sees("Your resume is in your account: Jane-Doe.pdf.")

    asyncio.run(run())


def test_the_downloads_of_the_version_before_go_and_the_browser_that_holds_a_sign_in_is_asked_about(old: Path, fake: FakeApi) -> None:
    (old / "account").write_text(KEY, encoding="utf-8")
    (old / "data" / "library").mkdir()
    (old / "browser-profile").mkdir()

    async def run() -> None:
        async with at_the_app(old) as person:
            await person.on(Confirm)
            await person.press("enter")
            await person.until(lambda: person.rows(), "the jobs")
            await person.until(lambda: not (old / "data" / "library").exists())
            assert (old / "browser-profile").is_dir()
            await person.press("e")
            await person.sees("an earlier version signed in to your mail there: delete it")
            await person.press("end", "enter")
            await person.sees("Delete the browser AIHawk used before?")
            await person.press("escape")
            assert (old / "browser-profile").is_dir()
            await person.sees("What you look for")
            await person.press("end", "enter")
            await person.sees("Delete the browser AIHawk used before?")
            await person.press("enter")
            await person.until(lambda: not (old / "browser-profile").exists())

    asyncio.run(run())


# The resume.


def test_a_resume_the_account_has_is_not_asked_for_and_one_on_the_command_line_replaces_it(home: Path, fake: FakeApi, pdf: Path) -> None:
    other = pdf.with_name("New.pdf")
    shutil.copy(pdf, other)

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: person.rows(), "the jobs")
        assert not fake.called("PUT", "/resume")
        async with at_the_app(home, other) as person:
            await person.until(lambda: person.rows(), "the jobs")
        assert fake.resume and fake.resume["fileName"] == "New.pdf"

    asyncio.run(run())


def test_what_is_wrong_with_a_resume_is_said_in_the_question_which_keeps_the_path(home: Path, fake: FakeApi, tmp_path: Path, tracked: list[dict[str, Any]]) -> None:
    word = tmp_path / "cv.docx"
    word.write_bytes(b"PK")
    scan = tmp_path / "scan.pdf"
    scan.write_bytes(PDF)
    fake.resume = None

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.on(TextPrompt)
            await person.type("nothing.pdf")
            await person.press("enter")
            await person.sees("There is no file at that path.")
            await person.type(str(word))
            await person.press("enter")
            await person.sees("cv.docx is not a PDF")
            assert not fake.called("PUT", "/resume")
            fake.instead["PUT /resume"] = [(422, "resume_no_text", "This PDF has no text in it: it looks like a scan.")]
            await person.type(str(scan))
            await person.press("enter")
            await person.sees("it looks like a scan.")
            assert str(scan) in person.reads()

    asyncio.run(run())
    failed = [event["properties"] for event in tracked if event["properties"].get("step") == "resume_failed"]
    assert [(event["error"], event["kind"]) for event in failed] == [("ResumeNotPdf", ".docx"), ("ApiError resume_no_text", ".pdf")]
