"""A page's scores: each posting read once, scored by how sure Jev is that the job is in line, and kept."""

from __future__ import annotations

import asyncio
import json
from collections.abc import Callable
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import httpx
import pytest
from openai import APIConnectionError, APIStatusError, APITimeoutError, AsyncOpenAI, AuthenticationError, InternalServerError, PermissionDeniedError

from aihawk import scored as scored_module
from aihawk import scoring as scoring_module
from aihawk.config import KEY_ENV
from aihawk.scored import ScoredSession
from aihawk.scoring import NOT_JUDGED, Posting
from fake_api import FakeApi

READ: list[Posting] = []


@pytest.fixture(autouse=True)
def values(monkeypatch: pytest.MonkeyPatch) -> dict[str, Any]:
    """How sure Jev is of each posting, by its company: half, unless a test says otherwise; None is no answer."""
    given: dict[str, Any] = {}
    READ.clear()

    async def scripted(client: Any, model: str, cv: str, jobs: list[Posting], asked: str, why: Any) -> list[Any]:
        READ.extend(jobs)
        if isinstance(given.get("raise"), Exception):
            raise given["raise"]
        return [given.get(job.company, 0.5) for job in jobs]

    monkeypatch.setattr(scored_module, "fits", scripted)
    monkeypatch.setattr(scored_module, "pdf_text", lambda data: "Jane Doe, Python for ten years")
    monkeypatch.setenv(KEY_ENV, "sk-orca-invented")
    return given


def page(home: Path, log: Callable[[str], None] = lambda line: None, work: Callable[[ScoredSession], Any] | None = None) -> dict[str, float]:
    """The first page read and scored; its scores."""

    async def run() -> dict[str, float]:
        session = ScoredSession(home)
        try:
            await session.refresh()
            jobs, _ = await session.next_page()
            await session.score(jobs, log)
            if work:
                await work(session)
            return dict(session.scores)
        finally:
            await session.close()

    return asyncio.run(run())


def test_the_score_is_jevs_certainty_from_1_to_5(home: Path, fake: FakeApi, values: dict[str, Any]) -> None:
    values.update({"Northwind Robotics": 1.0, "Harbor Analytics": 0.0, "Juniper Labs": 0.85})
    scores = page(home)
    assert (scores["lst_0"], scores["lst_1"], scores["lst_2"], scores["lst_3"]) == (5.0, 1.0, 4.4, 3.0)


def test_jev_reads_the_postings_whole_against_the_resume_of_the_account(home: Path, fake: FakeApi) -> None:
    page(home)
    assert len(READ) == 8 and READ[0].description.startswith("Northwind Robotics looks for") and READ[0].location == "Berlin, Germany"
    assert (home / "data" / "resume.txt").read_text(encoding="utf-8") == "Jane Doe, Python for ten years"


def test_a_job_scored_once_is_not_paid_for_again_and_a_new_resume_scores_them_all_again(home: Path, fake: FakeApi) -> None:
    page(home)
    READ.clear()
    page(home)
    assert READ == [] and len(fake.called("GET", "/resume")) == 1
    fake.resume = {"fileName": "New.pdf", "bytes": 10, "uploadedAt": "2027-01-01T00:00:00.000Z"}
    page(home)
    assert len(READ) == 8 and len(fake.called("GET", "/resume")) == 2


def test_a_posting_jev_gave_no_answer_for_has_no_score_and_is_said_once(home: Path, fake: FakeApi, values: dict[str, Any]) -> None:
    values["Harbor Analytics"] = None
    said: list[str] = []
    assert "lst_1" not in page(home, said.append)
    assert said == ["1 of 8 jobs have no score."]


def test_a_service_that_does_not_answer_leaves_the_jobs_with_no_score_and_says_so(home: Path, fake: FakeApi, values: dict[str, Any]) -> None:
    values.update(dict.fromkeys([job["company"] for job in fake.jobs], NOT_JUDGED))
    said: list[str] = []
    assert page(home, said.append) == {}
    assert said == ["8 of 8 jobs have no score. The AI service did not answer."]


def test_a_problem_of_the_account_is_raised_for_the_screen_and_no_job_is_set_aside(home: Path, fake: FakeApi, values: dict[str, Any]) -> None:
    refusal = httpx.Response(402, request=httpx.Request("POST", "https://api.orcarouter.ai/v1/systemone"))
    values["raise"] = APIStatusError("no credit", response=refusal, body=None)
    with pytest.raises(APIStatusError):
        page(home)
    values.pop("raise")
    assert len(page(home)) == 8


def test_a_failed_request_is_said_with_its_reason_and_the_others_are_scored(home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    def scripted_endpoint(request: httpx.Request) -> httpx.Response:
        if b"at Juniper Labs" in request.content:
            return httpx.Response(400, json={"error": {"message": "maximum context length exceeded", "code": "context_length_exceeded"}})
        body = json.loads(request.content)
        return httpx.Response(200, json={"answers": {name: {"type": "noul", "noul": 0.75} for name in body["questions"]}})

    # The real verdict, over a scripted endpoint: a posting too large to read alone is one failed verdict, not a crash.
    monkeypatch.setattr(scored_module, "fits", scoring_module.fits)
    transport = httpx.MockTransport(scripted_endpoint)
    monkeypatch.setattr(scored_module, "make_client", lambda config: AsyncOpenAI(api_key="sk-test", max_retries=0, http_client=httpx.AsyncClient(transport=transport)))
    said: list[str] = []
    scores = page(home, said.append)
    assert scores["lst_0"] == 4.0 and "lst_2" not in scores
    assert said == ["1 of 8 jobs have no score. The AI service did not accept the request."]


def test_a_posting_that_is_gone_is_scored_on_its_title(home: Path, fake: FakeApi) -> None:
    fake.instead["GET /jobs/lst_0"] = [(404, "job_not_found", "This job is no longer listed.")]
    assert len(page(home)) == 8 and READ[0].description == ""


def test_without_a_key_of_the_persons_nothing_is_read_and_a_score_made_elsewhere_still_shows(home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv(KEY_ENV)
    fake.jobs[0]["score"] = {"value": 4, "reason": "Python every day."}

    async def run() -> tuple[bool, float | None, float | None]:
        session = ScoredSession(home)
        await session.refresh()
        jobs, _ = await session.next_page()
        found = session.scoring(), session.score_of(jobs[0]), session.score_of(jobs[1])
        await session.close()
        return found

    assert asyncio.run(run()) == (False, 4, None)


REQUEST = httpx.Request("GET", "https://api.orcarouter.ai/v1/models")
REFUSED = AuthenticationError("no", response=httpx.Response(401, request=REQUEST), body=None)
FORBIDDEN = PermissionDeniedError("no", response=httpx.Response(403, request=REQUEST), body=None)
DOWN = InternalServerError("no", response=httpx.Response(503, request=REQUEST), body=None)


@pytest.mark.parametrize(("error", "kept"), [(REFUSED, False), (APIConnectionError(request=REQUEST), True), (DOWN, True), (APITimeoutError(request=REQUEST), True)])
def test_only_a_refusal_is_a_no_to_a_key_and_a_service_that_does_not_answer_never_blocks_it(home: Path, monkeypatch: pytest.MonkeyPatch, error: Exception, kept: bool) -> None:
    async def get(path: str, cast_to: type) -> Any:
        assert path == "/models"
        raise error

    monkeypatch.setattr(ScoredSession, "key_client", lambda self, key: SimpleNamespace(get=get))
    assert asyncio.run(ScoredSession(home).key_accepted("sk-orca-x")) is kept


@pytest.mark.parametrize(
    ("error", "listed", "wrong"),
    [
        (REFUSED, False, True),
        # The list takes the key: the call was refused for the account, not for the key.
        (REFUSED, True, False),
        # Only a 401 is asked about: any other failure never says the key is wrong.
        (FORBIDDEN, False, False),
        (DOWN, False, False),
    ],
)
def test_a_401_is_a_wrong_key_only_when_the_model_list_refuses_the_key_too(home: Path, monkeypatch: pytest.MonkeyPatch, error: Exception, listed: bool, wrong: bool) -> None:
    async def accepted(self: ScoredSession, key: str) -> bool:
        return listed

    monkeypatch.setattr(ScoredSession, "key_accepted", accepted)
    assert asyncio.run(ScoredSession(home).wrong_key(error)) is wrong


@pytest.mark.parametrize(("page", "empty"), [({"data": {"spendable_usd": 0}}, True), ({"data": {"spendable_usd": 0.5}}, False), ({"data": {"spendable_usd": None}}, False), ({"error": "no"}, False)])
def test_only_a_number_up_to_zero_on_the_balance_page_says_there_is_no_credit(home: Path, monkeypatch: pytest.MonkeyPatch, page: dict[str, Any], empty: bool) -> None:
    async def get(path: str, cast_to: type) -> Any:
        assert path == "/tools/balance"
        return page

    monkeypatch.setattr(ScoredSession, "key_client", lambda self, key: SimpleNamespace(get=get))
    assert asyncio.run(ScoredSession(home).has_no_credit("sk-orca-x")) is empty
