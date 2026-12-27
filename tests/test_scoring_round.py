"""A page's scores: each posting read once, scored by the person's chosen plan, and kept. The plans themselves have their own tests."""

from __future__ import annotations

import asyncio
import json
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from aihawk import scored as scored_module
from aihawk.chatgpt import ChatGpt
from aihawk.claude import TROUBLE, ClaudeError
from aihawk.config import Config
from aihawk.scored import ScoredSession
from aihawk.store import Store
from fake_api import FakeApi
from fake_claude import FakeClaude
from fake_openai import FakeOpenAi

READ: list[dict[str, Any]] = []


@pytest.fixture(autouse=True)
def the_resume(monkeypatch: pytest.MonkeyPatch) -> None:
    READ.clear()
    monkeypatch.setattr(scored_module, "pdf_text", lambda data: "Jane Doe, Python for ten years")


@pytest.fixture
def on_claude(home: Path, claude_code: FakeClaude) -> FakeClaude:
    """The person chose their Claude plan for the scores, on another day."""
    Config(home).choose_plan("claude")
    return claude_code


def page(home: Path, log: Callable[[str], None] = lambda line: None) -> dict[str, float]:
    """The first page read and scored; its scores."""

    async def run() -> dict[str, float]:
        session = ScoredSession(home)
        try:
            await session.refresh()
            jobs, _ = await session.next_page()
            await session.score(jobs, log)
            return dict(session.scores)
        finally:
            await session.close()

    return asyncio.run(run())


def read(claude_code: FakeClaude) -> list[dict[str, Any]]:
    """The jobs Claude Code was given, in order."""
    return [job for run in claude_code.tasks() for job in json.loads(run["stdin"])["jobs"]]


def test_claude_reads_the_postings_whole_against_the_resume_of_the_account(home: Path, fake: FakeApi, on_claude: FakeClaude, tracked: list[dict[str, Any]]) -> None:
    scores = page(home)
    assert len(scores) == 8 and scores["lst_0"] == 5.0 and scores["lst_1"] == 4.0
    jobs = read(on_claude)
    assert len(jobs) == 8 and jobs[0]["description"].startswith("Northwind Robotics looks for") and jobs[0]["locations"] == ["Berlin, Germany"]
    assert (home / "data" / "resume.txt").read_text(encoding="utf-8") == "Jane Doe, Python for ten years"
    # The reasons are kept in the account, for the website; the makers hear only that it was a Claude plan.
    assert fake.scores["lst_0"] == {"value": 5, "reason": "You know what Northwind Robotics asks for."}
    (scored,) = [event["properties"] for event in tracked if event["event"] == "jobs_scored"]
    assert scored["scoring_model"] == "claude_plan"


def test_a_job_scored_once_is_not_read_again_and_a_new_resume_scores_them_all_again(home: Path, fake: FakeApi, on_claude: FakeClaude) -> None:
    page(home)
    page(home)
    assert len(read(on_claude)) == 8 and len(fake.called("GET", "/resume")) == 1
    fake.resume = {"fileName": "New.pdf", "bytes": 10, "uploadedAt": "2027-01-01T00:00:00.000Z"}
    page(home)
    assert len(read(on_claude)) == 16 and len(fake.called("GET", "/resume")) == 2


def test_a_plan_that_has_trouble_leaves_the_jobs_with_no_score_and_says_so_once(home: Path, fake: FakeApi, on_claude: FakeClaude) -> None:
    on_claude.set(lines=[{"type": "result", "subtype": "success", "is_error": True, "api_error_status": 529, "result": "API Error: 529 Overloaded"}])
    said: list[str] = []
    assert page(home, said.append) == {}
    assert said == [f"8 of 8 jobs have no score. {TROUBLE}"]


def test_signed_out_of_claude_code_it_says_where_to_mend_it(home: Path, fake: FakeApi, on_claude: FakeClaude) -> None:
    on_claude.set(signedIn=False)
    said: list[str] = []
    assert page(home, said.append) == {}
    assert said[0].endswith("then try again. Press e, then Scores.")


def test_a_posting_that_is_gone_is_scored_on_its_title(home: Path, fake: FakeApi, on_claude: FakeClaude) -> None:
    fake.instead["GET /jobs/lst_0"] = [(404, "job_not_found", "This job is no longer listed.")]
    assert len(page(home)) == 8 and read(on_claude)[0]["description"] == ""


def test_without_a_plan_nothing_is_read_and_a_score_made_elsewhere_still_shows(home: Path, fake: FakeApi) -> None:
    fake.jobs[0]["score"] = {"value": 4, "reason": "Python every day."}

    async def run() -> tuple[bool, float | None, float | None]:
        session = ScoredSession(home)
        await session.refresh()
        jobs, _ = await session.next_page()
        found = session.scoring(), session.score_of(jobs[0]), session.score_of(jobs[1])
        await session.close()
        return found

    assert asyncio.run(run()) == (False, 4, None)


def test_the_plan_chosen_here_gives_the_scores_and_chatgpt_is_the_one_of_who_never_chose(
    home: Path, fake: FakeApi, openai: FakeOpenAi, claude_code: FakeClaude, monkeypatch: pytest.MonkeyPatch
) -> None:
    account = ChatGpt(Config(home))
    openai.sign_in(account)
    assert len(page(home)) == 8 and len(openai.requests()) == 1 and not claude_code.tasks()
    Config(home).choose_plan("claude")
    Store(Config(home).store_file).forget_scores()
    assert len(page(home)) == 8 and len(openai.requests()) == 1 and len(claude_code.tasks()) == 1


def test_claude_chosen_but_not_installed_scores_nothing(home: Path, fake: FakeApi) -> None:
    Config(home).choose_plan("claude")
    assert page(home) == {}


def test_scores_an_earlier_version_gave_with_a_key_are_not_kept(home: Path, fake: FakeApi) -> None:
    store = Store(Config(home).store_file)
    store.add_scores({"lst_0": 4.4})
    store.set_state("scored_with", "")
    store.close()

    async def run() -> dict[str, float]:
        session = ScoredSession(home)
        await session.close()
        return dict(session.scores)

    assert asyncio.run(run()) == {}


def test_a_plan_error_of_any_kind_never_stops_the_page(home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch, on_claude: FakeClaude) -> None:
    async def refuses(self: Any, kind: str, data: dict[str, Any]) -> dict[str, Any]:
        raise ClaudeError("failed", "No.")

    monkeypatch.setattr(scored_module.Claude, "ask", refuses)
    said: list[str] = []
    assert page(home, said.append) == {} and said == ["8 of 8 jobs have no score. No."]


def test_one_part_is_asked_before_the_others_so_that_paid_extra_usage_is_not_used_for_all(
    home: Path, fake: FakeApi, on_claude: FakeClaude, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(scored_module, "MOST_JOBS", 2)
    overage = {"type": "rate_limit_event", "rate_limit_info": {"status": "rejected", "resetsAt": 4102444800, "isUsingOverage": True}}
    answer = {"scores": [{"listingId": "lst_0", "value": 3, "reason": "Maybe."}]}
    on_claude.set(lines=[overage, {"type": "result", "subtype": "success", "is_error": False, "result": "", "structured_output": answer}])
    said: list[str] = []
    assert page(home, said.append) == {"lst_0": 3.0} and len(on_claude.tasks()) == 1
    # Nor by a new start.
    assert page(home, said.append) == {"lst_0": 3.0} and len(on_claude.tasks()) == 1
    # A plan that pays is asked for the others at once.
    Config(home).claude_rest.unlink()
    on_claude.set(lines=None)
    assert len(page(home)) == 8 and len(on_claude.tasks()) == 5
