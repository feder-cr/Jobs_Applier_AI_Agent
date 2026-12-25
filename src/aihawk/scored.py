"""The scores: how well each job fits the person's resume, judged by an AI of their own. The app has them; the commands do not
need them, and start faster without."""

from __future__ import annotations

import asyncio
import contextlib
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

from openai import AsyncOpenAI

from aihawk import errors
from aihawk.api import ApiError
from aihawk.chatgpt import ChatGpt, ChatGptError
from aihawk.config import DEFAULT_BASE_URL, KEY_ENV
from aihawk.llm import make_client, not_answering, refused
from aihawk.plan import Plan
from aihawk.resume import pdf_text
from aihawk.scoring import NOT_JUDGED, Posting, fits, question, score
from aihawk.session import Session
from aihawk.shapes import Job
from aihawk.tasks import LONGEST_DESCRIPTION, LONGEST_RESUME, MOST_JOBS

# How many postings are read at once for their descriptions.
AT_ONCE = 8
# OrcaRouter's balance page, under the API's address: {"success": true, "data": {"wallet_usd": …, "spendable_usd": …}}.
BALANCE_PATH = "/tools/balance"
# The upload whose text is in Config.resume_text.
RESUME_READ = "resume_read"
# What the makers are told of the model when it is the ChatGPT plan's, whichever the person chose there.
CHATGPT_PLAN = "chatgpt_plan"
# Which kind of AI gave the scores there are.
SCORED_WITH = "scored_with"

Log = Callable[[str], None]


class ScoredSession(Session):
    def __init__(self, workspace: Path) -> None:
        super().__init__(workspace)
        self.scores = self.store.scores()
        self._client: AsyncOpenAI | None = None
        self.chatgpt = ChatGpt(self.config)
        self.plan = Plan(self.chatgpt)
        self._mask_keys()

    def _mask_keys(self) -> None:
        errors.use(self.config.data_dir, self.config.api_key(), self.config.account_key())

    def _use_key(self) -> None:
        super()._use_key()
        self._mask_keys()

    async def resume_text(self) -> str:
        """What the resume of the account says. It is read from the PDF once, wherever that was uploaded, and kept here."""
        resume = self.profile["resume"] if self.profile else None
        if not resume:
            return ""
        path = self.config.resume_text
        if self.store.state(RESUME_READ) != resume["uploadedAt"] or not path.is_file():
            text = await asyncio.to_thread(pdf_text, await self.api.resume())
            path.write_text(text, encoding="utf-8")
            self.store.set_state(RESUME_READ, resume["uploadedAt"])
            self.forget_scores()
        return path.read_text(encoding="utf-8")

    @property
    def client(self) -> AsyncOpenAI:
        if self._client is None:
            self._client = make_client(self.config)
        return self._client

    def on_plan(self) -> bool:
        """Whether the scores come from the person's ChatGPT plan. They do once the person signed in to it, also when there is an
        OrcaRouter key: at the plan's limit the key is not spent without a word."""
        return self.chatgpt.signed_in()

    def scoring(self) -> bool:
        """Whether there is an AI to score the jobs with, and a resume to score them against."""
        return bool((self.on_plan() or self.config.api_key()) and self.profile and self.profile["resume"])

    def score_of(self, job: Job) -> float | None:
        """The job's score, from 1 to 5: the one made here, or else the one the person's AI gave it elsewhere."""
        return self.scores.get(job["listingId"], job["score"]["value"] if job["score"] else None)

    def fit_of(self, job: Job) -> str:
        """The job's score with its reason, when the AI that gave it gave one."""
        given = job["score"]
        return f"Fits your resume {given['value']} of 5. {given['reason']}" if given and given["value"] == self.score_of(job) else ""

    def forget_scores(self) -> None:
        self.scores.clear()
        self.store.forget_scores()

    async def score(self, jobs: list[Job], log: Log, progress: Log = lambda line: None) -> None:
        """The person's AI reads the postings not read before, and gives each a score. `log` is told why one has none."""
        text = await self.resume_text()
        on_plan = self.on_plan()
        if on_plan != (self.store.state(SCORED_WITH) == CHATGPT_PLAN):
            # The two give scores of different kinds, which cannot stand in one order.
            self.forget_scores()
            self.store.set_state(SCORED_WITH, CHATGPT_PLAN if on_plan else "")
        jobs = [job for job in jobs if job["listingId"] not in self.scores]
        if not text or not jobs:
            return
        started = time.monotonic()
        turns = asyncio.Semaphore(AT_ONCE)

        async def read(job: Job) -> str:
            async with turns:
                return await self.description(job["listingId"])

        reasons: list[str] = []
        descriptions = await asyncio.gather(*(read(job) for job in jobs))
        found = await (self._with_chatgpt(text, jobs, descriptions, reasons, progress) if on_plan else self._with_jev(text, jobs, descriptions, reasons))
        self.scores.update(found)
        self.store.add_scores(found)
        model = CHATGPT_PLAN if on_plan else self.config.decision_model
        self.telemetry.scored(postings=len(jobs), answered=len(found), seconds=round(time.monotonic() - started, 1), scoring_model=model)
        if len(found) < len(jobs):
            log(f"{len(jobs) - len(found)} of {len(jobs)} jobs have no score. {' '.join(dict.fromkeys(reasons))}".strip())

    async def _with_jev(self, text: str, jobs: list[Job], descriptions: list[str], reasons: list[str]) -> dict[str, float]:
        """Jev scores each posting by how sure it is that the job is in line with the candidate."""
        assert self.profile is not None
        search = self.profile["search"]
        postings = [Posting(job["title"], job["company"], ", ".join(job["locations"]), words) for job, words in zip(jobs, descriptions, strict=True)]
        try:
            values = await fits(self.client, self.config.decision_model, text, postings, question(search["titles"], search["places"]), reasons.append)
        except Exception as error:
            if not not_answering(error):
                raise
            values = [NOT_JUDGED] * len(jobs)
        if NOT_JUDGED in values:
            reasons.append("The AI service did not answer.")
        return {job["listingId"]: score(value) for job, value in zip(jobs, values, strict=True) if isinstance(value, float)}

    async def _with_chatgpt(self, text: str, jobs: list[Job], descriptions: list[str], reasons: list[str], progress: Log) -> dict[str, float]:
        """ChatGPT gives each job a score and a reason, on the person's plan. What it did before something went wrong is kept."""
        asked = [
            {name: job[name] for name in ("listingId", "title", "company", "locations", "workplace", "employment", "salary")} | {"description": words[:LONGEST_DESCRIPTION]}
            for job, words in zip(jobs, descriptions, strict=True)
        ]
        by_id = {job["listingId"]: job for job in jobs}
        read = 0

        async def some(part: list[dict[str, Any]]) -> list[dict[str, Any]]:
            nonlocal read
            try:
                output = await self.plan.ask("score_jobs", {"resume": text[:LONGEST_RESUME], "jobs": part})
            except ChatGptError as error:
                reasons.append(error.message + (" Press e, then Scores." if error.kind in ("signed_out", "not_allowed") else ""))
                return []
            read += len(part)
            progress(f"Using ChatGPT plan: {read} of {len(jobs)} jobs read…")
            return [{"listingId": item["listingId"], "score": {"value": item["value"], "reason": item["reason"]}} for item in output["scores"]]

        progress(f"Using ChatGPT plan: reading {len(jobs)} jobs against your resume…")
        parts = [asked[start : start + MOST_JOBS] for start in range(0, len(asked), MOST_JOBS)]
        scores = [item for part in await asyncio.gather(*(some(part) for part in parts)) for item in part]
        for item in scores:
            by_id[item["listingId"]]["score"] = item["score"]
        if scores:
            # In the account, the reasons are there the next time, and on the website.
            with contextlib.suppress(ApiError):
                await self.api.save_scores(scores)
        return {item["listingId"]: float(item["score"]["value"]) for item in scores}

    # The OrcaRouter key.

    def save_key(self, key: str) -> None:
        self.config.save_key(key)
        self._mask_keys()
        self._client = None

    def refuse_key(self) -> str:
        """The key is wrong, as `wrong_key` says. One typed in is forgotten; one from the environment is named."""
        self._client = None
        if self.config.key_from_environment():
            return f"OrcaRouter refused the key in the {KEY_ENV} variable. Set a valid one there, then start AIHawk again."
        self.config.key_file.unlink(missing_ok=True)
        return "OrcaRouter refused the key, so AIHawk forgot it. Press e to paste a new one: the jobs have no scores until then."

    def key_client(self, key: str) -> AsyncOpenAI:
        """A client for a key not yet kept, to try it: no retries, and no waiting long on a service that does not answer."""
        return AsyncOpenAI(base_url=DEFAULT_BASE_URL, api_key=key, max_retries=0, timeout=15.0)

    async def key_accepted(self, key: str) -> bool:
        """Whether the service takes this key: its list of models answers a key it does not know with 401 and nothing else is
        asked. A service that cannot be reached does not say no, so the key is kept: the check never blocks."""
        try:
            await self.key_client(key).get("/models", cast_to=dict[str, Any])
        except Exception as error:  # noqa: BLE001  Only a refusal is an answer; anything else leaves the key to be tried for real.
            return not refused(error)
        return True

    async def wrong_key(self, error: BaseException) -> bool:
        """Whether a call's refusal (401) means the key is wrong: only when the model list refuses the same key too. A key the
        list takes and a call still refuses is an account problem, and asking for the key again would change nothing."""
        return refused(error) and not await self.key_accepted(self.config.api_key())

    async def credit_left(self, key: str) -> float | None:
        """The dollars this key can still spend at OrcaRouter, as its balance page says (`spendable_usd`: the account's credit,
        or the key's own limit when that is lower); None when that cannot be told: no connection, an answer of another shape, a
        refusal. Only a number says anything, and the check never blocks. Not the OpenAI-shaped billing page: for a key with no
        limit of its own, which is how OrcaRouter makes them, it says 100000000 dollars whatever the account holds."""
        try:
            answer = await self.key_client(key).get(BALANCE_PATH, cast_to=dict[str, Any])
        except Exception:  # noqa: BLE001  Not knowing is not a reason to stop anyone; the first call tells.
            return None
        data = answer.get("data") if isinstance(answer, dict) else None
        left = data.get("spendable_usd") if isinstance(data, dict) else None
        return float(left) if isinstance(left, int | float) and not isinstance(left, bool) else None

    async def has_no_credit(self, key: str) -> bool:
        """Whether the service says this key's account has none left."""
        left = await self.credit_left(key)
        return left is not None and left <= 0
