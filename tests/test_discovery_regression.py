"""Regression tests for job discovery, --rescore, location filtering, local pre-scoring,
temporary API failures, background scoring unpausing, and TUI fresh-opportunity views."""

from __future__ import annotations

import asyncio
from datetime import UTC, datetime
from pathlib import Path

import duckdb
import httpx
import pytest
from click.testing import CliRunner
from openai import AsyncOpenAI

from aihawk import cli as cli_module
from aihawk.config import DEFAULT_BASE_URL, Filters, Form, Node, Plan
from aihawk.database import Job, search_with_stats
from aihawk.rate_limit import LIMITER
from aihawk.scoring import NOT_JUDGED, fits, local_pre_score
from aihawk.session import Session
from aihawk.store import Store


def _write_parquet(path: Path, rows: list[tuple[str, str, str, str, str, datetime | None, int]]) -> None:
    conn = duckdb.connect()
    conn.execute(
        "CREATE TABLE p (company VARCHAR, title VARCHAR, location VARCHAR, country VARCHAR, url VARCHAR, posted_at TIMESTAMP, described INTEGER)"
    )
    conn.executemany("INSERT INTO p VALUES (?, ?, ?, ?, ?, ?, ?)", rows)
    conn.execute(f"COPY p TO '{path.as_posix()}' (FORMAT PARQUET)")
    conn.close()


class _FakeLibrary:
    def __init__(self, parquet_path: Path) -> None:
        self.parquet_path = parquet_path

    def view(self, connection: duckdb.DuckDBPyConnection) -> bool:
        connection.execute(
            f"CREATE OR REPLACE VIEW postings AS SELECT company, title, location, country, url, posted_at, (described = 1) AS described FROM read_parquet('{self.parquet_path.as_posix()}')"
        )
        return True


def test_rescore_preserves_failed_applications_and_resets_untried_jobs(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(cli_module, "default_home", lambda: tmp_path)
    store = Store(tmp_path / "data" / "jobs.db")
    store.add(Job("failed1", "Pavago", "AI Engineer", "Remote", "https://ex.com/1", "https://ex.com/1", ""))
    store.set_status("failed1", "failed", "Timed out")
    store.set_score("failed1", 5.0)
    # Restore failed status after set_score
    store.set_status("failed1", "failed", "Timed out")

    store.add(Job("submitted1", "Acme", "ML Engineer", "Delhi", "https://ex.com/2", "https://ex.com/2", ""))
    store.set_status("submitted1", "submitted", "Confirmed")

    store.add(Job("stale1", "Co", "Python Developer", "Noida", "https://ex.com/3", "https://ex.com/3", ""))
    store.set_score("stale1", 1.0)
    store.add(Job("passed1", "Co2", "NLP Engineer", "Gurgaon", "https://ex.com/4", "https://ex.com/4", ""))
    store.set_statuses(["passed1"], "passed_over")
    store.set_answer("email", "candidate@example.com")
    store.close()

    result = CliRunner().invoke(cli_module.main, ["--rescore"])
    assert result.exit_code == 0
    assert "Reset stale scores on 2 untried job(s)" in result.output

    reopened = Store(tmp_path / "data" / "jobs.db")
    assert reopened.get("failed1").status == "failed"  # type: ignore[union-attr]
    assert reopened.get("submitted1").status == "submitted"  # type: ignore[union-attr]
    assert reopened.get("stale1").status == "new" and reopened.get("stale1").score is None  # type: ignore[union-attr]
    assert reopened.get("passed1").status == "new" and reopened.get("passed1").score is None  # type: ignore[union-attr]
    assert reopened.answers()["email"] == "candidate@example.com"
    reopened.close()


def test_local_pre_score_keeps_target_roles_and_flexible_experience_and_rejects_senior() -> None:
    # Suitable jobs without "Junior" in title
    for title in (
        "AI Engineer",
        "Machine Learning Engineer",
        "Generative AI Engineer",
        "LLM Engineer",
        "NLP Engineer",
        "Python Developer",
        "FastAPI Backend Developer",
        "Software Developer",
    ):
        assert local_pre_score(Job("id", "Co", title, "Delhi", "u", "a", "Build AI APIs with Python.")) is None

    # 1-2 / 1-3 / 0-5 year ranges and unspecified experience must NOT be rejected
    assert local_pre_score(Job("id", "Co", "AI Engineer", "Delhi", "u", "a", "Requires 1-2 years of Python experience.")) is None
    assert local_pre_score(Job("id", "Co", "ML Engineer", "Noida", "u", "a", "1-3 years of experience with PyTorch.")) is None
    assert local_pre_score(Job("id", "Co", "Python Developer", "Delhi", "u", "a", "0-5 years experience.")) is None
    assert local_pre_score(Job("id", "Co", "Software Developer", "Delhi", "u", "a", "FastAPI, SQL, Docker.")) is None

    # Senior/Principal/Staff/Lead/Manager/Director titles and mandatory 4+ yrs must be deprioritized
    assert local_pre_score(Job("id", "Co", "Senior AI Engineer", "Delhi", "u", "a", "")) == 0.05
    assert local_pre_score(Job("id", "Co", "Principal ML Architect", "Delhi", "u", "a", "")) == 0.05
    assert local_pre_score(Job("id", "Co", "Staff Software Engineer", "Delhi", "u", "a", "")) == 0.05
    assert local_pre_score(Job("id", "Co", "Engineering Manager", "Delhi", "u", "a", "")) == 0.05
    assert local_pre_score(Job("id", "Co", "AI Engineer", "Delhi", "u", "a", "Minimum 5+ years of experience required.")) == 0.10


def test_indian_location_normalization_and_india_eligible_remote_filtering(tmp_path: Path) -> None:
    parquet_path = tmp_path / "jobs.parquet"
    now = datetime.now(UTC).replace(tzinfo=None)
    _write_parquet(
        parquet_path,
        [
            ("Co1", "AI Engineer", "Gurugram, Haryana", "India", "https://ex.com/1", now, 1),
            ("Co2", "Python Developer", "New Delhi", "IN", "https://ex.com/2", now, 1),
            ("Co3", "ML Engineer", "Remote", "", "https://ex.com/3", now, 1),
            ("Co4", "AI Engineer", "Remote - United States", "", "https://ex.com/4", now, 1),
            ("Co5", "LLM Engineer", "Remote, Europe", "EU", "https://ex.com/5", now, 1),
        ],
    )
    filters = Filters(
        include=("ai",),
        locations=("Delhi", "New Delhi", "Gurgaon", "India", "Remote"),
        cities=("Delhi", "New Delhi", "Gurgaon"),
        countries=("IN",),
        plan=Plan(nodes=(Node("ai", 1.0, (Form("AI Engineer"), Form("Python Developer"), Form("ML Engineer"), Form("LLM Engineer"))),)),
    )
    jobs, stats = search_with_stats(_FakeLibrary(parquet_path), filters, max_age_days=15)  # type: ignore[arg-type]
    urls = {job.url for job in jobs}
    assert "https://ex.com/1" in urls  # Gurugram matched Gurgaon + India normalized with IN
    assert "https://ex.com/2" in urls  # New Delhi + IN
    assert "https://ex.com/3" in urls  # Remote with no foreign restriction
    assert "https://ex.com/4" not in urls  # Remote - United States excluded
    assert "https://ex.com/5" not in urls  # Remote, Europe excluded
    assert stats.total_database_postings == 5
    assert stats.shortlisted_locally == 3


def test_temporary_gemini_api_failure_keeps_jobs_new_for_rescoring() -> None:
    client = AsyncOpenAI(
        base_url=DEFAULT_BASE_URL,
        api_key="AIza-test",
        max_retries=0,
        http_client=httpx.AsyncClient(
            transport=httpx.MockTransport(lambda req: httpx.Response(429, json={"error": {"message": "Rate limit exceeded"}}))
        ),
    )
    jobs = [Job("j1", "Co", "AI Engineer", "Delhi", "u", "a", "Python FastAPI")]
    result = asyncio.run(fits(client, "gemini-3.1-flash-lite", "CV", jobs, "AI Engineer in Delhi", lambda _: None, use_cache=False))
    assert result == [NOT_JUDGED]


def test_background_scoring_resumes_after_application_finishes() -> None:
    LIMITER.reset()

    async def scenario() -> list[str]:
        events: list[str] = []

        async def bg_task() -> None:
            async with LIMITER.slot("gemini-3.1-flash-lite", is_background=True):
                events.append("bg_ran")

        async with LIMITER.active_application():
            events.append("app_start")
            task = asyncio.create_task(bg_task())
            await asyncio.sleep(0.05)
            assert "bg_ran" not in events
            events.append("app_end")

        await task
        return events

    out = asyncio.run(scenario())
    assert out == ["app_start", "app_end", "bg_ran"]


def test_fresh_jobs_appear_and_history_is_preserved_in_store_and_session(tmp_path: Path) -> None:
    (tmp_path / "cv.md").write_text("# Candidate\nSoftware Developer\n", encoding="utf-8")
    session = Session(tmp_path)
    # 3 previously attempted jobs
    session.store.add(Job("old1", "Pavago", "AI Engineer", "Remote", "https://ex.com/o1", "https://ex.com/o1", ""))
    session.store.set_score("old1", 5.0)
    session.store.set_status("old1", "blocked", "closed")
    # 2 fresh scored jobs
    session.store.add(Job("new1", "FreshCo", "Applied AI Engineer", "Delhi", "https://ex.com/n1", "https://ex.com/n1", ""))
    session.store.set_score("new1", 4.6)
    session.store.add(Job("new2", "NextCo", "Python Developer", "Noida", "https://ex.com/n2", "https://ex.com/n2", ""))
    session.store.set_score("new2", 4.2)

    counters = session.discovery_counters()
    assert counters["previously_attempted"] == 1
    assert counters["scored_by_gemini"] == 2
    assert counters["fresh_available"] == 2

    fresh_only = [item.job.id for item in session.store.all() if item.status == "scored"]
    assert fresh_only == ["new1", "new2"]
    session.close()
