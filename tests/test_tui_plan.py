"""The app with the scores of the person's own ChatGPT plan or Claude plan: the sign-in, what they see of it, and what happens at its
limit."""

from __future__ import annotations

import asyncio
import contextlib
import json
import os
import sys
import time
from pathlib import Path
from typing import Any

import httpx
import pytest

from aihawk import claude, screens
from aihawk import scored as scored_module
from aihawk import steps as steps_module
from aihawk.chatgpt import USAGE_URL, ChatGpt
from aihawk.config import Config
from aihawk.scored import ScoredSession
from aihawk.screens import Choice, Confirm, JobDetails, Settings, Waiting
from fake_api import FakeApi, job
from fake_claude import FakeClaude, installed
from fake_openai import LIMIT, FakeOpenAi, refusal
from person import Person, at_the_app
from terminal import Terminal

ROOT = Path(__file__).resolve().parent.parent
RESPONSES = "/v1/responses"


@pytest.fixture(autouse=True)
def the_resume(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(screens.Waiting, "EVERY", 0.01)
    monkeypatch.setattr(scored_module, "pdf_text", lambda data: "Jane Doe, Python for ten years")


@pytest.fixture
def on_plan(home: Path, openai: FakeOpenAi) -> ChatGpt:
    """The person signed in to ChatGPT on another day."""
    account = ChatGpt(Config(home))
    openai.sign_in(account)
    return account


async def to_scores(person: Person) -> Any:
    """The question about the scores, from the list or from the settings."""
    if not isinstance(person.app.screen, Settings):
        await person.until(lambda: person.rows(), "the jobs")
        await person.press("e")
        await person.on(Settings)
    await person.press(*["down"] * 5, "enter")
    return await person.on(Choice)


def test_the_person_signs_in_and_sees_how_well_each_job_fits_and_why(home: Path, fake: FakeApi, openai: FakeOpenAi, opened: list[str], tracked: list[dict[str, Any]]) -> None:
    async def run() -> None:
        async with at_the_app(home, size=(120, 34)) as person:
            await to_scores(person)
            assert "Continue with ChatGPT (new)" in person.reads() and "AIHawk charges nothing for it" in person.reads()
            await person.press("enter")
            await person.on(Waiting)
            assert "ssh" not in person.reads()
            await openai.visit(opened[-1])
            await person.on(Confirm)
            assert "You're using your ChatGPT plan" in person.reads() and "Got it" in person.reads() and USAGE_URL in person.reads()
            await person.press("ctrl+o")
            assert opened[-1] == USAGE_URL
            await person.press("enter")
            await person.until(lambda: person.rows() and person.rows()[0][1] == "5.0", "the scores")
            assert [row[1] for row in person.rows()] == ["5.0", "5.0", "4.0", "4.0", "3.0", "3.0", "2.0", "1.0"]
            assert "Using ChatGPT plan" in person.heading()
            await person.press("i")
            await person.on(JobDetails)
            await person.sees("Fits your resume 5 of 5. You know what Northwind Robotics asks for.")

    asyncio.run(run())
    (request,) = openai.requests()
    sent = json.loads(request["input"][0]["content"])
    assert sent["resume"] == "Jane Doe, Python for ten years" and len(sent["jobs"]) == 8 and "Python" in sent["jobs"][0]["description"]
    assert len(fake.scores) == 8 and fake.scores["lst_0"] == {"value": 5, "reason": "You know what Northwind Robotics asks for."}
    # What the makers hear: that it was a ChatGPT plan, and nothing of whose or which model.
    (scored,) = [event["properties"] for event in tracked if event["event"] == "jobs_scored"]
    assert (scored["scoring_model"], scored["postings"], scored["answered"]) == ("chatgpt_plan", 8, 8)
    steps = [event["properties"]["step"] for event in tracked if event["event"] == "start_step"]
    assert "chatgpt_asked" in steps and "chatgpt_signed_in" in steps
    for told in (json.dumps(tracked), str(fake.calls)):
        assert not any(word in told for word in ("secret", "gpt-large", "user-jane", "oaiapp"))


def test_over_ssh_it_says_how_the_browser_gets_back(home: Path, fake: FakeApi, openai: FakeOpenAi, opened: list[str], monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("SSH_CONNECTION", "192.0.2.1 1 192.0.2.2 22")

    async def run() -> None:
        async with at_the_app(home) as person:
            await to_scores(person)
            await person.press("enter")
            waiting = await person.on(Waiting)
            port = waiting.link.split("127.0.0.1%3A")[1].split("%2F")[0]
            assert port.isdigit() and f"ssh -L {port}:127.0.0.1:{port} NAME" in person.reads() and not opened
            await openai.visit(waiting.link)
            await person.on(Confirm)

    asyncio.run(run())


def test_who_leaves_the_sign_in_or_says_no_has_the_list_as_it_was(home: Path, fake: FakeApi, openai: FakeOpenAi, opened: list[str], tracked: list[dict[str, Any]]) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await to_scores(person)
            await person.press("enter")
            await person.on(Waiting)
            await person.press("escape")
            await person.on(Settings)
            # Nobody listens any more.
            with pytest.raises(httpx.ConnectError):
                await openai.visit(opened[-1])
            openai.says = "no"
            await to_scores(person)
            await person.press("enter")
            await person.on(Waiting)
            await openai.visit(opened[-1])
            await person.on(Settings)
            assert "the answer in the browser was no" in person.log()
            await person.press("escape")
            assert len(person.rows()) == 8 and "ChatGPT" not in person.heading()

    asyncio.run(run())
    assert not openai.forms() and "ChatGptError failed" in json.dumps(tracked)


def test_only_the_page_looked_at_is_read_with_the_plan(home: Path, openai: FakeOpenAi, on_plan: ChatGpt, fake: FakeApi) -> None:
    fake.jobs = [job(number) for number in range(120)]

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: len(person.rows()) == 50, "a page")
            await person.pilot.pause(0.1)
            assert len(openai.requests()) == 5 and len(fake.called("GET", "/jobs")) == 1
            await person.press("right")
            await person.until(lambda: "Page 2" in person.heading(), "page 2")
            await person.pilot.pause(0.1)
            assert len(openai.requests()) == 10 and person.rows()[0][1] == "5.0"
            # Back and forth costs nothing.
            await person.press("left", "right")
            await person.pilot.pause(0.1)
            assert len(openai.requests()) == 10

    asyncio.run(run())


def test_at_the_limit_the_jobs_are_there_without_scores(home: Path, fake: FakeApi, openai: FakeOpenAi, on_plan: ChatGpt, opened: list[str]) -> None:
    fake.jobs = [job(number) for number in range(60)]
    openai.instead[RESPONSES] = [refusal(429, LIMIT)] * 5

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: person.rows(), "the jobs")
            assert "50 of 50 jobs have no score. Your ChatGPT plan is at its limit for now." in person.log()
            await to_scores(person)
            # The first thing there is where the limit is. The person may have raised it, so the next page tries again.
            await person.press("enter")
            await person.on(Settings)
            assert opened == [USAGE_URL]
            await person.press("escape", "right")
            await person.until(lambda: "Page 2" in person.heading(), "page 2")
            assert person.rows()[0][1] == "5.0"

    asyncio.run(run())


def test_a_sign_in_that_ended_is_said_with_the_way_back(home: Path, fake: FakeApi, openai: FakeOpenAi, on_plan: ChatGpt) -> None:
    openai.access.clear()
    openai.good.clear()

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: person.rows(), "the jobs")
            assert "not signed in to ChatGPT any more. Press e, then Scores." in person.log()
            await to_scores(person)
            assert "Continue with ChatGPT as jane@example.com (new)" in person.reads() and "Continue with another ChatGPT account" in person.reads()

    asyncio.run(run())


def test_the_person_chooses_the_model_and_signs_out(home: Path, fake: FakeApi, openai: FakeOpenAi, on_plan: ChatGpt) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await to_scores(person)
            await person.press("down", "enter")
            await person.sees("GPT Large, used now")
            assert "Hidden" not in person.reads()
            await person.press("down", "enter")
            await person.on(Settings)
            assert on_plan.model() == "gpt-small" and "GPT Small scores the jobs" in person.log()
            await to_scores(person)
            await person.press("down", "down", "enter")
            await person.on(Settings)
            assert "Signed out of ChatGPT." in person.log() and "off: use your ChatGPT or Claude plan" in person.reads()

    asyncio.run(run())
    assert not on_plan.signed_in() and len(openai.revoked) == 1


# The scores themselves.


def scores(home: Path, said: list[str]) -> dict[str, float]:
    async def run() -> dict[str, float]:
        session = ScoredSession(home)
        try:
            await session.refresh()
            jobs, _ = await session.next_page()
            await session.score(jobs, said.append)
            return dict(session.scores)
        finally:
            await session.close()

    return asyncio.run(run())


def test_what_was_read_before_the_trouble_stays_and_the_rest_is_read_the_next_time(home: Path, fake: FakeApi, openai: FakeOpenAi, on_plan: ChatGpt) -> None:
    fake.jobs = [job(number) for number in range(20)]
    openai.instead[RESPONSES] = [None, refusal(400, "context_length_exceeded")]
    said: list[str] = []
    assert len(scores(home, said)) == 10 and said == ["10 of 20 jobs have no score. ChatGPT gave no answer that can be used. Try again."]
    assert len(scores(home, said)) == 20 and len(openai.requests()) == 3 and len(said) == 1


def test_the_scores_are_here_also_when_the_account_does_not_take_them(home: Path, fake: FakeApi, openai: FakeOpenAi, on_plan: ChatGpt) -> None:
    fake.instead["PUT /scores"] = [(422, "invalid", "No.")]
    said: list[str] = []
    assert len(scores(home, said)) == 8 and said == []


# With Claude.


def test_the_person_chooses_claude_and_sees_how_well_each_job_fits_and_why(
    home: Path, fake: FakeApi, openai: FakeOpenAi, claude_code: FakeClaude, opened: list[str], tracked: list[dict[str, Any]]
) -> None:
    async def run() -> None:
        async with at_the_app(home, size=(120, 34)) as person:
            await to_scores(person)
            assert "Use Claude on this computer (new)" in person.reads()
            await person.press("down", "enter")
            await person.on(Confirm)
            assert "You're using your Claude plan" in person.reads() and "cannot open files, run commands or visit pages" in person.reads()
            await person.press("ctrl+o", "enter")
            await person.until(lambda: person.rows() and person.rows()[0][1] == "5.0", "the scores")
            assert "Using Claude plan" in person.heading()
            await person.press("i")
            await person.on(JobDetails)
            await person.sees("Fits your resume 5 of 5. You know what Northwind Robotics asks for.")

    asyncio.run(run())
    assert opened == [claude.USAGE_URL] and Config(home).chosen_plan() == "claude" and not openai.calls
    (task,) = claude_code.tasks()
    assert json.loads(task["stdin"])["resume"] == "Jane Doe, Python for ten years" and len(fake.scores) == 8
    (scored,) = [event["properties"] for event in tracked if event["event"] == "jobs_scored"]
    assert scored["scoring_model"] == "claude_plan"
    steps = [event["properties"]["step"] for event in tracked if event["event"] == "start_step"]
    assert "claude_asked" in steps and "claude_ready" in steps


def test_without_claude_code_it_says_where_to_get_it_and_looks_again(home: Path, fake: FakeApi, opened: list[str], tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await to_scores(person)
            await person.press("down", "enter")
            await person.on(Confirm)
            assert "Claude Code is not on this computer" in person.reads()
            await person.press("ctrl+o")
            assert opened[-1] == claude.INSTALL_URL
            await person.press("escape")
            await person.on(Settings)
            assert "Using Claude plan" not in person.heading() and Config(home).chosen_plan() == ""
            # Installed in the meantime, Enter finds it.
            await to_scores(person)
            await person.press("down", "enter")
            await person.on(Confirm)
            installed(tmp_path / "now", monkeypatch)
            await person.press("enter")
            await person.until(lambda: "You're using your Claude plan" in person.reads(), "Claude")

    asyncio.run(run())


def test_signed_out_claude_code_is_signed_in_in_claudes_own_way(home: Path, fake: FakeApi, claude_code: FakeClaude, monkeypatch: pytest.MonkeyPatch) -> None:
    claude_code.set(signedIn=False)
    put_aside: list[bool] = []

    @contextlib.contextmanager
    def suspended(self: Any) -> Any:
        put_aside.append(True)
        yield

    def signs_in() -> bool:
        claude_code.set(signedIn=True)
        return True

    async def run() -> None:
        async with at_the_app(home) as person:
            await to_scores(person)
            await person.press("down", "enter")
            await person.on(Confirm)
            assert "Sign in to Claude Code" in person.reads() and "AIHawk reads none of it" in person.reads()
            # In a terminal the app makes room for Claude's sign-in; where it cannot, the person is told how to do it themselves.
            await person.press("enter")
            await person.until(lambda: steps_module.CLAUDE_ELSEWHERE in person.log(), "the way to do it")
            monkeypatch.setattr(type(person.app), "suspend", suspended)
            monkeypatch.setattr(claude, "sign_in", signs_in)
            await to_scores(person)
            await person.press("down", "enter")
            await person.on(Confirm)
            await person.press("enter")
            await person.until(lambda: "You're using your Claude plan" in person.reads(), "Claude")

    asyncio.run(run())
    assert put_aside == [True] and claude_code.signed_in()


def test_on_claude_the_person_can_go_to_chatgpt(home: Path, fake: FakeApi, openai: FakeOpenAi, claude_code: FakeClaude, opened: list[str]) -> None:
    Config(home).choose_plan("claude")

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: person.rows() and person.rows()[0][1] == "5.0", "the scores")
            await to_scores(person)
            assert "Using Claude plan" in person.reads() and "Use ChatGPT instead" in person.reads()
            await person.press("down", "enter")
            await person.on(Waiting)
            await openai.visit(opened[-1])
            await person.on(Confirm)
            await person.press("enter")
            await person.until(lambda: "Using ChatGPT plan" in person.heading(), "ChatGPT")

    asyncio.run(run())
    assert Config(home).chosen_plan() == "chatgpt"


def test_on_claude_the_person_can_stop_using_it(home: Path, fake: FakeApi, openai: FakeOpenAi, claude_code: FakeClaude) -> None:
    Config(home).choose_plan("claude")

    async def run() -> None:
        async with at_the_app(home) as person:
            await person.until(lambda: person.rows() and person.rows()[0][1] == "5.0", "the scores")
            await to_scores(person)
            assert "Stop using Claude" in person.reads()
            await person.press("down", "down", "enter")
            await person.until(lambda: steps_module.CLAUDE_STOPPED in person.log(), "Claude stopped")

    asyncio.run(run())
    assert Config(home).chosen_plan() == "" and claude_code.signed_in()


def test_on_chatgpt_the_person_can_go_to_claude(home: Path, fake: FakeApi, openai: FakeOpenAi, on_plan: ChatGpt, claude_code: FakeClaude) -> None:
    async def run() -> None:
        async with at_the_app(home) as person:
            await to_scores(person)
            await person.press("down", "down", "down", "enter")
            await person.on(Confirm)
            await person.press("enter")
            await person.until(lambda: "Using Claude plan" in person.heading(), "Claude")

    asyncio.run(run())
    assert Config(home).chosen_plan() == "claude" and on_plan.signed_in()


@pytest.mark.skipif(sys.platform == "win32", reason="a terminal of Unix")
def test_closing_the_window_while_jobs_are_read_ends_the_app_and_claude_code_with_it(home: Path, claude_code: FakeClaude) -> None:
    Config(home).choose_plan("claude")
    claude_code.set(sleep=60)
    script = f"""
import shutil
from pathlib import Path
from aihawk import api, claude, scored, telemetry, tui
from fake_api import FakeApi
api.transport = FakeApi().transport
claude.executable = lambda: shutil.which("claude", path={str(claude_code.folder)!r})
scored.pdf_text = lambda data: "Jane Doe, Python for ten years"
tui.AIHawk(Path({str(home)!r})).run()
"""
    paths = os.pathsep.join(str(ROOT / name) for name in ("src", "tests"))
    with Terminal(sys.executable, "-c", script, folder=home, PYTHONPATH=paths, AIHAWK_DRY_RUN="1") as person:
        until = time.monotonic() + 20
        while not claude_code.tasks():
            assert time.monotonic() < until, person.said
            person.sees("")
            time.sleep(0.05)
        person.closes_the_window()
        with pytest.raises(ProcessLookupError):
            os.kill(claude_code.tasks()[0]["pid"], 0)
