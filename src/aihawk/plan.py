"""The person's own ChatGPT plan at work: it does one of the three fixed tasks and nothing else. The model has no tools, is held to the
shape of the answer, and is given what strangers wrote as data. https://developers.openai.com/siwc/token-sharing-open-source"""

from __future__ import annotations

import asyncio
import json
import time
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from typing import Any

import httpx

from aihawk import chatgpt, tasks
from aihawk.chatgpt import RESOURCE, SIGNED_OUT, TROUBLE, UNREACHABLE, USAGE_URL, ChatGpt, ChatGptError, code_in

# How long one task may take, in seconds. The website gives a task to someone else after 240.
PATIENCE = 200.0
# Between two tries when ChatGPT has a problem on its side.
PAUSES = (1.0, 4.0)
# After a limit nothing is asked for this long, in seconds: OpenAI does not say when the plan can be used again.
REST = 900.0
# In characters. The website takes 256 KB.
LONGEST_ANSWER = 64 * 1024

LIMIT_CODE = "subscription_sharing_usage_limit_exceeded"
# What an answer that has begun can end with, and that another try may not.
MAY_PASS = {"server_error", "server_is_overloaded", "rate_limit_exceeded", "subscription_sharing_usage_unavailable", "subscription_sharing_user_unavailable"}
LIMIT = "Your ChatGPT plan is at its limit for now. ChatGPT shows when it can be used again, at chatgpt.com/settings/usage."
NOT_ELIGIBLE = "This ChatGPT account cannot use its plan in AIHawk."
NO_ANSWER = "ChatGPT gave no answer that can be used. Try again."


class _NoShape(Exception):
    """The service does not take the shape of the answer as a setting."""


class Plan:
    """The plan of the ChatGPT account this computer is signed in to."""

    plan = "chatgpt"
    name = "ChatGPT"
    usage_url = USAGE_URL
    again = "To sign in to ChatGPT again, run: aihawk link chatgpt"
    another = "To use another ChatGPT account, run: aihawk link --sign-out, then: aihawk link chatgpt"

    def __init__(self, account: ChatGpt) -> None:
        self.account = account
        self._models: list[tuple[str, str]] = []
        self._asks_models = asyncio.Lock()
        self._takes_shape = True
        self._rests_until = 0.0

    def ready(self) -> bool:
        """Whether this computer is signed in to ChatGPT."""
        return self.account.signed_in()

    def resting(self) -> bool:
        """Whether the plan was at its limit a short time ago."""
        return time.monotonic() < self._rests_until

    def sure(self) -> bool:
        return True  # ChatGPT's plan has no paid extra usage that goes on by itself.

    def forget(self) -> None:
        """Another account, or a new sign-in: its models and its limit are other ones."""
        self._models, self._rests_until = [], 0.0

    async def models(self) -> list[tuple[str, str]]:
        """The models the plan offers, each with the name to call it by and the name to show, in ChatGPT's order. Asked for once, by
        whichever task is first."""
        async with self._asks_models:
            if not self._models:
                async with self._answered("GET", "/models") as response:
                    await response.aread()
                try:
                    listed = [model for model in response.json()["models"] if model["visibility"] == "list"]
                    self._models = [(model["slug"], str(model.get("display_name") or model["slug"])) for model in listed]
                except (ValueError, KeyError, TypeError):
                    raise ChatGptError("failed", TROUBLE) from None
            if not self._models:
                raise ChatGptError("not_allowed", NOT_ELIGIBLE)
            return self._models

    async def model(self) -> str:
        """The model the person chose, while the plan still has it, or the first one."""
        slugs = [slug for slug, _ in await self.models()]
        chosen = self.account.model()
        return chosen if chosen in slugs else slugs[0]

    async def ask(self, kind: str, data: dict[str, Any]) -> dict[str, Any]:
        """The answer to one task, checked. Raises ChatGptError when there is none."""
        if self.resting():
            raise ChatGptError("limit", LIMIT)
        try:
            async with asyncio.timeout(PATIENCE):
                return tasks.read_output(kind, data, json.loads(await self._written(kind, data)))
        except TimeoutError:
            raise ChatGptError("busy", "ChatGPT took too long. Try again in a few minutes.") from None
        except ValueError:
            raise ChatGptError("failed", NO_ANSWER) from None
        except ChatGptError as error:
            if error.kind == "limit":
                self._rests_until = time.monotonic() + REST
            raise

    async def _written(self, kind: str, data: dict[str, Any]) -> str:
        """What the model writes. Asked again after a problem on ChatGPT's side, which may be over a moment later."""
        pauses = iter(PAUSES)
        while True:
            shaped = self._takes_shape
            try:
                return await self._write(kind, data, shaped)
            except _NoShape:
                if not shaped:
                    raise ChatGptError("failed", NO_ANSWER) from None
                self._takes_shape = False
            except ChatGptError as error:
                pause = next(pauses, None) if error.kind == "busy" else None
                if pause is None:
                    raise
                await asyncio.sleep(pause)

    async def _write(self, kind: str, data: dict[str, Any], shaped: bool) -> str:
        words, shape = tasks.instructions(kind), tasks.schema(kind)
        # Half an emoji, cut by the website, becomes a question mark: nothing can send it as it is.
        given = json.dumps(data, ensure_ascii=False).encode("utf-8", "replace").decode()
        request: dict[str, Any] = {"model": await self.model(), "store": False, "stream": True, "input": [{"role": "user", "content": given}]}
        if shaped:
            request |= {"instructions": words, "text": {"format": {"type": "json_schema", "name": kind, "strict": True, "schema": shape}}}
        else:
            request["instructions"] = f"{words}\n\nAnswer with one JSON object of this schema and nothing around it:\n{json.dumps(shape)}"
        text = ""
        async with self._answered("POST", "/responses", json=request) as response:
            async for event in _events(response):
                if event["type"] == "response.output_text.delta":
                    text += str(event.get("delta") or "")
                    if len(text) > LONGEST_ANSWER:
                        raise ChatGptError("failed", NO_ANSWER)
                elif event["type"] == "response.completed":
                    # Without the setting, a model may put a frame around it.
                    return text[text.find("{") : text.rfind("}") + 1]
                elif event["type"] in ("response.failed", "response.incomplete", "error"):
                    # A limit can also come here, in the middle of an answer.
                    raise _refusal(200, event.get("response") or event)
        # It ended, and nobody said that it was whole.
        raise ChatGptError("busy", TROUBLE)

    @asynccontextmanager
    async def _answered(self, method: str, path: str, refused: str = "", **request: Any) -> AsyncIterator[httpx.Response]:
        """A call with the person's token, that was not refused. The token goes to OpenAI's one address: a redirect is not followed."""
        token = await asyncio.to_thread(self.account.access_token, refused)
        request["headers"] = {"Authorization": f"Bearer {token}"}
        openai = httpx.AsyncClient(base_url=RESOURCE, transport=chatgpt.transport(), timeout=httpx.Timeout(15.0, read=120.0), follow_redirects=False)
        try:
            async with openai, openai.stream(method, path, **request) as response:
                if response.is_success:
                    yield response
                    return
                body = await response.aread()
        except httpx.TransportError:
            raise ChatGptError("busy", UNREACHABLE) from None
        if response.status_code == 401 and not refused:
            # A token can end before its time. A new one is tried once.
            async with self._answered(method, path, token, **request) as response:
                yield response
            return
        if response.status_code == 401:
            # A new one is refused too, so this sign-in is over.
            await asyncio.to_thread(self.account.sign_out)
        raise _refusal(response.status_code, body)


def _refusal(status: int, body: Any) -> Exception:
    """What a refusal means for the person. OpenAI's own words stay out: they are written for programmers."""
    if isinstance(body, bytes):
        try:
            body = json.loads(body)
        except ValueError:
            body = {}
    code = code_in(body)
    if code == LIMIT_CODE:
        return ChatGptError("limit", LIMIT)
    if status == 401:
        return ChatGptError("signed_out", SIGNED_OUT)
    if status == 403:
        return ChatGptError("not_allowed", NOT_ELIGIBLE)
    if status == 429 or status >= 500 or code in MAY_PASS:
        return ChatGptError("busy", TROUBLE)
    error = body.get("error") if isinstance(body, dict) else None
    if status == 400 and isinstance(error, dict) and str(error.get("param") or "").startswith("text"):
        return _NoShape()
    return ChatGptError("failed", NO_ANSWER)


async def _events(response: httpx.Response) -> AsyncIterator[dict[str, Any]]:
    """The events of an answer. Split here at the line feed alone: httpx also splits at characters that a text may contain."""
    kept = b""
    async for piece in response.aiter_bytes():
        *lines, kept = (kept + piece).split(b"\n")
        for line in lines:
            if line.startswith(b"data:"):
                event = json.loads(line[5:])
                if isinstance(event, dict) and isinstance(event.get("type"), str):
                    yield event
