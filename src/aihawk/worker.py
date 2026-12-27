"""The person's own AI at work for AIHawk, whichever plan it is on: their ChatGPT plan (plan.py) or their Claude plan (claude.py). Each
does the three fixed tasks of tasks.json and nothing else, and says what went wrong in the same few kinds."""

from __future__ import annotations

from typing import Any, Literal, Protocol

Kind = Literal["signed_out", "limit", "not_allowed", "busy", "failed"]


class PlanError(Exception):
    """The plan did not do what was asked. `message` is written for the person, and `kind` is for the program: the sign-in is over
    (signed_out), the plan is used up for now (limit), this person cannot use their plan here (not_allowed), the same may work in a
    moment (busy), or it will not (failed)."""

    def __init__(self, kind: Kind, message: str) -> None:
        super().__init__(message)
        self.kind = kind
        self.message = message


class Worker(Protocol):
    """What `aihawk link` and the scores need of a plan."""

    # "chatgpt" or "claude", as the website knows it, and the name a person reads.
    plan: str
    name: str
    # Where the person sees what was used of the plan.
    usage_url: str
    # What to do after the sign-in ended, and when this account cannot use its plan here.
    again: str
    another: str

    def ready(self) -> bool:
        """Whether it can be asked now, as far as this computer knows without asking anyone."""
        ...

    def resting(self) -> bool:
        """Whether the plan was at its limit a short time ago."""
        ...

    def sure(self) -> bool:
        """Whether several tasks can be asked at once: nothing is billed beside the plan, as far as the last answer told."""
        ...

    def forget(self) -> None:
        """What it remembers of the plan is over: another account, or a new sign-in."""
        ...

    async def ask(self, kind: str, data: dict[str, Any]) -> dict[str, Any]:
        """The answer to one task, checked. Raises PlanError when there is none."""
        ...
