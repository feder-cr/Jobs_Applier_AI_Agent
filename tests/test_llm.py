"""What went wrong at the AI service, in plain words: each cause has its own, and none shows the key or the service's own text."""

from __future__ import annotations

from typing import Any

import httpx
import pytest
from openai import (
    APIConnectionError,
    APIStatusError,
    APITimeoutError,
    AuthenticationError,
    InternalServerError,
    PermissionDeniedError,
    RateLimitError,
)

from aihawk.llm import cause, error_name, explain, known, refused

REQUEST = httpx.Request("POST", "https://api.orcarouter.ai/v1/chat/completions")


def status_error(kind: type, code: int, body: Any = None) -> Exception:
    return kind(f"Error code: {code}", response=httpx.Response(code, request=REQUEST), body=body)


@pytest.mark.parametrize(
    ("error", "words"),
    [
        (APIConnectionError(request=REQUEST), "Cannot reach the AI service"),
        (APITimeoutError(request=REQUEST), "did not answer in time"),
        (status_error(RateLimitError, 429), "is busy"),
        (status_error(InternalServerError, 503), "problem on its side"),
    ],
)
def test_a_failed_model_call_says_in_plain_words_what_happened_and_what_to_do(error: Exception, words: str) -> None:
    text = explain(error)
    assert words in text
    # The error's own text is for the makers: no code, no brackets, no number.
    assert str(error) not in text and "(" not in text


# What OrcaRouter says to a refusal (https://docs.orcarouter.ai/operations/errors.md), as the SDK hands it over: the body
# without its "error" wrapper. Every message ends with the request's id.
def refusal(code: int, message: str, service_code: str = "", kind: type = APIStatusError) -> Exception:
    body = {"message": f"{message} (request id: 20261112abc)", "type": "orcarouter_api_error", "code": service_code}
    return status_error(kind, code, body)


NO_CREDIT_WORDS = "Your OrcaRouter account has no credit yet. Add about $5 at orcarouter.ai, then {}"
GO_ON = "press → to go on."
REFUSALS = [
    (refusal(402, "insufficient quota", "insufficient_user_quota"), "no_credit", NO_CREDIT_WORDS.format(GO_ON)),
    (status_error(APIStatusError, 402), "no_credit", NO_CREDIT_WORDS.format(GO_ON)),
    (
        refusal(402, "free calls used up", "free_quota_exhausted"), "free_calls_used",
        f"The free calls for today are used up. Add credit at orcarouter.ai, then {GO_ON}",
    ),
    (
        refusal(403, "token quota is not enough", "pre_consume_token_quota_failed", PermissionDeniedError), "key_limit",
        f"This key's own limit is used up. Raise it, or make a new key, at orcarouter.ai. Then {GO_ON}",
    ),
    (
        refusal(403, "token cycle spend limit reached, resets at 2026-11-13", "access_denied", PermissionDeniedError), "spend_limit",
        f"This key reached its spending limit for now. Raise it at orcarouter.ai, or wait until it resets. Then {GO_ON}",
    ),
    (
        refusal(403, "monthly budget gone", "budget_exceeded", PermissionDeniedError), "budget",
        f"Your OrcaRouter budget for this month is used up. Then {GO_ON}",
    ),
    (
        refusal(403, "This token has no access to model deepseek-v4", "", PermissionDeniedError), "model_not_allowed",
        f"This key is not allowed to use the models AIHawk needs. Make a key with no model restriction at orcarouter.ai. Then {GO_ON}",
    ),
    (
        refusal(403, "IP 1.2.3.4 is not allowed", "access_denied", PermissionDeniedError), "refused_other",
        f"OrcaRouter refused this key for the request: IP 1.2.3.4 is not allowed. Then {GO_ON}",
    ),
    (status_error(PermissionDeniedError, 403), "refused_other", f"OrcaRouter refused this key for the request. Then {GO_ON}"),
]


@pytest.mark.parametrize(("error", "name", "words"), REFUSALS)
def test_each_refusal_of_the_account_has_its_cause_and_its_own_words(error: Exception, name: str, words: str) -> None:
    assert cause(error) == name
    assert explain(error) == words
    assert "request id" not in explain(error)


def test_the_cause_is_read_from_a_body_with_or_without_its_wrapper_or_none_at_all() -> None:
    inner = {"message": "token quota is not enough (request id: x)", "code": "pre_consume_token_quota_failed"}
    assert cause(status_error(PermissionDeniedError, 403, inner)) == "key_limit"
    assert cause(status_error(PermissionDeniedError, 403, {"error": inner})) == "key_limit"
    # No body: the error's own text is what there is to read.
    plain = PermissionDeniedError("Error code: 403 - token cycle spend limit reached", response=httpx.Response(403, request=REQUEST), body=None)
    assert cause(plain) == "spend_limit"
    assert cause(status_error(PermissionDeniedError, 403, "not json")) == "refused_other"
    assert cause(status_error(PermissionDeniedError, 403, {"error": "text", "code": 5})) == "refused_other"
    # Not about the account.
    assert cause(status_error(RateLimitError, 429)) == "" and cause(status_error(AuthenticationError, 401)) == "" and cause(ValueError("x")) == ""


def test_an_unexplained_refusal_shows_the_services_words_cut_and_without_a_key_or_a_request_id() -> None:
    long = "not allowed from here " * 20
    said = explain(refusal(403, long, "access_denied", PermissionDeniedError))
    shown = said.removeprefix("OrcaRouter refused this key for the request: ").removesuffix(f" Then {GO_ON}")
    assert len(shown) <= 121 and shown.endswith("….") and "request id" not in said
    assert "sk-orca" not in explain(refusal(403, "bad key sk-orca-secret123456", "x", PermissionDeniedError))


def test_only_a_401_is_a_refused_key_a_403_never_makes_the_key_forgotten() -> None:
    assert refused(status_error(AuthenticationError, 401))
    for error, _, _ in REFUSALS:
        assert not refused(error)


@pytest.mark.parametrize(
    ("error", "name"),
    [
        (refusal(402, "x", "insufficient_user_quota"), "APIStatusError 402 insufficient_user_quota"),
        (refusal(403, "x", "pre_consume_token_quota_failed", PermissionDeniedError), "PermissionDeniedError 403 pre_consume_token_quota_failed"),
        (status_error(PermissionDeniedError, 403), "PermissionDeniedError 403"),
        (status_error(AuthenticationError, 401), "AuthenticationError 401"),
        (refusal(403, "x", "a code with spaces and <markup>", PermissionDeniedError), "PermissionDeniedError 403"),
        (APIConnectionError(request=REQUEST), "APIConnectionError"),
        (ValueError("x"), "ValueError"),
    ],
)
def test_an_error_is_told_to_the_makers_with_its_status_and_the_services_code(error: Exception, name: str) -> None:
    assert error_name(error) == name


def test_a_401_told_for_the_account_is_in_plain_words_without_the_request_id_or_a_key() -> None:
    error = refusal(401, "Provider not configured for sk-orca-abcdef123456", "provider_not_configured", AuthenticationError)
    text = explain(error)
    assert text == "OrcaRouter accepted your key but refused the call: Provider not configured for sk-…. Check your account at orcarouter.ai, then press → to go on."
    assert "401" not in text and "request id" not in text and "abcdef" not in text
    assert known(error)
