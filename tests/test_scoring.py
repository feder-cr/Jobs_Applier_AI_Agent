"""Gemini structured-output job scoring: request shape, score mapping, batching, caching, rate limits, and error handling."""

from __future__ import annotations

import asyncio
import json
import re
from collections.abc import Callable
from pathlib import Path
from typing import Any

import httpx
import pytest
from openai import AsyncOpenAI

from aihawk import scoring as scoring_module
from aihawk.config import DEFAULT_BASE_URL, DEFAULT_DECISION_MODEL, DEFAULT_SCORING_BATCH_SIZE, KEY_ENV, Config, ConfigError, load_config
from aihawk.database import Job
from aihawk.llm import explain, make_client, quota_exhausted, refused, sanitize_schema
from aihawk.scoring import DESCRIPTION_CHARS, MAX_CHARS, MAX_POSTINGS, NOT_JUDGED, clear_cache, fits, question, score

KEY = "AIza-test-key"
JOB = Job("g:a:1", "Acme", "Python Engineer", "Rome", "u", "a", "Build Python services.")
ASKED = question("Senior Python work.", "Rome, Italy")


@pytest.fixture(autouse=True)
def fast_backoff_and_clean_cache() -> None:
    clear_cache()


def client_with(handler: Any, *, max_retries: int = 2) -> AsyncOpenAI:
    return AsyncOpenAI(
        base_url=DEFAULT_BASE_URL,
        api_key=KEY,
        max_retries=max_retries,
        http_client=httpx.AsyncClient(transport=httpx.MockTransport(handler)),
    )


def _completion(verdicts: list[dict[str, Any]]) -> httpx.Response:
    return httpx.Response(
        200,
        json={
            "choices": [
                {
                    "index": 0,
                    "message": {"role": "assistant", "content": json.dumps({"verdicts": verdicts})},
                    "finish_reason": "stop",
                }
            ]
        },
    )


def answering(certainty: float, seen: list[httpx.Request]) -> Any:
    def handler(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        body = json.loads(request.content)
        user_msg = body["messages"][1]["content"]
        ids = re.findall(r'<job_posting id="(p\d+)">', user_msg)
        return _completion([{"id": pid, "certainty": certainty} for pid in ids])

    return handler


def run(
    client: AsyncOpenAI,
    jobs: list[Job],
    cv: str = "cv",
    why: Callable[[str], None] = lambda reason: None,
    *,
    batch_size: int = DEFAULT_SCORING_BATCH_SIZE,
    use_cache: bool = False,
) -> list[Any]:
    return asyncio.run(fits(client, DEFAULT_DECISION_MODEL, cv, jobs, ASKED, why, batch_size=batch_size, use_cache=use_cache))


def postings(count: int, description: str = "") -> list[Job]:
    return [Job(f"j{number:03d}", "Firm", f"Engineer {number}", "Rome", "u", "a", description) for number in range(count)]


def test_the_request_goes_to_gemini_chat_completions_with_structured_schema() -> None:
    seen: list[httpx.Request] = []
    assert run(client_with(answering(0.8, seen)), [JOB]) == [0.8]
    (request,) = seen
    assert str(request.url) == f"{DEFAULT_BASE_URL}chat/completions"
    assert request.method == "POST"
    assert request.headers["authorization"] == "Bearer " + KEY
    body = json.loads(request.content)
    assert body["model"] == DEFAULT_DECISION_MODEL
    assert body["response_format"]["type"] == "json_schema"
    schema_str = json.dumps(body["response_format"]["json_schema"]["schema"])
    assert "additionalProperties" not in schema_str
    user_msg = body["messages"][1]["content"]
    assert "<candidate_cv>\ncv\n</candidate_cv>" in user_msg
    assert '<job_posting id="p00">' in user_msg
    assert "Python Engineer at Acme" in user_msg
    assert "Senior Python work." in ASKED and "Rome, Italy" in ASKED


def test_the_score_is_how_sure_the_yes_is_from_1_to_5() -> None:
    assert [score(value) for value in (0.0, 0.5, 0.85, 1.0)] == [1.0, 3.0, 4.4, 5.0]
    assert score(-0.2) == 1.0 and score(1.3) == 5.0


def test_a_retryable_failure_is_retried_and_then_answers() -> None:
    seen: list[httpx.Request] = []
    answer = answering(0.9, seen)

    def flaky(request: httpx.Request) -> httpx.Response:
        if not seen:
            seen.append(request)
            return httpx.Response(503, headers={"retry-after-ms": "1"}, json={"error": "busy"})
        return answer(request)

    assert run(client_with(flaky, max_retries=0), [JOB]) == [0.9]
    assert len(seen) == 2


def test_rate_limit_respects_retry_after_and_eventually_returns_not_judged() -> None:
    seen: list[httpx.Request] = []
    said: list[str] = []

    def limited(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        return httpx.Response(429, headers={"retry-after-ms": "1"}, json={"error": {"message": "Rate limit exceeded"}})

    assert run(client_with(limited, max_retries=0), postings(3), why=said.append) == [NOT_JUDGED] * 3
    # 1 initial attempt + 2 BACKOFF_WAITS retries = 3 calls
    assert len(seen) == 3
    assert said == []


def test_quota_exhausted_stops_immediately_without_retrying() -> None:
    from openai import RateLimitError

    seen: list[httpx.Request] = []

    def exhausted(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        return httpx.Response(
            429,
            json={
                "error": {
                    "message": "Quota exceeded",
                    "details": [
                        {
                            "@type": "type.googleapis.com/google.rpc.QuotaFailure",
                            "violations": [{"quotaId": "GenerateRequestsPerDayPerProjectPerModel-FreeTier"}],
                        }
                    ],
                }
            },
        )

    with pytest.raises(RateLimitError) as exc_info:
        run(client_with(exhausted, max_retries=0), postings(3))
    assert len(seen) == 1
    assert quota_exhausted(exc_info.value)
    assert "quota is exhausted" in explain(exc_info.value).lower()


def test_a_refused_posting_alone_is_a_failed_verdict_and_not_fabricated() -> None:
    seen: list[httpx.Request] = []

    def refused_req(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        return httpx.Response(400, json={"error": "the request is wrong"})

    assert run(client_with(refused_req, max_retries=0), [JOB]) == [None]
    assert len(seen) == 1


def test_a_failure_that_a_smaller_batch_cannot_cure_is_not_split_and_tells_why() -> None:
    seen: list[httpx.Request] = []
    said: list[str] = []

    def refusing(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        return httpx.Response(400, json={"error": {"message": "the request is wrong", "code": "invalid_request_error"}})

    assert run(client_with(refusing, max_retries=0), postings(8), why=said.append) == [None] * 8
    assert len(seen) == 1
    assert len(said) == 1 and said[0] == "Gemini did not accept the request."


@pytest.mark.parametrize(
    "content",
    [
        json.dumps({"unexpected": 1}),
        json.dumps({"verdicts": [{"id": "p00", "certainty": "yes"}]}),
        json.dumps({"verdicts": [{"id": "p00", "certainty": True}]}),
        json.dumps({"verdicts": [{"id": "p00", "certainty": 1.5}]}),
        json.dumps({"verdicts": [{"id": "p00", "certainty": -0.1}]}),
        "not valid json",
    ],
)
def test_malformed_or_out_of_range_verdict_returns_none(content: str) -> None:
    resp = httpx.Response(200, json={"choices": [{"index": 0, "message": {"role": "assistant", "content": content}, "finish_reason": "stop"}]})
    assert run(client_with(lambda request: resp, max_retries=0), [JOB]) == [None]


def test_a_missing_verdict_fails_only_that_posting_and_preserves_order() -> None:
    def handler(request: httpx.Request) -> httpx.Response:
        return _completion([{"id": "p02", "certainty": 0.3}, {"id": "p00", "certainty": 0.9}])

    assert run(client_with(handler, max_retries=0), postings(3)) == [0.9, None, 0.3]


def test_batch_size_defaults_to_10_and_preserves_order_across_batches() -> None:
    seen: list[httpx.Request] = []

    def handler(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        body = json.loads(request.content)
        user_msg = body["messages"][1]["content"]
        matches = re.findall(r'<job_posting id="(p\d+)">\nEngineer (\d+) at', user_msg)
        return _completion([{"id": pid, "certainty": int(num) / 100} for pid, num in matches])

    values = run(client_with(handler, max_retries=0), postings(25))
    assert MAX_POSTINGS == 10
    assert len(seen) == 3
    assert values == pytest.approx([number / 100 for number in range(25)])


def test_a_request_over_the_character_limit_is_split() -> None:
    seen: list[httpx.Request] = []
    values = run(client_with(answering(0.7, seen), max_retries=0), postings(15, "x" * DESCRIPTION_CHARS), batch_size=15)
    assert values == [0.7] * 15
    assert all(len(request.content) <= MAX_CHARS for request in seen)


def test_a_failing_batch_is_split_until_the_bad_posting_is_alone() -> None:
    seen: list[httpx.Request] = []
    answer = answering(0.9, seen)

    def refusing(request: httpx.Request) -> httpx.Response:
        if b"Engineer 7 at" in request.content:
            seen.append(request)
            return httpx.Response(400, json={"error": {"message": "This model's maximum context length is exceeded", "code": "context_length_exceeded"}})
        return answer(request)

    values = run(client_with(refusing, max_retries=0), postings(10))
    assert values[7] is None
    assert values[:7] + values[8:] == [0.9] * 9
    assert any(len(re.findall(r'<job_posting id="p\d+">', json.loads(req.content)["messages"][1]["content"])) == 1 for req in seen if b"Engineer 7 at" in req.content)


def test_repeated_postings_use_cache_to_save_free_tier_quota() -> None:
    seen: list[httpx.Request] = []
    client = client_with(answering(0.85, seen), max_retries=0)
    assert run(client, [JOB], use_cache=True) == [0.85]
    assert run(client, [JOB], use_cache=True) == [0.85]
    assert len(seen) == 1


def test_config_defaults_and_batch_size_setting(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    assert KEY_ENV == "GEMINI_API_KEY"
    assert load_config(tmp_path).decision_model == DEFAULT_DECISION_MODEL
    assert load_config(tmp_path).scoring_batch_size == 10
    (tmp_path / "aihawk.yaml").write_text("decision_model: gemini-3.8-flash\nscoring_batch_size: 5\n", encoding="utf-8")
    cfg = load_config(tmp_path)
    assert cfg.decision_model == "gemini-3.8-flash"
    assert cfg.scoring_batch_size == 5

    (tmp_path / "aihawk.yaml").write_text("scoring_batch_size: 0\n", encoding="utf-8")
    with pytest.raises(ConfigError):
        load_config(tmp_path)


def test_missing_api_key_raises_config_error(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv(KEY_ENV, raising=False)
    with pytest.raises(ConfigError) as exc_info:
        make_client(Config(workspace=tmp_path))
    assert KEY_ENV in str(exc_info.value)


def test_gemini_invalid_api_key_is_detected_as_refused() -> None:
    from openai import BadRequestError

    err = BadRequestError(
        "API key not valid",
        response=httpx.Response(400, request=httpx.Request("POST", DEFAULT_BASE_URL)),
        body={"error": {"message": "API key not valid. Please pass a valid API key.", "code": "API_KEY_INVALID"}},
    )
    assert refused(err)


def test_sanitize_schema_strips_unsupported_keywords() -> None:
    raw = {
        "type": "object",
        "$schema": "http://json-schema.org/draft-07/schema#",
        "additionalProperties": False,
        "properties": {"items": {"type": "array", "items": {"type": "object", "additionalProperties": False}}},
    }
    cleaned = sanitize_schema(raw)
    assert "additionalProperties" not in json.dumps(cleaned)
    assert "$schema" not in json.dumps(cleaned)


@pytest.mark.parametrize("status", [402, 403, 404])
def test_what_is_about_the_account_and_not_about_a_posting_is_raised(status: int) -> None:
    from openai import APIStatusError

    client = client_with(lambda request: httpx.Response(status, json={"error": "no"}), max_retries=0)
    with pytest.raises(APIStatusError) as raised:
        run(client, postings(3))
    assert raised.value.status_code == status


def test_an_account_with_no_credit_is_told_in_plain_words() -> None:
    from openai import APIStatusError

    error = APIStatusError("Error code: 402", response=httpx.Response(402, request=httpx.Request("POST", "https://x.example")), body=None)
    assert "aistudio.google.com" in explain(error)
