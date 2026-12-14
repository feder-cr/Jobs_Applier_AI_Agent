"""Verify Google Gemini free-tier API connectivity, model availability, structured JSON output, and tool calling.

Usage (PowerShell):
    $env:GEMINI_API_KEY = "your-api-key"
    python test_gemini.py
"""

from __future__ import annotations

import asyncio
import json
import os
import sys
from pathlib import Path

from openai import AsyncOpenAI

from aihawk.config import DEFAULT_BASE_URL, DEFAULT_MODEL, KEY_ENV, KEY_URL, default_home, load_config
from aihawk.llm import explain, quota_exhausted, refused, sanitize_schema, strip_json_fences


def _load_api_key() -> str:
    env_key = os.environ.get(KEY_ENV, "").strip()
    if env_key:
        return env_key
    config = load_config(default_home())
    return config.api_key()


def _mask_hint(key: str) -> str:
    if len(key) <= 4:
        return "****"
    return f"set (length {len(key)})"


async def run_checks(model: str) -> int:
    key = _load_api_key()
    if not key:
        print(f"[FAIL] {KEY_ENV} is not set.")
        print(f"Get a free Gemini API key at: {KEY_URL}")
        print(f'Then in PowerShell run: $env:{KEY_ENV} = "YOUR_KEY"')
        return 1

    print(f"[OK] {KEY_ENV} is {_mask_hint(key)} (value hidden).")
    print(f"[INFO] Endpoint: {DEFAULT_BASE_URL}")
    print(f"[INFO] Target model: {model}")

    client = AsyncOpenAI(base_url=DEFAULT_BASE_URL, api_key=key, max_retries=2, timeout=30.0)

    # 1. Check model availability
    try:
        listed = await client.get("/models", cast_to=dict)
        models = [item.get("id", "") for item in (listed.get("data") or []) if isinstance(item, dict)]
        short_names = {m.removeprefix("models/") for m in models}
        if model in short_names or model in models:
            print(f"[OK] Model '{model}' is available ({len(models)} models listed).")
        else:
            flash_models = sorted(name for name in short_names if "flash" in name.lower())[:8]
            print(f"[WARN] Model '{model}' was not found in /models list.")
            if flash_models:
                print(f"       Available Flash models: {', '.join(flash_models)}")
    except Exception as error:  # noqa: BLE001
        return _report_error("Model availability check", error)

    # 2. Basic text generation
    try:
        resp = await client.chat.completions.create(
            model=model,
            messages=[{"role": "user", "content": "Reply with exactly the word: READY"}],
            max_tokens=16,
        )
        text = (resp.choices[0].message.content or "").strip()
        print(f"[OK] Basic text generation succeeded: {text!r}")
    except Exception as error:  # noqa: BLE001
        return _report_error("Basic text generation", error)

    # 3. Structured JSON output
    schema = sanitize_schema(
        {
            "type": "object",
            "additionalProperties": False,
            "required": ["status", "score"],
            "properties": {
                "status": {"type": "string", "enum": ["ok", "fail"]},
                "score": {"type": "number"},
            },
        }
    )
    try:
        resp = await client.chat.completions.create(
            model=model,
            messages=[
                {"role": "system", "content": "Return JSON matching the schema."},
                {"role": "user", "content": "Set status to 'ok' and score to 1.0."},
            ],
            response_format={"type": "json_schema", "json_schema": {"name": "health_check", "strict": True, "schema": schema}},
        )
        raw = resp.choices[0].message.content or ""
        parsed = json.loads(strip_json_fences(raw))
        print(f"[OK] Structured JSON output succeeded: {parsed}")
    except Exception as error:  # noqa: BLE001
        return _report_error("Structured JSON output", error)

    # 4. Tool calling
    tools = [
        {
            "type": "function",
            "function": {
                "name": "ping_tool",
                "description": "Echo a short status string.",
                "parameters": {
                    "type": "object",
                    "properties": {"message": {"type": "string"}},
                    "required": ["message"],
                },
            },
        }
    ]
    try:
        resp = await client.chat.completions.create(
            model=model,
            messages=[{"role": "user", "content": "Call ping_tool with message='hello'."}],
            tools=tools,
            tool_choice="auto",
        )
        tool_calls = resp.choices[0].message.tool_calls or []
        if tool_calls:
            print(f"[OK] Tool calling succeeded: {tool_calls[0].function.name}({tool_calls[0].function.arguments})")
        else:
            print("[WARN] Model replied without invoking ping_tool.")
    except Exception as error:  # noqa: BLE001
        return _report_error("Tool calling", error)

    print("\nAll Gemini API checks completed successfully.")
    return 0


def _report_error(stage: str, error: Exception) -> int:
    if refused(error):
        kind = "Authentication error"
    elif quota_exhausted(error):
        kind = "Quota exhausted"
    else:
        kind = type(error).__name__
    print(f"[FAIL] {stage} failed ({kind}): {explain(error, step='try again.')}")
    return 1


def main() -> int:
    model = sys.argv[1] if len(sys.argv) > 1 else DEFAULT_MODEL
    if Path("src").is_dir() and str(Path("src").resolve()) not in sys.path:
        sys.path.insert(0, str(Path("src").resolve()))
    return asyncio.run(run_checks(model))


if __name__ == "__main__":
    raise SystemExit(main())
