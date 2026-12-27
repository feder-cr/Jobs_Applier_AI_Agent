"""The scores: how well each job fits the person's resume, judged by an AI of their own. The app has them; the commands do not
need them, and start faster without."""

from __future__ import annotations

import asyncio
import contextlib
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

from aihawk import errors
from aihawk.api import ApiError
from aihawk.chatgpt import ChatGpt
from aihawk.claude import Claude
from aihawk.plan import Plan
from aihawk.resume import pdf_text
from aihawk.session import Session
from aihawk.shapes import Job
from aihawk.tasks import LONGEST_DESCRIPTION, LONGEST_RESUME, MOST_JOBS
from aihawk.worker import PlanError, Worker

# How many postings are read at once for their descriptions.
AT_ONCE = 8
# The upload whose text is in Config.resume_text.
RESUME_READ = "resume_read"
# Which kind of AI gave the scores there are. An earlier version also gave scores of another kind, with a key: they are not kept.
SCORED_WITH = "scored_with"
ON_PLAN = "plan"
OF_A_PLAN = (ON_PLAN, "chatgpt_plan")

Log = Callable[[str], None]


class ScoredSession(Session):
    def __init__(self, workspace: Path) -> None:
        super().__init__(workspace)
        self.scores = self.store.scores()
        self.chatgpt = ChatGpt(self.config)
        self.plan = Plan(self.chatgpt)
        self.claude = Claude(self.config.claude_rest)
        if self.scores and self.store.state(SCORED_WITH) not in OF_A_PLAN:
            self.forget_scores()
        self.store.set_state(SCORED_WITH, ON_PLAN)
        self._mask_keys()

    def _mask_keys(self) -> None:
        errors.use(self.config.data_dir, self.config.account_key())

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

    def worker(self) -> Worker | None:
        """The plan that scores the jobs: the one the person chose here, when it can be asked. Someone who signed in to ChatGPT before
        there was a choice has chosen ChatGPT."""
        chosen = self.config.chosen_plan()
        if chosen == "claude":
            return self.claude if self.claude.ready() else None
        return self.plan if self.chatgpt.signed_in() else None

    def on_plan(self) -> bool:
        """Whether a plan of the person's gives the scores."""
        return self.worker() is not None

    def scoring(self) -> bool:
        """Whether there is an AI to score the jobs with, and a resume to score them against."""
        return bool(self.on_plan() and self.profile and self.profile["resume"])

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
        worker = self.worker()
        text = await self.resume_text()
        jobs = [job for job in jobs if job["listingId"] not in self.scores]
        if worker is None or not text or not jobs:
            return
        started = time.monotonic()
        turns = asyncio.Semaphore(AT_ONCE)

        async def read(job: Job) -> str:
            async with turns:
                return await self.description(job["listingId"])

        reasons: list[str] = []
        descriptions = await asyncio.gather(*(read(job) for job in jobs))
        found = await self._with(worker, text, jobs, descriptions, reasons, progress)
        self.scores.update(found)
        self.store.add_scores(found)
        # What the makers are told: which kind of plan it was, and nothing of whose or which model.
        self.telemetry.scored(postings=len(jobs), answered=len(found), seconds=round(time.monotonic() - started, 1), scoring_model=f"{worker.plan}_plan")
        if len(found) < len(jobs):
            log(f"{len(jobs) - len(found)} of {len(jobs)} jobs have no score. {' '.join(dict.fromkeys(reasons))}".strip())

    async def _with(self, worker: Worker, text: str, jobs: list[Job], descriptions: list[str], reasons: list[str], progress: Log) -> dict[str, float]:
        """The plan gives each job a score and a reason. What it did before something went wrong is kept."""
        asked = [
            {name: job[name] for name in ("listingId", "title", "company", "locations", "workplace", "employment", "salary")} | {"description": words[:LONGEST_DESCRIPTION]}
            for job, words in zip(jobs, descriptions, strict=True)
        ]
        by_id = {job["listingId"]: job for job in jobs}
        read = 0

        async def some(part: list[dict[str, Any]]) -> list[dict[str, Any]]:
            nonlocal read
            try:
                output = await worker.ask("score_jobs", {"resume": text[:LONGEST_RESUME], "jobs": part})
            except PlanError as error:
                reasons.append(error.message + (" Press e, then Scores." if error.kind in ("signed_out", "not_allowed") else ""))
                return []
            read += len(part)
            progress(f"Using {worker.name} plan: {read} of {len(jobs)} jobs read…")
            return [{"listingId": item["listingId"], "score": {"value": item["value"], "reason": item["reason"]}} for item in output["scores"]]

        progress(f"Using {worker.name} plan: reading {len(jobs)} jobs against your resume…")
        parts = [asked[start : start + MOST_JOBS] for start in range(0, len(asked), MOST_JOBS)]
        # Past a plan's limit Claude may go on with paid extra usage, and says so only with its answer: so one part is asked first.
        first = [] if worker.sure() else await some(parts.pop(0))
        scores = [*first, *(item for part in await asyncio.gather(*(some(part) for part in parts)) for item in part)]
        for item in scores:
            by_id[item["listingId"]]["score"] = item["score"]
        if scores:
            # In the account, the reasons are there the next time, and on the website.
            with contextlib.suppress(ApiError):
                await self.api.save_scores(scores)
        return {item["listingId"]: float(item["score"]["value"]) for item in scores}
