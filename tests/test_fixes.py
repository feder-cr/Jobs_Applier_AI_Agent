"""Automated tests for SmartRecruiters shadow DOM adapter, watchdog, Gemini rate limiter,
quota classification, diagnostic logging, job ranking/invalidation, and manual takeover."""

from __future__ import annotations

import asyncio
import json
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import httpx
import pytest
from openai import RateLimitError

from aihawk import apply as apply_module
from aihawk import diagnostics, rate_limit
from aihawk.config import DRY_RUN_ENV, Config
from aihawk.database import Job
from aihawk.llm import make_client, quota_exhausted
from aihawk.profile import extract_structured_cv, format_structured_cv
from aihawk.rate_limit import LIMITER, classify_quota_error, execute_with_retries, retry_delay
from aihawk.scoring import local_pre_score
from aihawk.smartrecruiters import build_find_add_js, click_section_add, is_valid_viewport_point
from aihawk.store import Store


@pytest.fixture(autouse=True)
def clean_limiter_and_diagnostics() -> None:
    LIMITER.reset()
    diagnostics.reset()


def test_smartrecruiters_js_is_readonly_and_avoids_nonexistent_sr_oneclick_form() -> None:
    js = build_find_add_js("Experience")
    assert "sr-oneclick-form" not in js
    assert ".click(" not in js
    assert "scrollIntoView" not in js
    assert "walker.nextNode()" not in js


def test_smartrecruiters_click_section_add_detects_experience_and_education_expansion() -> None:
    calls: list[tuple[str, dict[str, Any]]] = []
    expanded = False

    class MockBrowser:
        async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
            nonlocal expanded
            args = arguments or {}
            calls.append((name, args))
            if name == "browser_evaluate":
                expr = args.get("expression", "")
                if "candidates.sort" in expr:
                    if "Education" in expr:
                        payload = {
                            "section": "Education",
                            "text": "Add",
                            "x": 420,
                            "y": 510,
                            "inViewport": True,
                            "viewport": {"width": 1280, "height": 800},
                        }
                    else:
                        payload = {
                            "section": "Experience",
                            "text": "Add",
                            "x": 420,
                            "y": 380,
                            "inViewport": True,
                            "viewport": {"width": 1280, "height": 800},
                        }
                    return SimpleNamespace(isError=False, content=[SimpleNamespace(text=json.dumps(payload))])
                count = 12 if expanded else 8
                return SimpleNamespace(isError=False, content=[SimpleNamespace(text=json.dumps({"headings": 1, "inputs": count}))])
            if name == "browser_click_at":
                expanded = True
                return SimpleNamespace(isError=False, content=[])
            return SimpleNamespace(isError=False, content=[])

    ok, msg = asyncio.run(click_section_add(MockBrowser(), "Experience"))
    assert ok and "380" in msg
    assert any(name == "browser_click_at" and args == {"x": 420, "y": 380} for name, args in calls)

    expanded = False
    ok_edu, msg_edu = asyncio.run(click_section_add(MockBrowser(), "Education"))
    assert ok_edu and "510" in msg_edu


def test_smartrecruiters_rejects_out_of_viewport_coordinates() -> None:
    assert is_valid_viewport_point({"x": 400, "y": 300, "inViewport": True, "viewport": {"width": 1280, "height": 800}})
    assert not is_valid_viewport_point({"x": 400, "y": 950, "inViewport": False, "viewport": {"width": 1280, "height": 800}})
    assert not is_valid_viewport_point(None)


def test_local_cv_extraction_parses_experience_and_education() -> None:
    synthetic_cv = (
        "Alex Kumar\n"
        "PROFESSIONAL EXPERIENCE\n"
        "Acme AI Labs Pvt. Ltd. Delhi, India\n"
        "Oct 2025 – Present\n"
        "• Built FastAPI inference endpoints for LLM chatbots.\n"
        "EDUCATION\n"
        "Master of Computer Applications (MCA)\n"
        "State Institute of Technology 2022 – 2024\n"
        "Software Developer\n"
    )
    parsed = extract_structured_cv(synthetic_cv)
    assert parsed["experience"][0]["employer"].startswith("Acme AI Labs")
    assert parsed["experience"][0]["start_date"] == "Oct 2025"
    assert parsed["experience"][0]["is_current"] is True
    assert parsed["education"][0]["degree"] == "Master of Computer Applications (MCA)"
    assert parsed["education"][0]["end_date"] == "2024"
    formatted = format_structured_cv(synthetic_cv)
    assert "do not invent missing day/month" in formatted


def test_watchdog_stops_repeated_coordinate_clicks_and_switches_then_pauses() -> None:
    watch = apply_module._Watch()
    # Initial click establishes baseline page state; 3 subsequent repeated clicks within <= 8px trigger strategy switch.
    watch.note_action("browser_click_at", {"x": 756, "y": 165}, "", url="https://jobs.smartrecruiters.com/oneclick", page_hash="same")
    for x, y in ((757, 166), (756, 165), (757, 165)):
        switch, pause = watch.note_action("browser_click_at", {"x": x, "y": y}, "", url="https://jobs.smartrecruiters.com/oneclick", page_hash="same")
    assert switch is True and pause is False
    # Next repeated click on same target triggers pause for manual assistance.
    switch2, pause2 = watch.note_action("browser_click_at", {"x": 757, "y": 165}, "", url="https://jobs.smartrecruiters.com/oneclick", page_hash="same")
    assert switch2 is False and pause2 is True


def test_watchdog_detects_no_progress_and_budget_limits(monkeypatch: pytest.MonkeyPatch) -> None:
    watch = apply_module._Watch(max_seconds=600, max_ai_requests=2, no_progress_seconds=10.0)
    assert watch.record_ai_request() == ""
    assert watch.record_ai_request() == ""
    assert "maximum AI request limit" in watch.record_ai_request()

    watch2 = apply_module._Watch(no_progress_seconds=5.0)
    watch2.last_progress_at -= 10.0
    assert "no meaningful browser progress" in watch2.no_progress_reason()


def test_rate_limiter_pacing_and_sdk_max_retries_zero(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("GEMINI_API_KEY", "AIza-test-key")
    client = make_client(Config(workspace=tmp_path))
    assert client.max_retries == 0

    now = [100.0]
    sleep_calls: list[float] = []

    async def fake_sleep(seconds: float) -> None:
        sleep_calls.append(seconds)
        now[0] += seconds

    monkeypatch.setattr(rate_limit, "MODEL_LIMITS", {"gemini-3.5-flash-lite": (12, 5.0)})
    monkeypatch.setattr(rate_limit.time, "monotonic", lambda: now[0])
    monkeypatch.setattr(rate_limit.asyncio, "sleep", fake_sleep)

    async def run_two() -> None:
        async with LIMITER.slot("gemini-3.5-flash-lite"):
            pass
        async with LIMITER.slot("gemini-3.5-flash-lite"):
            pass

    asyncio.run(run_two())
    assert len(sleep_calls) == 1 and sleep_calls[0] >= 4.5
    assert LIMITER.count_for("gemini-3.5-flash-lite") == 2


def test_quota_classification_distinguishes_temporary_vs_daily_and_retry_limits(monkeypatch: pytest.MonkeyPatch) -> None:
    req = httpx.Request("POST", "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions")

    # Generic "exceeded your current quota" without PerDay should NOT be treated as permanent daily exhaustion.
    temp_err = RateLimitError(
        "Rate limit",
        response=httpx.Response(429, headers={"retry-after": "2"}, request=req),
        body={"error": {"message": "You exceeded your current quota, please try again shortly."}},
    )
    info_temp = classify_quota_error(temp_err)
    assert info_temp.kind == "unknown" and not info_temp.is_daily_exhausted
    assert not quota_exhausted(temp_err)
    assert retry_delay(temp_err) == 2.0

    # Structured PerDay QuotaFailure + RetryInfo MUST be treated as daily exhaustion (no retries).
    daily_err = RateLimitError(
        "Daily quota exhausted",
        response=httpx.Response(429, request=req),
        body={
            "error": {
                "message": "Quota exceeded",
                "details": [
                    {
                        "@type": "type.googleapis.com/google.rpc.QuotaFailure",
                        "violations": [{"quotaId": "GenerateRequestsPerDayPerProjectPerModel-FreeTier"}],
                    },
                    {"@type": "type.googleapis.com/google.rpc.RetryInfo", "retryDelay": "45s"},
                ],
            }
        },
    )
    info_daily = classify_quota_error(daily_err)
    assert info_daily.kind == "rpd" and info_daily.is_daily_exhausted
    assert quota_exhausted(daily_err)
    assert retry_delay(daily_err) == 45.0

    # execute_with_retries stops immediately on daily exhaustion, and retries at most max_retries=2 on temp 429.
    monkeypatch.setattr(rate_limit, "BASE_BACKOFF_S", 0.01)
    monkeypatch.setattr(rate_limit.LIMITER, "_pace", lambda model: asyncio.sleep(0))  # type: ignore[arg-type]

    attempts = 0

    async def fail_temp() -> str:
        nonlocal attempts
        attempts += 1
        raise temp_err

    with pytest.raises(RateLimitError):
        asyncio.run(execute_with_retries("gemini-3.1-flash-lite", fail_temp, max_retries=2))
    assert attempts == 3  # 1 initial + 2 retries

    daily_attempts = 0

    async def fail_daily() -> str:
        nonlocal daily_attempts
        daily_attempts += 1
        raise daily_err

    with pytest.raises(RateLimitError):
        asyncio.run(execute_with_retries("gemini-3.1-flash-lite", fail_daily, max_retries=2))
    assert daily_attempts == 1


def test_diagnostic_logs_rotate_and_mask_non_aiza_credentials_and_pii(tmp_path: Path) -> None:
    log_path = diagnostics.configure(tmp_path, "AQ.Ab8RN6SecretNonAIzaKey123")
    diagnostics.log_event(
        "api_retry",
        model="gemini-3.1-flash-lite",
        http_status=429,
        note="Bearer AQ.Ab8RN6SecretNonAIzaKey123 for candidate@example.com",
        prompt="full confidential resume",
    )
    diagnostics.reset()
    content = log_path.read_text(encoding="utf-8")
    assert "AQ.Ab8RN6SecretNonAIzaKey123" not in content
    assert "candidate@example.com" not in content
    assert "full confidential resume" not in content
    assert "[REDACTED_KEY]" in content
    assert "[REDACTED_EMAIL]" in content


def test_local_job_ranking_deprioritizes_senior_java_devops_and_invalidates_stale_scores(tmp_path: Path) -> None:
    assert local_pre_score(Job("1", "Co", "Senior Machine Learning Engineer", "Delhi", "u", "a", "")) == 0.05
    assert local_pre_score(Job("2", "Co", "Principal AI Architect", "Remote", "u", "a", "")) == 0.05
    assert local_pre_score(Job("3", "Co", "Java Spring Boot Developer", "Noida", "u", "a", "")) == 0.05
    assert local_pre_score(Job("4", "Co", "DevOps Kubernetes Engineer", "Gurgaon", "u", "a", "")) == 0.05
    assert local_pre_score(Job("5", "Co", "AI Engineer", "Delhi", "u", "a", "0-2 years Python FastAPI LLM")) is None
    assert local_pre_score(Job("6", "Co", "FastAPI Backend Developer", "Remote", "u", "a", "1-3 years Python")) is None

    store = Store(tmp_path / "jobs.db")
    store.add(Job("stale", "Co", "AI Engineer", "Delhi", "https://example.com/1", "https://example.com/1", ""))
    store.set_score("stale", 1.0)
    store.add(Job("sent", "Co", "ML Engineer", "Delhi", "https://example.com/2", "https://example.com/2", ""))
    store.set_status("sent", "submitted", "Confirmed")
    store.set_answer("email", "user@example.com")

    reset_count = store.invalidate_scores()
    assert reset_count == 1
    stale = store.get("stale")
    sent = store.get("sent")
    assert stale is not None and stale.status == "new" and stale.score is None
    assert sent is not None and sent.status == "submitted"
    assert store.answers()["email"] == "user@example.com"
    store.close()


def test_manual_takeover_and_dry_run_safety(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv(DRY_RUN_ENV, "1")
    job = Job("j1", "BoschGroup", "Machine Learning Engineer", "Delhi", "https://example.com", "https://example.com", "")
    cv_file = tmp_path / "cv.pdf"
    cv_file.write_bytes(b"%PDF-1.4")

    takeover_called = False
    reports = iter(
        [
            apply_module.Report("blocked", "Experience Add button paused", blocked_by="manual_assist", steps=4),
            apply_module.Report("ready", "All filled", send=apply_module.SendControl("#submit"), steps=5),
        ]
    )

    async def fake_fill(*args: Any, **kwargs: Any) -> apply_module.Report:
        return next(reports)

    async def fake_takeover(outcome: apply_module.Outcome) -> bool:
        nonlocal takeover_called
        takeover_called = True
        return True

    class DummySession:
        async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
            if name == "browser_take_screenshot":
                return SimpleNamespace(isError=False, content=[SimpleNamespace(type="image", data="aGVsbG8=")])
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text=json.dumps({"url": "https://example.com", "text": "ok"}))])

    monkeypatch.setattr(apply_module, "fill_form", fake_fill)
    outcome = asyncio.run(
        apply_module.run_on_page(
            DummySession(),  # type: ignore[arg-type]
            [],
            SimpleNamespace(),  # type: ignore[arg-type]
            "gemini-3.5-flash-lite",
            job,
            "CV text",
            "email: a@b.com",
            cv_file,
            tmp_path / "proof.png",
            manual_takeover=fake_takeover,
        )
    )
    assert takeover_called is True
    assert outcome.reason == apply_module.DRY_RUN
    assert outcome.status == "blocked"
