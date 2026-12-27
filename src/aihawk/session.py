"""One person's search, with no screen in it: who they are, the jobs, the applications. The app and the commands both
drive it."""

from __future__ import annotations

import asyncio
import platform
from collections.abc import Awaitable
from pathlib import Path

from aihawk.api import MAX_JOBS_PER_CALL, Api, ApiError
from aihawk.config import load_config
from aihawk.forms import Sheet, from_questions, from_review
from aihawk.resume import read_pdf
from aihawk.shapes import Account, Answer, Application, ApplicationsLeft, ApplyOutcome, Edit, Job, Profile, ResumeUploaded, SignInStarted
from aihawk.store import OPEN, WAITING, Request, Store, write_applied
from aihawk.telemetry import Telemetry

# Jobs on a page: scored together, sorted once, and never moved while the person reads them.
PAGE = 50
# How long to wait before each look at an application whose approval was not answered, in seconds.
LOOKS = (2.0, 5.0, 10.0)
UNKNOWN = "AIHawk got no answer, so it is not known yet whether this one went. It is not sent again by itself: look at it again in a minute."


def device() -> str:
    """How this computer is named in the list of what is signed in to the account."""
    name = platform.node()
    return f"AIHawk terminal on {name}"[:60] if name else "AIHawk terminal"


def _asked(jobs: list[dict[str, str]]) -> frozenset[str]:
    return frozenset(job.get("listingId") or job["jobUrl"] for job in jobs)


def as_request(job: Job) -> dict[str, str]:
    """A job of the list, as a request keeps it."""
    return {"listingId": job["listingId"], "title": job["title"], "company": job["company"]}


class Session:
    def __init__(self, workspace: Path, counted: bool = True) -> None:
        self.workspace = workspace
        self.config = load_config(workspace)
        self.store = Store(self.config.store_file)
        self.telemetry = Telemetry(self.config.data_dir, counted)
        self.api = Api(self.config.account_key())
        self.account: Account | None = None
        self.profile: Profile | None = None
        # What was left after the last applications of this run were started.
        self.left_after: ApplicationsLeft | None = None
        # Every job seen in this run, by its id, with its description once it was read.
        self.jobs: dict[str, Job] = {}
        self.descriptions: dict[str, str] = {}
        # The jobs of this run that an earlier version sent, by their links.
        self.sent_before: set[str] = set()
        # Every application of the person, wherever it was started, by its id.
        self.applications: dict[str, Application] = {}
        # Whether all of them were read once in this run; after that, only the newest and the ones still on their way are.
        self._seen_all = False
        # Where the next page of jobs starts: empty before the first, None after the last.
        self._cursor: str | None = ""

    async def close(self) -> None:
        self.store.close()
        await self.api.close()

    # The account.

    def signed_in(self) -> bool:
        return bool(self.config.account_key())

    def _use_key(self) -> None:
        """The calls from here on are made with the key there is now. The client before is left to end the ones it has under way."""
        self.api = Api(self.config.account_key())

    async def sign_in(self, started: SignInStarted, code: str) -> None:
        answer = await self.api.verify_sign_in(started["signInId"], code, device())
        self.config.save_account(answer["apiKey"])
        self._use_key()

    async def sign_out(self) -> bool:
        """Forgets the key of this computer, and tells the API to; whether the API heard."""
        try:
            await self.api.sign_out()
            heard = True
        except ApiError as error:
            heard = error.status == 401
        self.forget_account()
        return heard

    def forget_account(self) -> None:
        self.config.account_file.unlink(missing_ok=True)
        self.account = self.profile = None
        self.applications.clear()
        self._seen_all = False
        self.search_again()
        self._use_key()

    async def refresh(self) -> None:
        """What the API knows of the person now."""
        self.account, self.profile = await asyncio.gather(self.api.account(), self.api.profile())

    def left(self) -> int:
        """How many applications the person can still send."""
        return self.account["applicationsLeft"]["total"] if self.account else 0

    def missing(self) -> list[str]:
        """What the profile still needs before an application: its resume, its details."""
        return self.profile["ready"]["missing"] if self.profile else []

    async def put_resume(self, path: Path, name: str = "") -> ResumeUploaded:
        uploaded = await self.api.put_resume(name or path.name, read_pdf(path))
        self.profile = await self.api.profile()
        return uploaded

    # The jobs.

    def search_again(self) -> None:
        """The next page is the first of a new search."""
        self._cursor = ""

    def more_jobs(self) -> bool:
        return self._cursor is not None

    async def next_page(self) -> tuple[list[Job], list[str]]:
        """The next jobs of the saved search, and the places the API did not know."""
        assert self.profile is not None
        search = self.profile["search"]
        page = await self.api.jobs(
            search["titles"], search["places"], remote=search["remote"], days=search["postedWithinDays"], exclude=search["exclude"],
            limit=PAGE, cursor=self._cursor or None,
        )
        self._cursor = page["nextCursor"]
        jobs = page["jobs"]
        self.sent_before |= self.store.sent_before([job["url"] for job in jobs])
        self.jobs.update({job["listingId"]: job for job in jobs})
        self.telemetry.search(found=len(jobs))
        return jobs, page["unknownPlaces"]

    async def description(self, listing_id: str) -> str:
        """What the posting says; empty when it is gone or says nothing."""
        if listing_id not in self.descriptions:
            try:
                self.descriptions[listing_id] = (await self.api.job(listing_id))["description"] or ""
            except ApiError as error:
                if error.status != 404:
                    raise
                self.descriptions[listing_id] = ""
        return self.descriptions[listing_id]

    def status_of(self, job: Job) -> str:
        """How the application to this job stands; empty when there is none."""
        tries = [item for item in self.applications.values() if item["listingId"] == job["listingId"]]
        if tries:
            return max(tries, key=lambda item: item["createdAt"])["status"]
        return (job["application"] or {}).get("status", "") or ("submitted" if job["url"] in self.sent_before else "")

    # The applications.

    def ask(self, jobs: list[dict[str, str]], review: bool) -> list[Request]:
        """The person's yes to these jobs, kept before the API is told of it: were AIHawk to close in the middle, the same request
        is asked again and no job gets two applications. The same yes, when an earlier one was never answered, is that request."""
        kept = {(request.review, _asked(request.jobs)): request for request in self.store.requests()}
        parts = [jobs[start : start + MAX_JOBS_PER_CALL] for start in range(0, len(jobs), MAX_JOBS_PER_CALL)]
        return [kept.get((review, _asked(part))) or self.store.add_request(part, review) for part in parts]

    async def finish(self, request: Request) -> list[ApplyOutcome]:
        """Asks the API for the applications of a request; what came of each job. A request is over once it was answered, whatever
        the answer; one that was not stays, to be asked again."""
        jobs = [{name: job[name] for name in ("listingId", "jobUrl") if name in job} for job in request.jobs]
        try:
            result = await self.api.apply(request.id, jobs, request.review)
        except ApiError as error:
            if not error.unanswered:
                self.store.end_request(request)
            raise
        self.store.end_request(request)
        self.left_after = result["applicationsLeft"]
        if self.account:
            self.account["applicationsLeft"] = self.left_after
        self._keep([outcome["application"] for outcome in result["results"] if outcome["ok"]])
        return result["results"]

    def _keep(self, items: list[Application]) -> list[tuple[str, Application]]:
        """The applications as the API tells them, here and in the store; the ones that moved, each with the status it had."""
        changed = self.store.keep(items)
        told = {item["applicationId"]: item for item in items}
        if told.items() <= self.applications.items():
            return changed
        self.applications.update(told)
        try:
            # The file for the person outside the app. One that another program holds open must not stop anything.
            write_applied(self.workspace / "applied.csv", self.store.sent())
        except OSError:
            pass
        return changed

    async def refresh_applications(self) -> list[tuple[str, Application]]:
        """How the applications stand now, wherever they were started; the ones that moved since AIHawk last looked, each with the
        status it had."""
        page = await self.api.applications()
        items = page["applications"]
        while not self._seen_all and page["nextCursor"]:
            page = await self.api.applications(cursor=page["nextCursor"])
            items = [*items, *page["applications"]]
        self._seen_all = True
        here = {item["applicationId"] for item in items}
        # The page is the newest hundred: an older one still on its way is asked about by itself.
        older = [key for key, item in self.applications.items() if item["status"] in OPEN and key not in here]
        items = [*items, *await asyncio.gather(*(self.api.application(key) for key in older))]
        return self._keep(items)

    def waiting(self) -> list[Application]:
        """The applications that wait for the person, the one that has waited longest first."""
        return sorted((item for item in self.applications.values() if item["status"] in WAITING), key=lambda item: item["createdAt"])

    async def answers(self, application_id: str) -> list[Answer]:
        """What an application was sent with."""
        return (await self.api.application(application_id))["answers"]

    async def sheet(self, application_id: str) -> Sheet:
        """The form of an application that waits: to be reviewed, or with questions to answer. Read fresh each time."""
        item = await self.api.application(application_id)
        if item["status"] == "needs_answers":
            return from_questions(item)
        return from_review(await self.api.review(application_id))

    async def approve(self, application_id: str, review_id: str, edits: list[Edit]) -> Application:
        """Sends the application whose form the person read."""
        return await self._decide(application_id, self.api.approve(application_id, review_id, edits))

    async def answer(self, application_id: str, edits: list[Edit]) -> Application:
        """The person's answers to the questions of a form that was not reviewed."""
        answers = [{"questionId": edit["fieldId"], "value": edit["value"]} for edit in edits]
        return await self._decide(application_id, self.api.answer(application_id, answers))

    async def reject(self, application_id: str, review_id: str) -> Application:
        return await self._decide(application_id, self.api.reject(application_id, review_id))

    async def _decide(self, application_id: str, call: Awaitable[Application]) -> Application:
        """A decision, made once. When no answer came it may have been made: the application is looked at, and never decided on
        again by itself."""
        try:
            item = await call
        except ApiError as error:
            if not error.unanswered and error.code != "unknown_outcome":
                raise
            for pause in LOOKS:
                await asyncio.sleep(pause)
                try:
                    item = await self.api.application(application_id)
                except ApiError:
                    continue
                if item["status"] not in WAITING:
                    break
            else:
                raise ApiError(error.status, "unknown_outcome", UNKNOWN) from error
        self._keep([item])
        return item
