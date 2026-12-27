"""`aihawk link`: the website's AI work, done on this computer with the person's own ChatGPT plan or Claude plan. This computer asks for
the work and sends back answers. Nothing connects to it, and the website never gets the sign-in to ChatGPT or to Claude. What goes
back and forth is in docs/link-protocol.md."""

from __future__ import annotations

import asyncio
import contextlib
import platform
import random
import time
from collections.abc import Awaitable, Callable
from typing import Any, TypeVar

from aihawk import claude, tasks
from aihawk.api import Api, ApiError, site_url
from aihawk.chatgpt import USAGE_URL, ChatGpt, ssh_words
from aihawk.claude import Claude
from aihawk.config import Config
from aihawk.locks import Busy, locked
from aihawk.plan import Plan
from aihawk.worker import PlanError, Worker

# The first and the longest wait between two tries when the website cannot be reached, in seconds.
PAUSE, LONGEST_PAUSE = 1.0, 60.0
# How long giving back the task in hand may hold up the end, in seconds.
GOODBYE = 3.0

WHAT = "While this runs, your account on AIHawk's website uses your {name} plan to score jobs, to fit your resume to one, and to suggest answers."
STAYS_HERE = {
    "chatgpt": "Your ChatGPT sign-in stays on this computer. The website never gets it.",
    "claude": "Claude Code does the work here, signed in as you. AIHawk never reads or gets its sign-in.",
}
RUNS_ALREADY = "The link already runs on this computer. Stop that one first."
NOT_OFFERED = "The website does not offer this yet. The app can score jobs with your {name} plan already: open AIHawk, then Settings, Scores."
UNLINKED = "This computer is not linked to the website any more. To link it again, run: aihawk link"
SIGN_IN = "Sign in to ChatGPT in your browser, and allow AIHawk to use your plan:"
CLAUDE_SIGN_IN = "Claude Code on this computer is not signed in with a Claude plan. Sign in now, in Claude's own way, with your Claude account?"
CLAUDE_ASKS = "Claude Code asks for your Claude account now. AIHawk sees none of it."
CLAUDE_STAYS = "AIHawk no longer uses Claude here. Claude Code stays signed in on this computer. To sign it out: claude auth logout"
READY = "Ready. Leave this window open. Ctrl+C stops it."

Say = Callable[[str], None]
Answer = TypeVar("Answer")


class Stopped(Exception):
    """The link is over, for a reason to tell the person."""

    def __init__(self, message: str, signed_out: bool = False) -> None:
        super().__init__(message)
        self.message = message
        self.signed_out = signed_out


async def run(config: Config, say: Say, show: Say, sure: Callable[[str], bool], plan: str = "") -> None:
    """Links this computer if it is not linked, then works until the person stops it, with the plan named, or else the one used here
    before, or else ChatGPT. `show` is given the addresses to open, and `sure` a question to answer with yes or no."""
    try:
        with locked(config.data_dir / "link.lock", patience=0):
            link = Link(config, say, show, sure, plan or config.chosen_plan() or "chatgpt")
            try:
                await link.run()
            finally:
                await link.api.close()
    except Busy:
        raise Stopped(RUNS_ALREADY) from None
    except PlanError as error:
        raise Stopped(error.message) from None
    except asyncio.CancelledError:
        say("Stopped. This computer takes no more work.")


async def forget(config: Config, say: Say) -> None:
    """Signs out of ChatGPT, stops using Claude, and forgets the link. Claude Code's sign-in is the person's own, and stays."""
    linked = config.link_key()
    config.link_file.unlink(missing_ok=True)
    account = ChatGpt(config)
    if account.signed_in() or config.chosen_plan() != "claude":
        heard = await asyncio.to_thread(account.sign_out)
        say("Signed out of ChatGPT on this computer." if heard else f"Signed out of ChatGPT here, but ChatGPT did not hear of it. Remove AIHawk there too: {USAGE_URL}")
    if config.chosen_plan() == "claude":
        say(CLAUDE_STAYS)
    config.forget_plan()
    if linked:
        say(f"This computer forgot its link to the website. Unlink it there too: {site_url()}")


class Link:
    def __init__(self, config: Config, say: Say, show: Say, sure: Callable[[str], bool], plan: str = "chatgpt") -> None:
        self.config = config
        self.say = say
        self.show = show
        self.sure = sure
        self.account = ChatGpt(config)
        self.worker: Worker = Claude(config.claude_rest) if plan == "claude" else Plan(self.account)
        self.api = Api(config.link_key())
        # What the website was last told of the plan.
        self._told = ""

    async def run(self) -> None:
        worker = self.worker
        try:
            if isinstance(worker, Claude) and (state := await worker.check()) in ("missing", "old"):
                # Said before the website is asked for anything.
                raise Stopped(claude.why_missing() if state == "missing" else claude.TOO_OLD)
            if not self.config.link_key():
                await self._pair()
            await self._tell()
            # The website takes work from this plan: it is the one this computer uses from now on.
            self.config.choose_plan(worker.plan)
            if not worker.ready():
                await (self._sign_in_claude() if isinstance(worker, Claude) else self._sign_in())
            elif isinstance(worker, Claude):
                self.say(f"Using Claude plan, through Claude Code on this computer. Manage usage: {worker.usage_url}")
            else:
                self.say(f"Using ChatGPT plan ({self.account.email()}). Manage usage: {USAGE_URL}")
            self.say(READY)
            while True:
                await self._tell()
                if task := await self._next():
                    await self._do(task)
        except ApiError as error:
            if error.code == "signed_out":
                self.config.link_file.unlink(missing_ok=True)
                raise Stopped(UNLINKED, signed_out=True) from None
            if error.code == "not_found":
                raise Stopped(NOT_OFFERED.format(name=worker.name)) from None
            if error.code == "plan_not_offered":
                raise Stopped(error.message) from None
            raise

    async def _pair(self) -> None:
        """The person types a code on the website, which shows that they sit at this computer. The key that comes back opens the
        work and nothing else."""
        self.say(f"This is new. {WHAT.format(name=self.worker.name)} {STAYS_HERE[self.worker.plan]}\n")
        started = await self.api.start_link(platform.node()[:60] or "A computer")
        self.say(f"Type this code on AIHawk's website: {started['code'][:3]}-{started['code'][3:]}")
        self.show(f"{site_url()}/link")
        while True:
            await asyncio.sleep(started["askAgainAfterSeconds"])
            linked = await self._steady(lambda: self.api.poll_link(started["secret"]))
            if linked["state"] == "linked":
                break
        self.config.save_link_key(linked["apiKey"])
        await self.api.close()
        self.api = Api(linked["apiKey"])
        self.say(f"Linked to {linked.get('email') or 'your account'}.\n")

    async def _sign_in(self) -> None:
        def show(url: str) -> None:
            self.say("\n".join(filter(None, (SIGN_IN, ssh_words(url)))))
            self.show(url)

        before = self.account.email()
        await self.account.sign_in(show, another=bool(before) and not self.sure(f"Use the ChatGPT account of {before} again?"))
        self.say(f"You're using your ChatGPT plan ({self.account.email()}). Manage usage: {USAGE_URL}\n")

    async def _sign_in_claude(self) -> None:
        """Claude's own sign-in, in this window, when the person says yes. AIHawk reads nothing of it."""
        assert isinstance(self.worker, Claude)
        if self.sure(CLAUDE_SIGN_IN):
            self.say(CLAUDE_ASKS)
            await asyncio.to_thread(claude.sign_in)
        if await self.worker.check() != "ready":
            raise Stopped(claude.SIGNED_OUT, signed_out=True)
        self.say(f"You're using your Claude plan. Manage usage: {self.worker.usage_url}\n")

    async def _tell(self, state: str = "") -> None:
        """Tells the website whether this computer can work, when that is something else than it was."""
        worker = self.worker
        state = state or ("signed_out" if not worker.ready() else "limit" if worker.resting() else "ready")
        if state != self._told:
            await self._steady(lambda: self.api.greet_link(tasks.version(), worker.plan, state))
            self._told = state

    async def _next(self) -> dict[str, Any] | None:
        asked = time.monotonic()
        try:
            task = await self._steady(self.api.next_task)
        except ApiError as error:
            if error.code != "say_hello":
                raise
            task, self._told = None, ""
        if isinstance(task, dict) and isinstance(task.get("taskId"), str):
            return task
        if time.monotonic() - asked < PAUSE:
            # The website holds the call while there is no work. One that does not is still not asked without end.
            await asyncio.sleep(PAUSE)
        return None

    async def _do(self, task: dict[str, Any]) -> None:
        result: dict[str, Any] = {"problem": "failed"}
        trouble = None
        try:
            try:
                data = tasks.read_input(task.get("kind"), task.get("input"))
                output = await self.worker.ask(task["kind"], data)
                result, words = {"output": output}, _done(task["kind"], output)
            except tasks.NotOurs:
                words = "The website asked for something this version of AIHawk does not do. Nothing was done."
            except PlanError as error:
                trouble, words = error, error.message
                if error.kind in ("signed_out", "limit"):
                    result = {"problem": error.kind}
            done = await self._steady(lambda: self.api.finish_task(task["taskId"], result))
            if "output" in result and done["state"] != "done":
                words = f"The website could not use the answer. {done['message'] or 'It will ask again.'}"
        except asyncio.CancelledError:
            # Said now, the website does not wait minutes for an answer that will not come.
            with contextlib.suppress(ApiError, TimeoutError):
                async with asyncio.timeout(GOODBYE):
                    await self.api.finish_task(task["taskId"], result)
            raise
        except ApiError as error:
            if error.code != "task_not_found":
                raise
            words = "This took too long, so the website gave it to someone else."
        self.say(f"{time.strftime('%H:%M')} {words}")
        if trouble and trouble.kind in ("signed_out", "not_allowed"):
            await self._tell("signed_out")
            # A ChatGPT account that cannot use its plan can be another one; a Claude Code that is too old, or a plan that ended, says
            # what to do in its own words.
            why = self.worker.again if trouble.kind == "signed_out" else trouble.message if self.worker.plan == "claude" else self.worker.another
            raise Stopped(why, signed_out=True)

    async def _steady(self, call: Callable[[], Awaitable[Answer]]) -> Answer:
        """A call to the website, made again for as long as it does not answer or asks to wait. In between it is left alone: a
        second, then two, up to a minute, and never as long as another computer waits."""
        pause, lost = PAUSE, False
        while True:
            try:
                answer = await call()
            except ApiError as error:
                if not error.unanswered and error.status != 429:
                    raise
                if not lost:
                    self.say(f"{time.strftime('%H:%M')} {error.message if error.status == 429 else 'The website does not answer. Trying again until it does.'}")
                lost = True
                await asyncio.sleep(pause * random.uniform(0.5, 1) if error.wait is None else error.wait)
                pause = min(pause * 2, LONGEST_PAUSE)
            else:
                if lost:
                    self.say(f"{time.strftime('%H:%M')} The website answers again.")
                return answer


def _done(kind: str, output: dict[str, Any]) -> str:
    if kind == "tailor_resume":
        return "Fitted your resume to a job."
    count, one, more = (len(output["scores"]), "Scored 1 job.", "jobs") if kind == "score_jobs" else (len(output["answers"]), "Suggested 1 answer.", "answers")
    return one if count == 1 else f"{one.split()[0]} {count} {more}."
