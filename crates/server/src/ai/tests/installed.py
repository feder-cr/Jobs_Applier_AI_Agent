"""A person's computer with the terminal that is installed on it today, for installed.rs. ChatGPT and Claude Code are the ones that the
terminal's own tests play. Its arguments: the folder of those tests, the plan, and an empty folder for this computer. What the plan
answers to anything but jobs to score is in answer.json there."""

import asyncio
import json
import os
import sys
from pathlib import Path

tests, plan, folder = sys.argv[1], sys.argv[2], Path(sys.argv[3])
sys.path.insert(0, tests)

from aihawk import chatgpt, claude, cli  # noqa: E402
from aihawk.config import Config  # noqa: E402
from aihawk.linked import Stopped, run  # noqa: E402
from fake_claude import FakeClaude  # noqa: E402
from fake_openai import FakeOpenAi, scored  # noqa: E402

if plan == "claude":
    # The program itself, as a person starts it. It finds this Claude Code and no other.
    FakeClaude(folder)
    os.environ["PATH"] = f"{folder}:/usr/bin:/bin"
    assert claude.executable() == str(folder / "claude")
    sys.argv = ["aihawk", "link", "claude"]
    cli.run()

openai = FakeOpenAi()
openai.answer_with = lambda data: scored(data) if "jobs" in data else json.loads((folder / "answer.json").read_text())
chatgpt.transport = openai.transport
visits = []


def show(url: str) -> None:
    if "auth.openai.com" in url:
        visits.append(asyncio.get_running_loop().create_task(openai.visit(url)))


try:
    asyncio.run(run(Config(folder), lambda line: print(line, flush=True), show, lambda question: True, plan))
except Stopped as stopped:
    print(stopped.message)
