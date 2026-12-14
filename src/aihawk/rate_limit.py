"""Centralized Gemini API rate limiting, structured quota classification, and bounded retries."""

from __future__ import annotations

import asyncio
import re
import time
from collections import deque
from collections.abc import Awaitable, Callable
from contextlib import asynccontextmanager, suppress
from dataclasses import dataclass
from typing import Any, Literal

from openai import APIConnectionError, APIStatusError, APITimeoutError, RateLimitError

QuotaKind = Literal["", "rpm", "tpm", "rpd", "unknown"]

# Conservative free-tier limits per model (kept safely below project quotas).
MODEL_LIMITS: dict[str, tuple[int, float]] = {
    # (max_rpm, min_spacing_seconds)
    "gemini-3.5-flash-lite": (12, 5.0),
    "gemini-3.1-flash-lite": (12, 5.0),
    "gemini-3.6-flash": (4, 15.0),
    "gemini-3.8-flash": (4, 15.0),
}
DEFAULT_MODEL_LIMIT = (12, 5.0)
MAX_RETRIES = 2
MAX_RETRY_DELAY_S = 60.0
BASE_BACKOFF_S = 5.0


@dataclass(frozen=True)
class QuotaInfo:
    """Structured classification of a 429/quota error."""

    kind: QuotaKind = ""
    retry_after: float | None = None
    details: str = ""

    @property
    def is_daily_exhausted(self) -> bool:
        return self.kind == "rpd"


def _parse_duration_seconds(value: Any) -> float | None:
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        return float(value) if value > 0 else None
    if isinstance(value, str):
        match = re.fullmatch(r"\s*(\d+(?:\.\d+)?)s\s*", value)
        if match:
            sec = float(match.group(1))
            return sec if sec > 0 else None
    return None


def _extract_error_payload(error: BaseException) -> dict[str, Any]:
    body = getattr(error, "body", None)
    if isinstance(body, dict):
        inner = body.get("error")
        return inner if isinstance(inner, dict) else body
    response = getattr(error, "response", None)
    if response is not None:
        with suppress(Exception):
            raw = response.json()
            if isinstance(raw, dict):
                inner = raw.get("error")
                return inner if isinstance(inner, dict) else raw
    return {}


def retry_delay(error: BaseException) -> float | None:
    """Extract retry delay in seconds from HTTP Retry-After headers or Gemini RetryInfo."""
    headers = getattr(getattr(error, "response", None), "headers", None) or {}
    for name, scale in (("retry-after-ms", 0.001), ("retry-after", 1.0)):
        try:
            seconds = float(headers.get(name)) * scale
        except (TypeError, ValueError):
            continue
        if seconds > 0:
            return min(seconds, MAX_RETRY_DELAY_S)

    payload = _extract_error_payload(error)
    details = payload.get("details")
    if isinstance(details, list):
        for entry in details:
            if not isinstance(entry, dict):
                continue
            type_name = str(entry.get("@type", ""))
            if "RetryInfo" in type_name or "retryDelay" in entry:
                sec = _parse_duration_seconds(entry.get("retryDelay"))
                if sec is not None:
                    return min(sec, MAX_RETRY_DELAY_S)
    return None


def classify_quota_error(error: BaseException) -> QuotaInfo:
    """Classify a 429/402/403 error using structured QuotaFailure/RetryInfo metadata first,
    distinguishing RPM, TPM, RPD (daily), and unknown temporary limits."""
    if not isinstance(error, APIStatusError) or error.status_code not in (402, 403, 429):
        return QuotaInfo()

    payload = _extract_error_payload(error)
    code = str(payload.get("code") or payload.get("status") or "")
    message = str(payload.get("message") or getattr(error, "message", "") or "")
    delay = retry_delay(error)

    details = payload.get("details")
    quota_tokens: list[str] = []
    if isinstance(details, list):
        for entry in details:
            if not isinstance(entry, dict):
                continue
            if "QuotaFailure" in str(entry.get("@type", "")) or "violations" in entry:
                for violation in entry.get("violations") or ():
                    if isinstance(violation, dict):
                        quota_tokens.append(str(violation.get("quotaId", "")))
                        quota_tokens.append(str(violation.get("quotaMetric", "")))
                        dims = violation.get("quotaDimensions")
                        if isinstance(dims, dict):
                            quota_tokens.extend(f"{k}={v}" for k, v in dims.items())

    structured_text = " ".join(quota_tokens).lower()
    if structured_text:
        if any(tok in structured_text for tok in ("perday", "requestsperday", "daily")):
            return QuotaInfo(kind="rpd", retry_after=delay, details=structured_text[:160])
        if any(tok in structured_text for tok in ("tokensperminute", "tpm", "input_token", "output_token")):
            return QuotaInfo(kind="tpm", retry_after=delay, details=structured_text[:160])
        if any(tok in structured_text for tok in ("perminute", "requestsperminute", "rpm")):
            return QuotaInfo(kind="rpm", retry_after=delay, details=structured_text[:160])

    # Fallback when structured details are absent: only mark RPD if explicitly daily/free_quota_exhausted.
    combined = f"{code} {message}".lower()
    if any(tok in combined for tok in ("free_quota_exhausted", "requests per day", "daily limit", "per day", "rpd")):
        return QuotaInfo(kind="rpd", retry_after=delay, details=code or "daily_limit")
    if any(tok in combined for tok in ("tokens per minute", "tpm")):
        return QuotaInfo(kind="tpm", retry_after=delay, details=code or "tpm")
    if any(tok in combined for tok in ("requests per minute", "rate limit", "rpm")):
        return QuotaInfo(kind="rpm", retry_after=delay, details=code or "rpm")
    if error.status_code == 429 or "quota" in combined or "resource_exhausted" in combined:
        return QuotaInfo(kind="unknown", retry_after=delay, details=code or "rate_or_quota")
    return QuotaInfo()


class GeminiRateLimiter:
    """Shared per-model rate limiter with rolling 60s window, minimum spacing, concurrency=1,
    and background-scoring pause while an application is active."""

    def __init__(self) -> None:
        self._concurrency = asyncio.Semaphore(1)
        self._lock = asyncio.Lock()
        self._windows: dict[str, deque[float]] = {}
        self._last_request: dict[str, float] = {}
        self._request_counts: dict[str, int] = {}
        self._active_applications = 0
        self._app_idle = asyncio.Event()
        self._app_idle.set()

    def limits_for(self, model: str) -> tuple[int, float]:
        normalized = model.removeprefix("models/").strip().lower()
        return MODEL_LIMITS.get(normalized, DEFAULT_MODEL_LIMIT)

    def count_for(self, model: str) -> int:
        return self._request_counts.get(model, 0)

    @property
    def total_requests(self) -> int:
        return sum(self._request_counts.values())

    @property
    def application_active(self) -> bool:
        return self._active_applications > 0

    @asynccontextmanager
    async def active_application(self):
        """Pause background scoring while an interactive/browser application is running."""
        self._active_applications += 1
        self._app_idle.clear()
        try:
            yield
        finally:
            self._active_applications = max(0, self._active_applications - 1)
            if self._active_applications == 0:
                self._app_idle.set()

    async def wait_if_background(self, *, is_background: bool) -> None:
        if is_background:
            await self._app_idle.wait()

    @asynccontextmanager
    async def slot(self, model: str, *, is_background: bool = False):
        """Acquire concurrency=1 slot after respecting RPM, spacing, and background pause."""
        await self.wait_if_background(is_background=is_background)
        async with self._concurrency:
            await self.wait_if_background(is_background=is_background)
            await self._pace(model)
            yield

    async def _pace(self, model: str) -> None:
        max_rpm, min_spacing = self.limits_for(model)
        while True:
            wait_s = 0.0
            async with self._lock:
                now = time.monotonic()
                window = self._windows.setdefault(model, deque())
                while window and now - window[0] >= 60.0:
                    window.popleft()

                last = self._last_request.get(model)
                if last is not None and (now - last) < min_spacing:
                    wait_s = max(wait_s, min_spacing - (now - last))

                if len(window) >= max_rpm:
                    wait_s = max(wait_s, 60.0 - (now - window[0]) + 0.05)

                if wait_s <= 0.0:
                    now = time.monotonic()
                    window.append(now)
                    self._last_request[model] = now
                    self._request_counts[model] = self._request_counts.get(model, 0) + 1
                    return
            await asyncio.sleep(wait_s)

    def reset(self) -> None:
        self._windows.clear()
        self._last_request.clear()
        self._request_counts.clear()
        self._active_applications = 0
        self._app_idle.set()


LIMITER = GeminiRateLimiter()


def is_retryable_error(error: BaseException) -> bool:
    """Whether an API error is transient and safe for bounded application-level retry."""
    quota = classify_quota_error(error)
    if quota.is_daily_exhausted:
        return False
    if isinstance(error, (APIConnectionError, APITimeoutError, RateLimitError)):
        return True
    return isinstance(error, APIStatusError) and (error.status_code == 408 or error.status_code >= 500)


async def execute_with_retries(
    model: str,
    call: Callable[[], Awaitable[Any]],
    *,
    is_background: bool = False,
    max_retries: int = MAX_RETRIES,
    on_retry: Callable[[int, float, BaseException, QuotaInfo], None] | None = None,
) -> Any:
    """Run a single logical API call through LIMITER with at most `max_retries` retries
    and bounded exponential backoff respecting Retry-After / Gemini RetryInfo."""
    for attempt in range(max_retries + 1):
        try:
            async with LIMITER.slot(model, is_background=is_background):
                return await call()
        except Exception as error:
            if attempt >= max_retries or not is_retryable_error(error):
                raise
            quota = classify_quota_error(error)
            backoff = min(MAX_RETRY_DELAY_S, BASE_BACKOFF_S * (2**attempt))
            delay = max(backoff, quota.retry_after or 0.0)
            delay = min(delay, MAX_RETRY_DELAY_S)
            if on_retry is not None:
                on_retry(attempt + 1, delay, error, quota)
            await asyncio.sleep(delay)
    raise RuntimeError("unreachable")
