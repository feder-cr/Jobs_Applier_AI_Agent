"""The person's own Claude plan at work: the Claude Code they installed and signed in to themselves, run as it is, on this computer.
AIHawk starts the program and reads its answer, and nothing else: it never reads, copies or sends Claude's sign-in or any file of
Claude's, and the sign-in is done in Claude's own way (`claude auth login`). https://code.claude.com/docs/en/legal-and-compliance

Claude Code is run for one of the three fixed tasks at a time, with no tools, no settings, no plugins, no MCP servers and no
instructions of the person's folders, in an empty folder of its own, and held to the shape of the answer. What strangers wrote, the
jobs and the forms, goes in as the message on its input, never as instructions. A job's text can still steer the answer. Claude Code
tells the model the email address of its Claude account and the folder it runs in, so those are taken out of each answer."""

from __future__ import annotations

import asyncio
import contextlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any, Literal

from aihawk import tasks
from aihawk.worker import PlanError

# Where a person gets Claude Code, and where they see what their plan used.
INSTALL_URL = "https://code.claude.com/docs/en/setup"
USAGE_URL = "https://claude.ai/settings/usage"
BILLING_URL = "https://claude.ai/settings/billing"
# With these, Claude Code would bill a key, a company's cloud account or another address in place of the person's plan, so they are
# not passed on.
NOT_PASSED = (
    "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_BASE_URL", "ANTHROPIC_CUSTOM_HEADERS",
    "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY", "CLAUDE_CODE_USE_MANTLE",
    "CLAUDE_CODE_USE_ANTHROPIC_AWS", "CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD",
)  # fmt: skip
# How Claude Code says it is signed in with a Claude plan: in the app, or with a token of `claude setup-token`. Others bill a key or
# a cloud account.
PLAN_SIGN_INS = ("claude.ai", "oauth_token")
# The oldest Claude Code that knows every flag of LOCKED: --permission-prompts came in 2.1.259.
OLDEST = (2, 1, 259)
# How long one task may take, in seconds: the website gives a task to someone else after 240. And how long the sign-in may be looked at.
PATIENCE = 200.0
STATUS_PATIENCE = 30.0
# How long it is waited for to end after its answer, or after it was stopped.
PARTING = 5.0
# After a limit nothing is asked for this long, in seconds. After paid extra usage, until the plan can be used again, up to a week.
REST = 900.0
LONGEST_REST = 7 * 24 * 3600.0
# How Claude Code says that the plan is used up for now. A stop for another limit, of turns for one, is not that, and neither is a
# short limit of Anthropic's, which it calls "not your usage limit".
PLAN_LIMIT_WORDS = ("usage limit", "hit your limit")
NOT_THE_PLANS = "not your usage limit"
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
    # Without it Claude Code reads any file a message names with @, such as @~/.ssh/id_rsa in a job's text, even with no tools.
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
NATIVE = f"On Windows, AIHawk needs Claude Code from its own installer, not from npm. Install it from {INSTALL_URL}, then try again."
SIGNED_OUT = "Claude Code on this computer is not signed in with a Claude plan. Run claude auth login, sign in with your Claude account, then try again."
NOT_ALLOWED = f"This Claude account cannot use a Claude plan here now. See its plan at {BILLING_URL}, then try again."
TOO_OLD = "Claude Code on this computer may be too old for this. Run claude update, then try again."
LIMIT = f"Your Claude plan is at its limit for now. Claude shows when it can be used again, at {USAGE_URL}."
NO_ANSWER = "Claude gave no answer that can be used. Try again."
TOO_SLOW = "Claude took too long. Try again in a few minutes."
TROUBLE = "Claude has a problem on its side. Try again in a few minutes."

State = Literal["ready", "signed_out", "missing", "old"]
# What stands in an answer for an email address or a folder of this computer.
HIDDEN = "[hidden]"
EMAIL = re.compile(r"(?<![\w.+-])[\w.+-]+@[\w-]+(?:\.[\w-]+)+")


class ClaudeError(PlanError):
    """Claude did not do what was asked, in the kinds of every plan: see PlanError."""


def executable() -> str | None:
    """Where the person's Claude Code is, or None. On Windows, the program of one from npm, or None if there is none."""
    found = _which()
    if found and sys.platform == "win32" and found.lower().endswith((".cmd", ".bat")):
        # Windows runs a .cmd through cmd.exe, which cuts the instructions at their first line break.
        return next((str(program) for program in _npm_programs(found) if program.is_file()), None)
    return found


def _which() -> str | None:
    if sys.platform == "win32":
        # Or Windows takes one that lies in the folder the person happens to be in, such as their downloads.
        os.environ["NoDefaultCurrentDirectoryInExePath"] = "1"
    found = shutil.which("claude")
    # A task runs in another folder, where a place told from this one would be nowhere.
    return os.path.abspath(found) if found else None


def why_missing() -> str:
    """What to tell a person whose Claude Code was not found."""
    found = _which()
    return NATIVE if found and sys.platform == "win32" and found.lower().endswith((".cmd", ".bat")) else MISSING


def _npm_programs(script: str) -> list[Path]:
    """Where npm puts the program of Claude Code for the script it wrote: beside it when installed for all folders, one folder up when
    installed in a folder's node_modules."""
    here = Path(script).parent
    return [
        here / "node_modules" / "@anthropic-ai" / "claude-code" / "bin" / "claude.exe",
        here.parent / "@anthropic-ai" / "claude-code" / "bin" / "claude.exe",
    ]


def environment() -> dict[str, str]:
    """This computer's environment, without what would put a key or another address in place of the person's plan."""
    return {name: value for name, value in os.environ.items() if name not in NOT_PASSED}


def command(kind: str) -> list[str]:
    """The arguments for one task: the fixed instructions of its kind and the shape of its answer, and none of its data."""
    return [*LOCKED, "--system-prompt", tasks.instructions(kind), "--json-schema", json.dumps(tasks.schema(kind))]


async def status() -> State:
    """Whether Claude Code is here and signed in with a Claude plan, as it says itself, with none of the person's settings, as a task
    runs. Only `loggedIn` and `authMethod` are read."""
    found = executable()
    if not found:
        return "missing"
    try:
        process = await asyncio.create_subprocess_exec(
            found, "--setting-sources", "", "auth", "status", "--json",
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=environment(), **_apart(),
        )  # fmt: skip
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
        told = json.loads(said)
        signed_in = told.get("loggedIn") is True and told.get("authMethod") in PLAN_SIGN_INS
    except (ValueError, AttributeError):
        signed_in = False
    return "ready" if signed_in and process.returncode == 0 else "signed_out"


async def too_old() -> bool:
    """Whether Claude Code says it is older than OLDEST. One that does not say is not held back here."""
    found = executable()
    if not found:
        return False
    try:
        process = await asyncio.create_subprocess_exec(
            found, "--version", stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=environment(), **_apart()
        )
    except OSError:
        return False
    try:
        async with asyncio.timeout(STATUS_PATIENCE):
            said, _ = await process.communicate()
    except TimeoutError:
        return False
    finally:
        await _stopped(process)
    version = re.match(rb"\s*(\d+)\.(\d+)\.(\d+)", said)
    return version is not None and tuple(int(part) for part in version.groups()) < OLDEST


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

    def __init__(self, rest: Path | None = None) -> None:
        """`rest` is where it is kept until when nothing is asked after paid extra usage, so that a new start asks nothing either."""
        self._found = executable()
        # Known to be signed out, until it is looked at again.
        self._signed_out = False
        # It was seen signed in with a plan, and an answer came that the plan paid for.
        self._looked, self._plan_paid = False, False
        self._looking = asyncio.Lock()
        self._rest = rest
        # In seconds since 1970.
        self._rests_until = _kept_rest(rest)

    def installed(self) -> bool:
        return self._found is not None

    def ready(self) -> bool:
        """Whether it can be asked: it is installed, and was not found signed out. Looking costs a second, so it is done only in
        `check`."""
        return self.installed() and not self._signed_out

    async def check(self) -> State:
        """Looks again whether Claude Code is here, new enough and signed in."""
        self._found = executable()
        if self._found and await too_old():
            return "old"
        state = await status()
        self._signed_out, self._looked = state == "signed_out", state == "ready"
        return state

    def resting(self) -> bool:
        return time.time() < self._rests_until

    def sure(self) -> bool:
        return self._plan_paid

    def forget(self) -> None:
        self._found, self._signed_out, self._rests_until = executable(), False, 0.0
        self._looked, self._plan_paid = False, False
        if self._rest:
            self._rest.unlink(missing_ok=True)

    async def ask(self, kind: str, data: dict[str, Any]) -> dict[str, Any]:
        """The answer to one task, checked. Raises ClaudeError when there is none."""
        if self.resting():
            raise ClaudeError("limit", LIMIT)
        found = self._found = executable()
        if not found:
            raise ClaudeError("not_allowed", why_missing())
        async with self._looking:
            # The person may have signed in to Claude Code with something else since they chose it here.
            state = "ready" if self._looked else await self.check()
        if state != "ready":
            raise ClaudeError("signed_out", SIGNED_OUT) if state == "signed_out" else ClaudeError("not_allowed", TOO_OLD if state == "old" else why_missing())
        try:
            async with asyncio.timeout(PATIENCE):
                output, folder = await self._run(found, kind, data)
        except TimeoutError:
            raise ClaudeError("busy", TOO_SLOW) from None
        except ClaudeError as error:
            if error.kind == "limit":
                self._rests_until = time.time() + REST
            elif error.kind == "signed_out":
                self._signed_out = True
            raise
        try:
            return _neutral(tasks.read_output(kind, data, output), data, folder)
        except ValueError:
            raise ClaudeError("failed", NO_ANSWER) from None

    async def _run(self, found: str, kind: str, data: dict[str, Any]) -> tuple[Any, str]:
        """The answer of Claude Code, and the folder it ran in."""
        with tempfile.TemporaryDirectory(prefix="aihawk-claude-", ignore_cleanup_errors=True) as empty:
            try:
                process = await asyncio.create_subprocess_exec(
                    found, *command(kind),
                    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, cwd=empty, env=environment(), limit=LONGEST_LINE, **_apart(),
                )  # fmt: skip
            except OSError:
                raise ClaudeError("not_allowed", why_missing()) from None
            try:
                assert process.stdin is not None and process.stdout is not None
                # Every @ is written \u0040, the same in JSON, so that no file is named to Claude Code with @. Half an emoji, cut by
                # the website, becomes a question mark.
                given = json.dumps(data, ensure_ascii=False).replace("@", "\\u0040")
                with contextlib.suppress(BrokenPipeError, ConnectionResetError):
                    process.stdin.write(given.encode("utf-8", "replace"))
                    await process.stdin.drain()
                    process.stdin.close()
                result, said, resets = await _read(process.stdout)
                await _ended(process)
            finally:
                await _stopped(process)
        if result is None:
            if "limit" in said:
                raise ClaudeError("limit", LIMIT)
            if process.returncode is not None and process.returncode < 0:
                # Something on this computer ended it, which says nothing of the plan.
                raise ClaudeError("failed", NO_ANSWER)
            # It ended without a word: often because nobody is signed in, or because it is too old for one of LOCKED.
            raise ClaudeError("signed_out", SIGNED_OUT) if await status() == "signed_out" else ClaudeError("not_allowed", TOO_OLD)
        if "overage" in said:
            # Past the plan's limit Claude Code goes on with paid extra usage. Only the plan is used: the answer that came is kept,
            # and nothing more is asked until the plan can be used again.
            waits = resets - time.time() if resets else REST
            self._rests_until = time.time() + min(max(waits, REST), LONGEST_REST)
            if self._rest:
                self._rest.parent.mkdir(parents=True, exist_ok=True)
                self._rest.write_text(str(int(self._rests_until)), encoding="utf-8")
        self._plan_paid = "overage" not in said
        return _answer(result, said), empty


async def _read(stream: asyncio.StreamReader) -> tuple[dict[str, Any] | None, set[str], float | None]:
    """The result that ends what Claude Code wrote, and what was said on the way: "limit" when the plan said no for its limit,
    "overage" when paid extra usage was used, and the error of an answer, such as "authentication_failed". And when the plan's
    limit ends, in seconds since 1970, when it said."""
    size, resets = 0, None
    said: set[str] = set()
    while True:
        try:
            line = await stream.readline()
        except ValueError:
            # A line longer than any answer.
            raise ClaudeError("failed", NO_ANSWER) from None
        if not line:
            return None, said, resets
        size += len(line)
        if size > LONGEST:
            raise ClaudeError("failed", NO_ANSWER)
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if not isinstance(event, dict):
            continue
        if event.get("type") == "system" and event.get("apiKeySource") not in (None, "none"):
            # It says so before it asks Anthropic anything: this would bill a key.
            raise ClaudeError("signed_out", SIGNED_OUT)
        info = event.get("rate_limit_info")
        if event.get("type") == "rate_limit_event" and isinstance(info, dict):
            # A short limit of Anthropic's is "rejected" too, but names no limit of the plan and no time it ends.
            if info.get("status") == "rejected" and (info.get("rateLimitType") or info.get("resetsAt")):
                said.add("limit")
            if info.get("isUsingOverage") is True:
                said.add("overage")
            if isinstance(info.get("resetsAt"), (int, float)):
                resets = float(info["resetsAt"])
        elif event.get("type") == "assistant" and isinstance(event.get("error"), str):
            said.add(event["error"])
        elif event.get("type") == "result":
            return event, said, resets


def _answer(result: dict[str, Any], said: set[str]) -> Any:
    """What the result holds, or what went wrong, for the person. Claude Code's own words stay out: they are written for programmers."""
    if result.get("is_error") or result.get("subtype") != "success":
        words = str(result.get("result") or "").lower()
        status = result.get("api_error_status")
        if "limit" in said or any(limit in words.replace(NOT_THE_PLANS, "") for limit in PLAN_LIMIT_WORDS):
            raise ClaudeError("limit", LIMIT)
        if status == 403:
            # The plan ended, or a payment is due.
            raise ClaudeError("not_allowed", NOT_ALLOWED)
        signed_out = status == 401 or "authentication_failed" in said
        if signed_out or any(sign_in in words for sign_in in ("login", "log in", "failed to authenticate")):
            raise ClaudeError("signed_out", SIGNED_OUT)
        if status == 429 or "rate_limit" in said or (isinstance(status, int) and status >= 500):
            raise ClaudeError("busy", TROUBLE)
        raise ClaudeError("failed", NO_ANSWER)
    output = result.get("structured_output")
    if not isinstance(output, dict):
        raise ClaudeError("failed", NO_ANSWER)
    return output


def _neutral(output: Any, data: dict[str, Any], folder: str) -> Any:
    """The answer with every email address that is not in the task's data, and the folder Claude Code ran in, put as HIDDEN."""
    known = {found.lower() for text in _texts(data) for found in EMAIL.findall(text)}
    places = sorted({folder, os.path.realpath(folder), Path(folder).name}, key=len, reverse=True)

    def clean(value: Any) -> Any:
        if isinstance(value, str):
            # An @ the model copied as it was given, \u0040, is an @ again.
            value = EMAIL.sub(lambda found: found[0] if found[0].lower() in known else HIDDEN, value.replace("\\u0040", "@"))
            for place in places:
                value = value.replace(place, HIDDEN)
            return value
        if isinstance(value, list):
            return [clean(item) for item in value]
        if isinstance(value, dict):
            return {name: clean(item) for name, item in value.items()}
        return value

    return clean(output)


def _apart() -> dict[str, Any]:
    """Claude Code in a process group of its own, so that it is stopped whole."""
    return {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP} if sys.platform == "win32" else {"start_new_session": True}


async def _stopped(process: asyncio.subprocess.Process) -> None:
    """Stops what is still running of it, also when the task was given up, and a helper it left behind."""
    with contextlib.suppress(ProcessLookupError, PermissionError, OSError):
        if sys.platform != "win32":
            os.killpg(process.pid, signal.SIGKILL)
        elif process.returncode is None:
            process.kill()
    await _ended(process)
    if transport := getattr(process, "_transport", None):
        # Its pipes, which Python otherwise leaves for later and complains about when AIHawk ends in the meantime.
        transport.close()


async def _ended(process: asyncio.subprocess.Process) -> None:
    """Waits for its end, but not for long: one that has answered may stay, or something else may hold its output open."""
    with contextlib.suppress(TimeoutError):
        async with asyncio.timeout(PARTING):
            await process.wait()


def _kept_rest(path: Path | None) -> float:
    try:
        until = float(path.read_text(encoding="utf-8")) if path else 0.0
    except (OSError, ValueError):
        return 0.0
    # A clock that was wrong when it was written does not hold the plan back longer than a rest can be.
    return until if until - time.time() <= LONGEST_REST else 0.0


def _texts(value: Any) -> list[str]:
    """Every text in the task's data, keys too, as it is: the addresses in it are matched as the model reads them."""
    if isinstance(value, str):
        return [value]
    if isinstance(value, list):
        return [text for item in value for text in _texts(item)]
    if isinstance(value, dict):
        return [text for name, item in value.items() for text in (name, *_texts(item))]
    return []
