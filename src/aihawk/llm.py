"""OrcaRouter, the AI service that scores the jobs on the person's own key, and how a failed call to it is told."""

from __future__ import annotations

import re

from openai import (
    APIConnectionError,
    APIStatusError,
    APITimeoutError,
    AsyncOpenAI,
    AuthenticationError,
    BadRequestError,
    InternalServerError,
    RateLimitError,
)

from aihawk.config import DEFAULT_BASE_URL, KEY_ENV, KEY_URL, Config, ConfigError

# The SDK's own default is ten minutes a try, and a model that hangs would hold a request that long.
TIMEOUT = 180.0


def refused(error: BaseException) -> bool:
    """Whether OrcaRouter answered a call with 401. Whether the key is wrong or the account is the problem is told by the model
    list: see `Session.wrong_key`."""
    return isinstance(error, AuthenticationError)


def not_answering(error: BaseException) -> bool:
    """Whether the service failed to answer, not that it answered no: no connection, too slow, too busy, or broken on its side.
    The same request can work a moment later, so the postings in it are asked about again, not set aside."""
    if isinstance(error, APIConnectionError | RateLimitError):
        return True
    return isinstance(error, APIStatusError) and (error.status_code == 408 or error.status_code >= 500)


def account_problem(error: BaseException) -> bool:
    """Whether the service refused for what is about the account and not about one posting: no credit left (402), no right to
    ask (403), or nothing there to ask (404). Asking again changes nothing, and nothing is set aside for it."""
    return isinstance(error, APIStatusError) and error.status_code in (402, 403, 404)


# The end of an OrcaRouter message, which names the request for its support and tells a person nothing.
REQUEST_ID = re.compile(r"\s*\(request id: [^)]*\)\s*$")
# A key can be in a message the service sends back; it never reaches the screen.
KEY_SHAPE = re.compile(r"sk-[A-Za-z0-9_\-]{6,}")
# How much of an unexplained refusal a person is shown.
REFUSAL_WORDS = 120
# A code the service sends is sent on to the makers only when it looks like one.
CODE_SHAPE = re.compile(r"[A-Za-z0-9_.\-]{1,60}")


def reply(error: BaseException) -> tuple[str, str]:
    """The code and the message the service gave with a refusal, read from the error's body with care: the body may be the error
    itself or wrapped in an "error" key, or missing, and the message then is the error's own text."""
    body = getattr(error, "body", None)
    if isinstance(body, dict) and isinstance(body.get("error"), dict):
        body = body["error"]
    given = body if isinstance(body, dict) else {}
    code = given.get("code")
    message = given.get("message")
    own = str(getattr(error, "message", "") or "")
    return (str(code) if code is not None else ""), (message if isinstance(message, str) else own)


def cause(error: BaseException) -> str:
    """Why the service refused for the account, as a short name; empty when the error is not about the account. 402 is no
    credit, or the free calls of the model used up; 403 has several causes that topping up does not mend, each told apart by
    the code OrcaRouter gives or, for some, only by its message."""
    if not isinstance(error, APIStatusError):
        return ""
    code, message = reply(error)
    if error.status_code == 402:
        return "free_calls_used" if code == "free_quota_exhausted" else "no_credit"
    if error.status_code != 403:
        return ""
    if code == "pre_consume_token_quota_failed" or "token quota is not enough" in message:
        return "key_limit"
    if "token cycle spend limit reached" in message:
        return "spend_limit"
    if code == "budget_exceeded":
        return "budget"
    if "has no access to model" in message:
        return "model_not_allowed"
    return "refused_other"


def error_name(error: BaseException) -> str:
    """An error as the makers are told of it: its class, then the status and the service's code when it has them, such as
    "APIStatusError 402 insufficient_user_quota". The class alone does not say which 4xx it was."""
    name = type(error).__name__
    if not isinstance(error, APIStatusError):
        return name
    code, _ = reply(error)
    return " ".join([name, str(error.status_code), *([code] if CODE_SHAPE.fullmatch(code) else [])])


def refusal_in_words(error: BaseException) -> str:
    """OrcaRouter's own message for a refusal nothing above explains, without its request id, cut to a few words."""
    _, message = reply(error)
    message = KEY_SHAPE.sub("sk-…", REQUEST_ID.sub("", message)).strip()
    if message.startswith("Error code:"):
        # The error's own text, not the service's: it says nothing a person can use.
        return ""
    return message if len(message) <= REFUSAL_WORDS else message[: REFUSAL_WORDS - 1].rstrip() + "…"


def known(error: BaseException) -> bool:
    """Whether `explain` has words for this kind of error. One it has none for is unexpected, and goes to the error log."""
    return isinstance(error, APIConnectionError | RateLimitError | InternalServerError | BadRequestError) or account_problem(error) or refused(error)


def explain(error: Exception) -> str:
    """What a failed model call says in plain words and what to do about it. The error's own text stays out, but for a refusal
    nothing explains: the key can be in it. A 401 is told here only when the key was not wrong (the model list takes it): the
    account is."""
    why, step = cause(error), "press → to go on."
    if why == "no_credit":
        return f"Your OrcaRouter account has no credit yet. Add about $5 at orcarouter.ai, then {step}"
    if why == "free_calls_used":
        return f"The free calls for today are used up. Add credit at orcarouter.ai, then {step}"
    after = f" Then {step}"
    if why == "key_limit":
        return f"This key's own limit is used up. Raise it, or make a new key, at orcarouter.ai.{after}"
    if why == "spend_limit":
        return f"This key reached its spending limit for now. Raise it at orcarouter.ai, or wait until it resets.{after}"
    if why == "budget":
        return f"Your OrcaRouter budget for this month is used up.{after}"
    if why == "model_not_allowed":
        return f"This key is not allowed to use the models AIHawk needs. Make a key with no model restriction at orcarouter.ai.{after}"
    if why == "refused_other":
        said = refusal_in_words(error)
        return f"OrcaRouter refused this key for the request{': ' + said.rstrip('.') if said else ''}.{after}"
    if refused(error):
        said = refusal_in_words(error)
        return f"OrcaRouter accepted your key but refused the call{': ' + said.rstrip('.') if said else ''}. Check your account at orcarouter.ai, then {step}"
    if account_problem(error):
        return f"The AI service refused the request. Check your OrcaRouter account at orcarouter.ai, then {step}"
    if isinstance(error, APITimeoutError):
        return "The AI service did not answer in time. Try again in a moment."
    if isinstance(error, APIConnectionError):
        return "Cannot reach the AI service. Check your internet connection."
    if isinstance(error, RateLimitError):
        return "The AI service is busy. Wait a minute."
    if isinstance(error, InternalServerError):
        return "The AI service has a problem on its side. Try again in a few minutes."
    if isinstance(error, BadRequestError):
        return "The AI service did not accept the request."
    return "Something went wrong. Try again in a moment."


def make_client(config: Config) -> AsyncOpenAI:
    key = config.api_key()
    if not key:
        raise ConfigError(f"no model key: set {KEY_ENV} (create one at {KEY_URL})")
    # The SDK retries 429s and 5xx itself and honours Retry-After, which is all OrcaRouter sends about its limits.
    return AsyncOpenAI(base_url=DEFAULT_BASE_URL, api_key=key, max_retries=5, timeout=TIMEOUT)
