"""The one model gateway, Google Gemini (OpenAI-compatible endpoint): chat API, token/cost tracking, and error handling."""

from __future__ import annotations

import json
import re
from typing import Any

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

from aihawk import diagnostics
from aihawk.config import DEFAULT_BASE_URL, KEY_ENV, KEY_URL, Config, ConfigError
from aihawk.rate_limit import LIMITER, QuotaInfo, classify_quota_error, execute_with_retries

# The SDK's own default is ten minutes a try, and a model that hangs would hold a request that long.
TIMEOUT = 180.0


# A spend's total and tokens at one moment: see Spend.mark.
Mark = tuple[float, dict[str, tuple[int, int, int]]]


class Spend:
    """What the model calls cost, in dollars: each call's tokens at the gateway's own price for its model, added up. The
    tokens each model took in, gave out and read from the gateway's cache are counted too, every call, priced or not.

    The prices come from the gateway's /models list, read once, and give each call's cost the moment it ends. The gateway also keeps
    a record of what it charged for each request: `settle` reads it for the calls since the last settling and corrects the total,
    because the list and the charge differ (on 2026-11-07 OrcaRouter charged twice its listed price for DeepSeek flash). A model
    the list does not price is counted as a call of unknown cost until settled. The decision model's calls are not counted:
    they go through another endpoint and cost under a cent a hundred.
    """

    def __init__(self) -> None:
        self.prices: dict[str, tuple[float, float, float]] = {}  # per token: prompt, completion, cached prompt
        self.total = 0.0
        self.unpriced = 0
        self.loaded = False
        self.pending: list[tuple[str, float]] = []  # the gateway's id of each call not yet settled, and its estimate
        # The tokens each model took in, gave out, and of those taken in, read from the cache.
        self.tokens: dict[str, tuple[int, int, int]] = {}

    async def load_prices(self, client: AsyncOpenAI) -> None:
        """The price list, once. A gateway that does not give one leaves every call unpriced; nothing else stops."""
        if self.loaded:
            return
        self.loaded = True
        try:
            listed = await client.get("/models", cast_to=dict)
        except Exception:  # noqa: BLE001  The list is a convenience: a search or an application must not wait on it.
            return
        for model in (listed.get("data") or []) if isinstance(listed, dict) else []:
            pricing = model.get("pricing") or {}
            try:
                self.prices[model["id"]] = (float(pricing["prompt"]), float(pricing["completion"]), float(pricing.get("input_cache_read") or pricing["prompt"]))
            except (KeyError, TypeError, ValueError):
                continue

    def note(self, model: str, usage: Any, request_id: str = "") -> float:
        """One call's cost, estimated from its usage and added to the total; its gateway id kept for settling. Zero, and one more
        unpriced call, when the price is unknown."""
        if usage is None:
            # A client that says nothing about tokens: nothing to count or estimate, and nothing to call unpriced.
            if request_id:
                self.pending.append((request_id, 0.0))
            return 0.0
        prompt = int(getattr(usage, "prompt_tokens", 0) or 0)
        completion = int(getattr(usage, "completion_tokens", 0) or 0)
        details = getattr(usage, "prompt_tokens_details", None)
        cached = int(getattr(details, "cached_tokens", 0) or 0)
        taken, given, read = self.tokens.get(model, (0, 0, 0))
        self.tokens[model] = (taken + prompt, given + completion, read + cached)
        estimate = 0.0
        if (price := self.prices.get(model)) is not None:
            estimate = (prompt - cached) * price[0] + cached * price[2] + completion * price[1]
            self.total += estimate
        else:
            self.unpriced += 1
        if request_id:
            self.pending.append((request_id, estimate))
        return estimate

    def mark(self) -> Mark:
        """Where the count stands now, to ask later what came after it."""
        return self.total, dict(self.tokens)

    def since(self, mark: Mark) -> tuple[float, dict[str, tuple[int, int, int]]]:
        """What the calls after `mark` cost, and the tokens each model took in, gave out and read from the cache in them; a model
        whose three counts did not change is left out."""
        total, before = mark
        used = {}
        for model, counts in self.tokens.items():
            counts_before = before.get(model, (0, 0, 0))
            if counts != counts_before:
                used[model] = (counts[0] - counts_before[0], counts[1] - counts_before[1], counts[2] - counts_before[2])
        return self.total - total, used

    async def settle(self, client: AsyncOpenAI) -> None:
        """What the gateway says it charged for each call not yet settled, in place of the estimate. A record it does not have yet
        stays an estimate: this is a correction, never a wait."""
        pending, self.pending = self.pending, []
        for request_id, estimate in pending:
            charged: float | None
            try:
                record = await client.get(f"/generation?id={request_id}", cast_to=dict)
                charged = float(record["data"]["total_cost"])
            except Exception:  # noqa: BLE001  A missing record, a gateway without one, a slow one: the estimate stands.
                charged = None
            if charged is None:
                continue
            if estimate == 0.0 and self.unpriced:
                self.unpriced -= 1
            self.total += charged - estimate


async def chat(client: AsyncOpenAI, **request: Any) -> tuple[Any, str]:
    """One chat completion routed through the shared per-model rate limiter and bounded retry handler."""
    is_background = bool(request.pop("_background", False))
    model = str(request.get("model") or "")
    raw = getattr(getattr(getattr(client, "chat", None), "completions", None), "with_raw_response", None)

    async def _send() -> tuple[Any, str]:
        if raw is None:
            return await client.chat.completions.create(**request), ""
        response = await raw.create(**request)
        return response.parse(), str(response.headers.get("X-Orca-Request-Id", "") or "")

    def _on_retry(attempt: int, delay: float, error: BaseException, quota: QuotaInfo) -> None:
        status = getattr(error, "status_code", None)
        diagnostics.log_event(
            "api_retry",
            model=model,
            request_count=LIMITER.count_for(model),
            http_status=status,
            quota={"kind": quota.kind, "details": quota.details} if quota.kind else None,
            retry_attempt=attempt,
            retry_delay=round(delay, 2),
            error=type(error).__name__,
        )

    try:
        result = await execute_with_retries(model, _send, is_background=is_background, on_retry=_on_retry)
        diagnostics.log_event("api_ok", model=model, request_count=LIMITER.count_for(model), http_status=200)
        return result
    except Exception as error:
        status = getattr(error, "status_code", None)
        quota = classify_quota_error(error)
        diagnostics.log_event(
            "api_error",
            model=model,
            request_count=LIMITER.count_for(model),
            http_status=status,
            quota={"kind": quota.kind, "details": quota.details} if quota.kind else None,
            error=type(error).__name__,
        )
        raise


SPEND = Spend()


def money(cost: float) -> str:
    """A cost as a person says it: under a cent, 4 cents, 1.20 $."""
    if cost < 0.005:
        return "under a cent"
    if cost < 1:
        return f"{cost * 100:.0f} cents"
    return f"{cost:.2f} $"


def refused(error: BaseException) -> bool:
    """Whether Gemini refused the API key (401, or 400 with API_KEY_INVALID / API key not valid)."""
    if isinstance(error, AuthenticationError):
        return True
    if isinstance(error, BadRequestError):
        code, message = reply(error)
        combined = f"{code} {message}".lower()
        return "api_key_invalid" in combined or "api key not valid" in combined
    return False


def quota_exhausted(error: BaseException) -> bool:
    """Whether a 429/402/403 indicates daily free-tier quota is exhausted rather than a temporary RPM/TPM limit."""
    return classify_quota_error(error).is_daily_exhausted


def not_answering(error: BaseException) -> bool:
    """Whether the service failed to answer temporarily: no connection, too slow, rate limited, or 5xx on its side.
    Exhausted free/daily quota is not retried as a transient failure."""
    if quota_exhausted(error):
        return False
    if isinstance(error, APIConnectionError | RateLimitError):
        return True
    return isinstance(error, APIStatusError) and (error.status_code == 408 or error.status_code >= 500)


def account_problem(error: BaseException) -> bool:
    """Whether the service refused for what is about the account/key/model and not about one posting:
    no credit or exhausted quota (402 / quota 429), no right to ask (403), or missing model (404)."""
    if quota_exhausted(error):
        return True
    return isinstance(error, APIStatusError) and error.status_code in (402, 403, 404)


def no_credit(error: BaseException) -> bool:
    """Whether the account has no credit: the service answers 402."""
    return isinstance(error, APIStatusError) and error.status_code == 402


# The end of a gateway message, which names the request for support and tells a person nothing.
REQUEST_ID = re.compile(r"\s*\(request id: [^)]*\)\s*$")
# A key can be in a message the service sends back; it never reaches the screen.
KEY_SHAPE = re.compile(r"(?:AIza[0-9A-Za-z_\-]{10,}|sk-[A-Za-z0-9_\-]{6,})")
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


# What `cause` names: every reason that is about the account, quota, model, or key, so the same for the next request too.
ACCOUNT_CAUSES = frozenset({"no_credit", "free_calls_used", "key_limit", "spend_limit", "budget", "model_not_allowed", "model_not_found", "refused_other"})


def cause(error: BaseException) -> str:
    """Why the service refused for the account/quota/model, as a short name; empty when the error is not about the account."""
    if not isinstance(error, APIStatusError):
        return ""
    code, message = reply(error)
    if error.status_code == 429 and quota_exhausted(error):
        return "free_calls_used"
    if error.status_code == 404:
        return "model_not_found"
    if error.status_code == 402:
        return "free_calls_used" if code == "free_quota_exhausted" else "no_credit"
    if error.status_code != 403:
        return ""
    if quota_exhausted(error):
        return "free_calls_used"
    if code == "pre_consume_token_quota_failed" or "token quota is not enough" in message:
        return "key_limit"
    if "token cycle spend limit reached" in message:
        return "spend_limit"
    if code == "budget_exceeded":
        return "budget"
    if "has no access to model" in message or "permission" in message.lower():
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


def explain(error: Exception, step: str = "press → to go on.") -> str:
    """What a failed model call says in plain words and what to do about it; `step` is what to press once resolved."""
    why = cause(error)
    if why == "no_credit":
        return f"Your Gemini API quota or billing is exhausted. Check your quota at aistudio.google.com, then {step}"
    if why == "free_calls_used":
        return f"Your free Gemini API quota is exhausted for now. Wait for it to reset, then {step}"
    after = f" Then {step}"
    if why == "key_limit":
        return f"This API key's quota limit is reached. Check your limits at aistudio.google.com.{after}"
    if why == "spend_limit":
        return f"This API key reached its usage limit for now. Wait until it resets at aistudio.google.com.{after}"
    if why == "budget":
        return f"Your Gemini API usage budget for this period is used up.{after}"
    if why == "model_not_allowed":
        return f"This API key is not allowed to use the configured Gemini model. Check your key at aistudio.google.com.{after}"
    if why == "model_not_found":
        return f"The configured Gemini model was not found. Press e to choose an available free-tier model, then {step}"
    if why == "refused_other":
        said = refusal_in_words(error)
        return f"Gemini refused this key for the request{': ' + said.rstrip('.') if said else ''}.{after}"
    if refused(error):
        said = refusal_in_words(error)
        return f"Gemini refused the API key{': ' + said.rstrip('.') if said else ''}. Check {KEY_ENV} at aistudio.google.com/apikey, then {step}"
    if account_problem(error):
        return f"Gemini refused the request. Check your API key and quota at aistudio.google.com, then {step}"
    if isinstance(error, APITimeoutError):
        return "Gemini did not answer in time. Try again in a moment."
    if isinstance(error, APIConnectionError):
        return "Cannot reach Gemini. Check your internet connection."
    if isinstance(error, RateLimitError):
        return "Gemini rate limit reached. Wait a minute and try again."
    if isinstance(error, InternalServerError):
        return "Gemini has a problem on its side. Try again in a few minutes."
    if isinstance(error, BadRequestError):
        return "Gemini did not accept the request."
    return "Something went wrong. Try again in a moment."


def sanitize_schema(schema: Any) -> Any:
    """Recursively strip JSON Schema keys unsupported by Gemini's OpenAI-compatible endpoint (e.g. additionalProperties, $schema)."""
    if isinstance(schema, list):
        return [sanitize_schema(item) for item in schema]
    if isinstance(schema, dict):
        return {
            key: sanitize_schema(value)
            for key, value in schema.items()
            if key not in ("additionalProperties", "$schema")
        }
    return schema


def strip_json_fences(text: str) -> str:
    """Remove optional ```json ... ``` markdown fences from a model response."""
    stripped = text.strip()
    if stripped.startswith("```"):
        lines = stripped.splitlines()
        if lines and lines[0].startswith("```"):
            lines = lines[1:]
        if lines and lines[-1].strip() == "```":
            lines = lines[:-1]
        return "\n".join(lines).strip()
    return stripped


def make_client(config: Config) -> AsyncOpenAI:
    key = config.api_key()
    if not key:
        raise ConfigError(f"no model key: set {KEY_ENV} (create one at {KEY_URL})")
    # SDK retries are disabled (max_retries=0) so all pacing and retries pass through rate_limit.LIMITER.
    return AsyncOpenAI(base_url=DEFAULT_BASE_URL, api_key=key, max_retries=0, timeout=TIMEOUT)


async def structured(client: AsyncOpenAI, model: str, system: str, user: str, name: str, schema: dict[str, Any]) -> dict[str, Any]:
    """One answer that follows `schema`. A reply that is not that JSON raises: nothing is guessed from it."""
    response, request_id = await chat(
        client,
        model=model,
        messages=[{"role": "system", "content": system}, {"role": "user", "content": user}],
        response_format={"type": "json_schema", "json_schema": {"name": name, "strict": True, "schema": sanitize_schema(schema)}},
    )
    SPEND.note(model, getattr(response, "usage", None), request_id)
    content = response.choices[0].message.content
    if not content:
        raise ValueError(f"the model gave no {name}")
    return json.loads(strip_json_fences(content))
