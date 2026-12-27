"""Claude Code as the tests play it: a program named `claude`, first on the PATH, that writes down how it was run and answers as the
test says. Like the real one, it says whether it is signed in (`claude auth status`), and answers a task (`claude -p`) in stream-json."""

from __future__ import annotations

import json
import shutil
import stat
import sys
from pathlib import Path
from typing import Any

import pytest

from aihawk import claude

# The program. It reads what to do from plan.json beside it, and writes each run to runs.jsonl there.
SCRIPT = r'''
import json, os, sys, time
from pathlib import Path

here = Path(__file__).resolve().parent
plan = json.loads((here / "plan.json").read_text())
args = sys.argv[1:]
given = sys.stdin.read() if args[:1] == ["-p"] else ""
run = {"args": args, "cwd": os.getcwd(), "files": sorted(os.listdir(os.getcwd())), "stdin": given, "pid": os.getpid(),
       "env": sorted(name for name in os.environ if name.startswith(("ANTHROPIC_", "CLAUDE_CODE_USE_"))), "home": os.environ.get("HOME", "")}
with open(here / "runs.jsonl", "a") as out:
    out.write(json.dumps(run) + "\n")
if args == ["--version"]:
    print(f"{plan['version']} (Claude Code)")
    sys.exit(0)
if args[:2] == ["--setting-sources", ""]:
    args = args[2:]
if args[:2] == ["auth", "status"]:
    print(json.dumps({"loggedIn": plan["signedIn"], "authMethod": plan["authMethod"] if plan["signedIn"] else "none", "email": "jane@example.com"}))
    sys.exit(0 if plan["signedIn"] else 1)
if args[:2] == ["auth", "login"]:
    plan["signedIn"] = plan["signsIn"]
    (here / "plan.json").write_text(json.dumps(plan))
    sys.exit(0 if plan["signsIn"] else 1)
time.sleep(plan["sleep"])
if plan["killed"]:
    os.kill(os.getpid(), 9)
if plan["lines"] is not None:
    lines = plan["lines"]
elif not plan["signedIn"]:
    lines = [{"type": "result", "subtype": "success", "is_error": True, "result": "Not logged in · Please run /login"}]
elif plan["expired"]:
    # As the real Claude Code 2.1.357 says it when its sign-in ended and could not be renewed.
    said = "Failed to authenticate: OAuth session expired and could not be refreshed"
    lines = [{"type": "assistant", "error": "authentication_failed", "message": {"content": [{"type": "text", "text": said}]}},
             {"type": "result", "subtype": "success", "is_error": True, "api_error_status": None, "result": said}]
else:
    data = json.loads(given)
    if "jobs" in data:
        answer = {"scores": [{"listingId": job["listingId"], "reason": f"You know what {job['company']} asks for.", "value": 5 - at % 5} for at, job in enumerate(data["jobs"])]}
    else:
        answer = plan["answer"]
    lines = [{"type": "system", "subtype": "init", "apiKeySource": plan["keySource"]}, {"type": "result", "subtype": "success", "is_error": False, "result": "", "structured_output": answer}]
for line in lines:
    # {cwd} stands for the folder it runs in, which a test cannot know before.
    print((line if isinstance(line, str) else json.dumps(line)).replace("{cwd}", os.getcwd()), flush=True)
if plan["leaves"]:
    # A helper that outlives it and holds its output open.
    import subprocess
    helper = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
    (here / "helper").write_text(str(helper.pid))
time.sleep(plan["stays"])
sys.exit(plan["exit"])
'''


class FakeClaude:
    """The person's Claude Code, installed and signed in, unless a test says otherwise."""

    def __init__(self, folder: Path) -> None:
        self.folder = folder
        folder.mkdir(parents=True, exist_ok=True)
        program = folder / "claude"
        program.write_text(f"#!{sys.executable}\n{SCRIPT}", encoding="utf-8")
        program.chmod(program.stat().st_mode | stat.S_IXUSR)
        self.plan: dict[str, Any] = {
            "signedIn": True, "signsIn": True, "authMethod": "claude.ai", "version": "2.1.357", "expired": False, "sleep": 0, "lines": None, "exit": 0, "answer": {},
            "keySource": "none", "killed": False, "leaves": False, "stays": 0,
        }  # fmt: skip
        self.save()

    def save(self) -> None:
        (self.folder / "plan.json").write_text(json.dumps(self.plan), encoding="utf-8")

    def set(self, **changes: Any) -> None:
        self.plan |= changes
        self.save()

    def signed_in(self) -> bool:
        return json.loads((self.folder / "plan.json").read_text(encoding="utf-8"))["signedIn"]

    def runs(self) -> list[dict[str, Any]]:
        path = self.folder / "runs.jsonl"
        return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()] if path.is_file() else []

    def tasks(self) -> list[dict[str, Any]]:
        return [run for run in self.runs() if run["args"][:1] == ["-p"]]


def installed(folder: Path, monkeypatch: pytest.MonkeyPatch) -> FakeClaude:
    """Claude Code on this computer, found where a person's would be found, in place of any real one."""
    if sys.platform == "win32":
        pytest.skip("the fake Claude Code is a script that Windows does not run by its name")
    made = FakeClaude(folder)
    monkeypatch.setattr(claude, "executable", lambda: shutil.which("claude", path=str(folder)))
    return made
