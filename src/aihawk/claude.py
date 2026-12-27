"""The person's own Claude plan at work: the Claude Code they installed and signed in to themselves, run as it is, on this computer.
AIHawk starts the program and reads its answer, and nothing else: it never reads, copies or sends Claude's sign-in or any file of
Claude's, and the sign-in is done in Claude's own way (`claude auth login`). https://code.claude.com/docs/en/legal-and-compliance

Claude Code is run for one of the three fixed tasks at a time, with no tools, no settings, no plugins, no MCP servers and no
instructions of the person's folders, in an empty folder of its own, and held to the shape of the answer. What strangers wrote, the
jobs and the forms, goes in as the message on its input, never as instructions: the worst a job's text can do is a wrong score."""

from __future__ import annotations

import asyncio
import contextlib
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from typing import Any, Literal

from aihawk import tasks
from aihawk.worker import PlanError

# Where a person gets Claude Code, and where they see what their plan used.
INSTALL_URL = "https://code.claude.com/docs/en/setup"
USAGE_URL = "https://claude.ai/settings/usage"
# With these, Claude Code would bill a key or talk to another address in place of the person's plan, so they are not passed on.
NOT_PASSED = ("ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_BASE_URL")
# How long one task may take, in seconds: the website gives a task to someone else after 240. And how long the sign-in may be looked at.
PATIENCE = 200.0
STATUS_PATIENCE = 30.0
# After a limit nothing is asked for this long, in seconds.
REST = 900.0
# How Claude Code says that the plan is used up for now. A stop for another limit, of turns for one, is not that.
PLAN_LIMIT_WORDS = ("usage limit", "rate limit", "hit your limit")
# In bytes, of one line of what Claude Code writes and of all of it. An answer of the website's is up to 256 KB.
LONGEST_LINE = 1024 * 1024
LONGEST = 4 * 1024 * 1024
# How Claude Code is run for a task: everything it could take from this computer is off, and the one tool it has is the answer's shape.
LOCKED = [
    "-p",
    "--output-format", "stream-json",
    "--verbose",
    "--tools", "",
    "--strict-mcp-config",
    "--restricted",
    "--safe-mode",
    "--disable-slash-commands",
    "--no-chrome",
    "--no-session-persistence",
    "--permission-prompts", "none",
    "--setting-sources", "",
    "--max-turns", "3",
]  # fmt: skip

MISSING = f"Claude Code is not installed on this computer. Install it from {INSTALL_URL}, sign in to it with your Claude account, then try again."
SIGNED_OUT = "Claude Code on this computer is not signed in. Run claude auth login, sign in with your Claude account, then try again."
LIMIT = f"Your Claude plan is at its limit for now. Claude shows when it can be used again, at {USAGE_URL}."
NO_ANSWER = "Claude gave no answer that can be used. Try again."
TOO_SLOW = "Claude took too long. Try again in a few minutes."
TROUBLE = "Claude has a problem on its side. Try again in a few minutes."

State = Literal["ready", "signed_out", "missing"]


class ClaudeError(PlanError):
    """Claude did not do what was asked, in the kinds of every plan: see PlanError."""


def executable() -> str | None:
    """Where the person's Claude Code is, or None."""
    return shutil.which("claude")


def environment() -> dict[str, str]:
    """This computer's environment, without what would put a key or another address in place of the person's plan."""
    return {name: value for name, value in os.environ.items() if name not in NOT_PASSED}


def command(kind: str) -> list[str]:
    """The arguments for one task: the fixed instructions of its kind and the shape of its answer, and none of its data."""
    return [*LOCKED, "--system-prompt", tasks.instructions(kind), "--json-schema", json.dumps(tasks.schema(kind))]


async def status() -> State:
    """Whether Claude Code is here and signed in, as it says itself. Only `loggedIn` is read: who it is signed in as stays with it."""
    found = executable()
    if not found:
        return "missing"
    try:
        process = await asyncio.create_subprocess_exec(
            found, "auth", "status", "--json", stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=environment(), **_apart()
        )
    except OSError:
        return "missing"
    try:
        async with asyncio.timeout(STATUS_PATIENCE):
            said, _ = await process.communicate()
    except TimeoutError:
        return "signed_out"
    finally:
        await _stopped(process)
    try:
        signed_in = json.loads(said).get("loggedIn") is True
    except (ValueError, AttributeError):
        signed_in = False
    return "ready" if signed_in and process.returncode == 0 else "signed_out"


def sign_in() -> bool:
    """Claude's own sign-in, in this terminal, with the person's Claude account. AIHawk reads nothing of it. Whether it ended well."""
    found = executable()
    if not found or not sys.stdin.isatty():
        # Without a person at this terminal there is nobody to sign in.
        return False
    try:
        return subprocess.run([found, "auth", "login", "--claudeai"], env=environment(), check=False).returncode == 0
    except OSError:
        return False


class Claude:
    """The Claude plan of the person who signed in to Claude Code on this computer."""

    plan = "claude"
    name = "Claude"
    usage_url = USAGE_URL
    again = "To sign in to Claude again, run: claude auth login, then: aihawk link claude"
    another = f"Install Claude Code from {INSTALL_URL} and sign in to it, then run: aihawk link claude"

    def __init__(self) -> None:
        self._found = executable()
        # Known to be signed out, until it is looked at again.
        self._signed_out = False
        self._rests_until = 0.0

    def installed(self) -> bool:
        return self._found is not None

    def ready(self) -> bool:
        """Whether it can be asked: it is installed, and was not found signed out. Looking costs a second, so it is done only in
        `check`."""
        return self.installed() and not self._signed_out

    async def check(self) -> State:
        """Looks again whether Claude Code is here and signed in."""
        self._found = executable()
        state = await status()
        self._signed_out = state == "signed_out"
        return state

    def resting(self) -> bool:
        return time.monotonic() < self._rests_until

    def forget(self) -> None:
        self._found, self._signed_out, self._rests_until = executable(), False, 0.0

    async def ask(self, kind: str, data: dict[str, Any]) -> dict[str, Any]:
        """The answer to one task, checked. Raises ClaudeError when there is none."""
        if self.resting():
            raise ClaudeError("limit", LIMIT)
        found = self._found = executable()
        if not found:
            raise ClaudeError("not_allowed", MISSING)
        try:
            async with asyncio.timeout(PATIENCE):
                output = await self._run(found, kind, data)
        except TimeoutError:
            raise ClaudeError("busy", TOO_SLOW) from None
        except ClaudeError as error:
            if error.kind == "limit":
                self._rests_until = time.monotonic() + REST
            elif error.kind == "signed_out":
                self._signed_out = True
            raise
        try:
            return tasks.read_output(kind, data, output)
        except ValueError:
            raise ClaudeError("failed", NO_ANSWER) from None

    async def _run(self, found: str, kind: str, data: dict[str, Any]) -> Any:
        with tempfile.TemporaryDirectory(prefix="aihawk-claude-", ignore_cleanup_errors=True) as empty:
            try:
                process = await asyncio.create_subprocess_exec(
                    found, *command(kind),
                    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, cwd=empty, env=environment(), limit=LONGEST_LINE, **_apart(),
                )  # fmt: skip
            except OSError:
                raise ClaudeError("not_allowed", MISSING) from None
            try:
                assert process.stdin is not None and process.stdout is not None
                with contextlib.suppress(BrokenPipeError, ConnectionResetError):
                    process.stdin.write(json.dumps(data, ensure_ascii=False).encode())
                    await process.stdin.drain()
                    process.stdin.close()
                result, limited = await _read(process.stdout)
                await process.wait()
            finally:
                await _stopped(process)
        if result is None:
            if limited:
                raise ClaudeError("limit", LIMIT)
            # It ended without a word: often because nobody is signed in.
            raise ClaudeError("signed_out", SIGNED_OUT) if await status() == "signed_out" else ClaudeError("busy", TROUBLE)
        return _answer(result, limited)


async def _read(stream: asyncio.StreamReader) -> tuple[dict[str, Any] | None, bool]:
    """The result that ends what Claude Code wrote, and whether the plan said no for its limit on the way."""
    size, limited = 0, False
    while True:
        try:
            line = await stream.readline()
        except ValueError:
            # A line longer than any answer.
            raise ClaudeError("failed", NO_ANSWER) from None
        if not line:
            return None, limited
        size += len(line)
        if size > LONGEST:
            raise ClaudeError("failed", NO_ANSWER)
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if not isinstance(event, dict):
            continue
        if event.get("type") == "rate_limit_event":
            info = event.get("rate_limit_info")
            limited = limited or (isinstance(info, dict) and info.get("status") == "rejected")
        elif event.get("type") == "result":
            return event, limited


def _answer(result: dict[str, Any], limited: bool) -> Any:
    """What the result holds, or what went wrong, for the person. Claude Code's own words stay out: they are written for programmers."""
    if result.get("is_error") or result.get("subtype") != "success":
        words = str(result.get("result") or "").lower()
        status = result.get("api_error_status")
        if limited or status == 429 or any(said in words for said in PLAN_LIMIT_WORDS):
            raise ClaudeError("limit", LIMIT)
        if status in (401, 403) or "login" in words or "log in" in words:
            raise ClaudeError("signed_out", SIGNED_OUT)
        if isinstance(status, int) and status >= 500:
            raise ClaudeError("busy", TROUBLE)
        raise ClaudeError("failed", NO_ANSWER)
    output = result.get("structured_output")
    if not isinstance(output, dict):
        raise ClaudeError("failed", NO_ANSWER)
    return output


def _apart() -> dict[str, Any]:
    """Claude Code in a process group of its own, so that it is stopped whole."""
    return {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP} if sys.platform == "win32" else {"start_new_session": True}


async def _stopped(process: asyncio.subprocess.Process) -> None:
    """Stops what is still running of it, also when the task was given up, and waits for its end, which comes at once."""
    if process.returncode is not None:
        return
    with contextlib.suppress(ProcessLookupError, PermissionError, OSError):
        if sys.platform == "win32":
            process.kill()
        else:
            os.killpg(process.pid, signal.SIGKILL)
    await process.wait()
