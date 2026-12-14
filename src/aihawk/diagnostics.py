"""Rotating diagnostic logging under <workspace>/logs/diagnostics.log.

Logs API pacing, quota/rate-limit events, browser actions, watchdog detections, and application
outcomes while strictly masking credentials and never logging prompts, resumes, cookies, or PII."""

from __future__ import annotations

import json
import logging
import re
from contextlib import suppress
from datetime import UTC, datetime
from logging.handlers import RotatingFileHandler
from pathlib import Path
from typing import Any

LOG_DIR = "logs"
DIAGNOSTICS_FILE = "diagnostics.log"
MAX_BYTES = 1_000_000
BACKUP_COUNT = 5

# Mask Google API keys, AI Studio tokens (AQ....), OpenAI-style keys, and Bearer headers.
CREDENTIAL_PATTERNS = (
    re.compile(r"(?i)bearer\s+[A-Za-z0-9_.\-]{8,}"),
    re.compile(r"AIza[0-9A-Za-z_\-]{10,}"),
    re.compile(r"AQ\.[A-Za-z0-9_\-.]{10,}"),
    re.compile(r"sk-[A-Za-z0-9_\-]{6,}"),
)
EMAIL_PATTERN = re.compile(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}")

_REGISTERED_SECRETS: list[str] = []
_LOGGER: logging.Logger | None = None
_LOG_PATH: Path | None = None


def configure(workspace: Path, *secrets: str) -> Path:
    """Initialize rotating diagnostic logging under <workspace>/logs/diagnostics.log."""
    global _LOGGER, _LOG_PATH
    register_secrets(*secrets)
    log_dir = workspace / LOG_DIR
    log_dir.mkdir(parents=True, exist_ok=True)
    log_path = log_dir / DIAGNOSTICS_FILE

    if _LOG_PATH == log_path and _LOGGER is not None:
        return log_path

    logger = logging.getLogger("aihawk.diagnostics")
    logger.setLevel(logging.INFO)
    logger.propagate = False
    for handler in list(logger.handlers):
        logger.removeHandler(handler)
        handler.close()

    handler = RotatingFileHandler(log_path, maxBytes=MAX_BYTES, backupCount=BACKUP_COUNT, encoding="utf-8")
    handler.setFormatter(logging.Formatter("%(message)s"))
    logger.addHandler(handler)

    _LOGGER = logger
    _LOG_PATH = log_path
    return log_path


def register_secrets(*secrets: str) -> None:
    """Register literal credential values (including non-AIza keys) to always mask in logs."""
    for secret in secrets:
        cleaned = (secret or "").strip()
        if cleaned and cleaned not in _REGISTERED_SECRETS:
            _REGISTERED_SECRETS.append(cleaned)


def sanitize(text: str) -> str:
    """Mask all registered credentials, API key shapes, Bearer tokens, and email addresses."""
    out = text
    for secret in _REGISTERED_SECRETS:
        out = out.replace(secret, "[REDACTED_KEY]")
    for pattern in CREDENTIAL_PATTERNS:
        out = pattern.sub("[REDACTED_KEY]", out)
    out = EMAIL_PATTERN.sub("[REDACTED_EMAIL]", out)
    return out


def _clean_value(value: Any) -> Any:
    if isinstance(value, str):
        return sanitize(value)[:400]
    if isinstance(value, dict):
        return {
            str(k): ("[REDACTED]" if str(k).lower() in _BLOCKED_KEYS else _clean_value(v))
            for k, v in value.items()
        }
    if isinstance(value, (list, tuple)):
        return [_clean_value(v) for v in value[:20]]
    return value


_BLOCKED_KEYS = {"authorization", "cookie", "cookies", "password", "api_key", "key", "prompt", "cv", "resume"}


def log_event(event: str, **fields: Any) -> None:
    """Write one structured diagnostic record if diagnostics logging is configured."""
    if _LOGGER is None:
        return
    record = {
        "ts": datetime.now(UTC).isoformat(timespec="seconds"),
        "event": event,
        **{
            k: ("[REDACTED]" if k.lower() in _BLOCKED_KEYS else _clean_value(v))
            for k, v in fields.items()
            if v is not None
        },
    }
    with suppress(Exception):
        _LOGGER.info(json.dumps(record, ensure_ascii=False))


def reset() -> None:
    """Close handlers and clear state (for tests)."""
    global _LOGGER, _LOG_PATH
    if _LOGGER is not None:
        for handler in list(_LOGGER.handlers):
            _LOGGER.removeHandler(handler)
            handler.close()
    _LOGGER = None
    _LOG_PATH = None
    _REGISTERED_SECRETS.clear()
