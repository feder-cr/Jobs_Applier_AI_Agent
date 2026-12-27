"""`aihawk link`: the website's AI work, done on this computer with the person's own ChatGPT plan. This computer asks for the work and
sends back answers. Nothing connects to it, and the website learns nothing of the sign-in to ChatGPT. What goes back and forth is in
docs/link-protocol.md."""

from __future__ import annotations

import asyncio
import contextlib
import platform
import random
import time
from collections.abc import Awaitable, Callable
from typing import Any, TypeVar

from aihawk import tasks
from aihawk.api import Api, ApiError, site_url
from aihawk.chatgpt import USAGE_URL, ChatGpt, ChatGptError, ssh_words
from aihawk.config import Config
from aihawk.locks import Busy, locked
from aihawk.plan import Plan

# The first and the longest wait between two tries when the website cannot be reached, in seconds.
PAUSE, LONGEST_PAUSE = 1.0, 60.0
# How long giving back the task in hand may hold up the end, in seconds.
GOODBYE = 3.0

WHAT = "While this runs, your account on AIHawk's website uses your ChatGPT plan to score jobs, to fit your resume to one, and to suggest answers."
STAYS_HERE = "Your ChatGPT sign-in stays on this computer. The website never gets it."
RUNS_ALREADY = "The link already runs on this computer. Stop that one first."
NOT_OFFERED = "The website does not offer this yet. The app can score jobs with your ChatGPT plan already: open AIHawk, then Settings, Scores."
UNLINKED = "This computer is not linked to the website any more. To link it again, run: aihawk link"
SIGN_IN = "Sign in to ChatGPT in your browser, and allow AIHawk to use your plan:"
READY = "Ready. Leave this window open. Ctrl+C stops it."

AGAIN = "To sign in to ChatGPT again, run: aihawk link"
ANOTHER = "To use another ChatGPT account, run: aihawk link --sign-out, then: aihawk link"

Say = Callable[[str], None]
Answer = TypeVar("Answer")


class Stopped(Exception):
    """The link is over, for a reason to tell the person."""

    def __init__(self, message: str, signed_out: bool = False) -> None:
        super().__init__(message)
        self.message = message
        self.signed_out = signed_out


async def run(config: Config, say: Say, show: Say, sure: Callable[[str], bool]) -> None:
    """Links this computer if it is not linked, then works until the person stops it. `show` is given the addresses to open, and `sure`
    a question to answer with yes or no."""
    try:
        with locked(config.data_dir / "link.lock", patience=0):
            link = Link(config, say, show, sure)
            try:
                await link.run()
            finally:
                await link.api.close()
    except Busy:
        raise Stopped(RUNS_ALREADY) from None
    except ChatGptError as error:
        raise Stopped(error.message) from None
    except asyncio.CancelledError:
        say("Stopped. This computer takes no more work.")


async def forget(config: Config, say: Say) -> None:
    """Signs out of ChatGPT, and forgets the link."""
    linked = config.link_key()
    config.link_file.unlink(missing_ok=True)
    heard = await asyncio.to_thread(ChatGpt(config).sign_out)
    say("Signed out of ChatGPT on this computer." if heard else f"Signed out of ChatGPT here, but ChatGPT did not hear of it. Remove AIHawk there too: {USAGE_URL}")
    if linked:
        say(f"This computer forgot its link to the website. Unlink it there too: {site_url()}")


class Link:
    def __init__(self, config: Config, say: Say, show: Say, sure: Callable[[str], bool]) -> None:
        self.config = config
        self.say = say
        self.show = show
        self.sure = sure
        self.account = ChatGpt(config)
        self.plan = Plan(self.account)
        self.api = Api(config.link_key())
        # What the website was last told of the sign-in to ChatGPT.
        self._told = ""

    async def run(self) -> None:
        try:
            if not self.config.link_key():
                await self._pair()
            await self._tell()
            if self.account.signed_in():
                self.say(f"Using ChatGPT plan ({self.account.email()}). Manage usage: {USAGE_URL}")
            else:
                await self._sign_in()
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
                raise Stopped(NOT_OFFERED) from None
            raise

    async def _pair(self) -> None:
        """The person types a code on the website, which shows that they sit at this computer. The key that comes back opens the
        work and nothing else."""
        self.say(f"This is new. {WHAT} {STAYS_HERE}\n")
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

    async def _tell(self, state: str = "") -> None:
        """Tells the website whether this computer can work, when that is something else than it was."""
        state = state or ("signed_out" if not self.account.signed_in() else "limit" if self.plan.resting() else "ready")
        if state != self._told:
            await self._steady(lambda: self.api.greet_link(tasks.version(), state))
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
                output = await self.plan.ask(task["kind"], data)
                result, words = {"output": output}, _done(task["kind"], output)
            except tasks.NotOurs:
                words = "The website asked for something this version of AIHawk does not do. Nothing was done."
            except ChatGptError as error:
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
            raise Stopped(AGAIN if trouble.kind == "signed_out" else ANOTHER, signed_out=True)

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
