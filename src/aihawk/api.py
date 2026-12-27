"""The client of AIHawk's API, which finds the jobs and sends the applications. The app and the commands both go through it."""

from __future__ import annotations

import asyncio
import os
import re
import ssl
from typing import Any, Self
from urllib.parse import quote, urlsplit

import httpx

from aihawk.config import ConfigError, dry_run
from aihawk.shapes import (
    Account,
    Application,
    ApplicationDetail,
    ApplicationPage,
    ApplyResult,
    Details,
    Edit,
    JobDetail,
    JobPage,
    Linked,
    LinkStarted,
    MessageDetail,
    MessagePage,
    Offer,
    Profile,
    Purchase,
    ResumeUploaded,
    Review,
    Search,
    SignedIn,
    SignInStarted,
    StartedPurchase,
    TaskDone,
)

BASE_URL = "https://aihawk.app/api/v1"
# Another address for the API, for someone who runs the website themselves and for the tests.
API_ENV = "AIHAWK_API"
MAX_JOBS_PER_CALL = 25
MAX_RESUME_BYTES = 4 * 1024 * 1024
# How long to wait before each new try, in seconds, when the service says nothing about it.
PAUSES = (0.5, 1.0, 2.0)
# A service that asks to wait longer than this is not waited for: the person is told instead.
LONGEST_WAIT = 30.0
UNREACHABLE = "Cannot reach AIHawk. Check your internet connection and try again."
UNTRUSTED = "The connection to AIHawk is not trusted. Check this computer's date and time. On a company network, ask whoever runs it."
UNAVAILABLE = "AIHawk has a problem on its side. Try again in a few minutes."
DRY_RUN = "This is a dry run: nothing was sent."
# Employers write the forms, the postings and the mail. A control character in them could move the cursor or repaint the
# terminal, and one that turns the direction of the text could make a word read as another.
CONTROL = re.compile(r"[\x00-\x08\x0b-\x1f\x7f-\x9f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]")


class ApiError(Exception):
    """A call that did not give what was asked. `message` is written for the person, `code` for the program, and `extra` holds
    what else the service said, such as the tries left or the problems of a form. The status is 0 when no answer came. `wait` is how
    long the service asks to be left alone, in seconds, when it says so."""

    wait: float | None = None

    def __init__(self, status: int, code: str, message: str, extra: dict[str, Any] | None = None) -> None:
        super().__init__(message)
        self.status = status
        self.code = code
        self.message = message
        self.extra = extra or {}

    @property
    def unanswered(self) -> bool:
        """Whether it is not known what came of the call: it may have been done."""
        return self.code == "unreachable" or self.status >= 500


def base_url() -> str:
    given = os.environ.get(API_ENV, "").strip().rstrip("/")
    if not given:
        return BASE_URL
    address = urlsplit(given)
    loopback = address.hostname in ("127.0.0.1", "localhost", "::1")
    if not address.hostname or address.scheme != "https" and not (address.scheme == "http" and loopback):
        # The key goes with every call: never in the clear over a network.
        raise ConfigError(f"{API_ENV} must be an https address, or an http one on this computer")
    return given


def site_url() -> str:
    """The website the API belongs to."""
    return base_url().removesuffix("/api/v1")


def transport() -> httpx.AsyncBaseTransport | None:
    """What carries the calls: the network. A test puts a scripted API here."""
    return None


def clean(value: Any) -> Any:
    """An answer with no control character in any of its texts."""
    if isinstance(value, str):
        return CONTROL.sub("", value)
    if isinstance(value, list):
        return [clean(item) for item in value]
    if isinstance(value, dict):
        return {name: clean(item) for name, item in value.items()}
    return value


def _untrusted(error: BaseException | None) -> bool:
    """Whether the other side's certificate was refused, which is what a clock that is far off looks like."""
    while error is not None and not isinstance(error, ssl.SSLCertVerificationError):
        error = error.__cause__ or error.__context__
    return error is not None


def _refusal(response: httpx.Response) -> ApiError:
    try:
        body = clean(response.json())
    except ValueError:
        body = {}
    if not isinstance(body, dict) or not isinstance(body.get("message"), str):
        # Not AIHawk's words: another server's page on the way, or an outage.
        return ApiError(response.status_code, "unavailable", UNAVAILABLE)
    extra = {name: value for name, value in body.items() if name not in ("code", "message")}
    return ApiError(response.status_code, str(body.get("code") or "unavailable"), body["message"], extra)


def _seconds(response: httpx.Response) -> float | None:
    try:
        return max(0.0, float(response.headers["Retry-After"]))
    except (KeyError, ValueError):
        return None


def _path(*parts: str) -> str:
    return "".join("/" + quote(part, safe="") for part in parts)


class Api:
    """AIHawk's API for one person, by the key of this computer; without a key, the calls that need none."""

    def __init__(self, key: str = "") -> None:
        headers = {"User-Agent": "AIHawk terminal", **({"Authorization": f"Bearer {key}"} if key else {})}
        # A redirect is not followed: the key goes to the one address and to no other.
        self._http = httpx.AsyncClient(base_url=base_url(), headers=headers, timeout=60.0, follow_redirects=False, transport=transport())

    async def __aenter__(self) -> Self:
        return self

    async def __aexit__(self, *_: object) -> None:
        await self.close()

    async def close(self) -> None:
        await self._http.aclose()

    async def _send(self, method: str, path: str, repeatable: bool, **request: Any) -> httpx.Response:
        """One call. A `repeatable` one, which done twice is the same as done once, is tried again when no answer came, when the
        service has a problem and when it asks to slow down. Any other is made once: whether it was done is then for the caller to
        find out."""
        pauses = iter(PAUSES if repeatable else ())
        while True:
            try:
                response = await self._http.request(method, path, **request)
            except httpx.TransportError as error:
                failure, wait = ApiError(0, "unreachable", UNTRUSTED if _untrusted(error) else UNREACHABLE), None
                failure.__cause__ = error
            else:
                if response.is_success:
                    return response
                failure = _refusal(response)
                failure.wait = wait = _seconds(response)
                if response.status_code != 429 and response.status_code < 500:
                    raise failure
            pause = next(pauses, None)
            if pause is None or (wait or 0) > LONGEST_WAIT:
                raise failure
            await asyncio.sleep(pause if wait is None else wait)

    async def _ask(self, method: str, path: str, repeatable: bool = True, **request: Any) -> Any:
        """One call and its answer; None for an answer with nothing in it."""
        response = await self._send(method, path, repeatable, **request)
        if not response.content:
            return None
        try:
            return clean(response.json())
        except ValueError as error:
            raise ApiError(response.status_code, "unavailable", UNAVAILABLE) from error

    async def _commit(self, method: str, path: str, repeatable: bool = False, **request: Any) -> Any:
        """A call that sends something to an employer or starts a payment: never made in a dry run."""
        if dry_run():
            raise ApiError(0, "dry_run", DRY_RUN)
        return await self._ask(method, path, repeatable, **request)

    # Signing in.

    async def offer(self) -> Offer:
        return await self._ask("GET", base_url())

    async def start_sign_in(self, email: str) -> SignInStarted:
        return await self._ask("POST", "/sign-in/start", repeatable=False, json={"email": email})

    async def verify_sign_in(self, sign_in_id: str, code: str, device: str) -> SignedIn:
        body = {"signInId": sign_in_id, "code": code, "acceptTerms": True, "device": device[:60]}
        return await self._ask("POST", "/sign-in/verify", repeatable=False, json=body)

    async def sign_out(self) -> None:
        await self._ask("DELETE", "/keys/current")

    # The person.

    async def account(self) -> Account:
        return await self._ask("GET", "/account")

    async def profile(self) -> Profile:
        return await self._ask("GET", "/profile")

    async def update_profile(self, *, details: Details | dict[str, Any] | None = None, search: Search | dict[str, Any] | None = None) -> Profile:
        body = {name: value for name, value in (("details", details), ("search", search)) if value is not None}
        return await self._ask("PATCH", "/profile", json=body)

    async def put_resume(self, file_name: str, data: bytes) -> ResumeUploaded:
        return await self._ask("PUT", "/resume", content=data, headers={"Content-Type": "application/pdf", "X-File-Name": quote(file_name, safe="")})

    async def resume(self) -> bytes:
        return (await self._send("GET", "/resume", repeatable=True)).content

    # The jobs.

    async def jobs(
        self, titles: list[str] | None = None, places: list[str] | None = None, *, remote: bool | None = None, days: int | None = None,
        exclude: list[str] | None = None, sort: str | None = None, limit: int | None = None, cursor: str | None = None,
    ) -> JobPage:
        """A page of jobs. With nothing to look for, the search saved in the profile."""
        given = {
            "title": titles, "place": places, "exclude": exclude, "remote": None if remote is None else str(remote).lower(),
            "postedWithinDays": days, "sort": sort, "limit": limit, "cursor": cursor,
        }
        return await self._ask("GET", "/jobs", params={name: value for name, value in given.items() if value not in (None, [])})

    async def job(self, listing_id: str) -> JobDetail:
        return await self._ask("GET", _path("jobs", listing_id))

    async def save_scores(self, scores: list[dict[str, Any]]) -> None:
        """What the person's own AI made of up to 100 jobs, each {"listingId": ..., "score": {"value": ..., "reason": ...}}."""
        await self._ask("PUT", "/scores", json={"scores": scores})

    # The applications.

    async def apply(self, request_id: str, jobs: list[dict[str, str]], review: bool) -> ApplyResult:
        """Up to MAX_JOBS_PER_CALL jobs, each {"listingId": ...} or {"jobUrl": ...}. The same `request_id` again is the same
        applications, so this call can be repeated."""
        return await self._commit("POST", "/applications", repeatable=True, json={"requestId": request_id, "review": review, "jobs": jobs})

    async def applications(self, status: str | None = None, cursor: str | None = None, limit: int = 100) -> ApplicationPage:
        given = {"status": status, "cursor": cursor, "limit": limit}
        return await self._ask("GET", "/applications", params={name: value for name, value in given.items() if value is not None})

    async def application(self, application_id: str) -> ApplicationDetail:
        return await self._ask("GET", _path("applications", application_id))

    async def answer(self, application_id: str, answers: list[dict[str, Any]]) -> Application:
        return await self._commit("POST", _path("applications", application_id, "answers"), json={"answers": answers})

    async def review(self, application_id: str) -> Review:
        return await self._ask("GET", _path("applications", application_id, "review"))

    async def save_review(self, application_id: str, review_id: str, edits: list[Edit]) -> None:
        await self._ask("PUT", _path("applications", application_id, "review", "draft"), json={"reviewId": review_id, "edits": edits})

    async def approve(self, application_id: str, review_id: str, edits: list[Edit]) -> Application:
        """Sends the application. `review_id` names the form the person read: another one is refused."""
        return await self._commit("POST", _path("applications", application_id, "review", "approve"), json={"reviewId": review_id, "edits": edits})

    async def reject(self, application_id: str, review_id: str) -> Application:
        return await self._commit("POST", _path("applications", application_id, "review", "reject"), json={"reviewId": review_id})

    # The inbox.

    async def inbox(self, cursor: str | None = None, limit: int = 50) -> MessagePage:
        return await self._ask("GET", "/inbox", params={"limit": limit, **({"cursor": cursor} if cursor else {})})

    async def message(self, message_id: str) -> MessageDetail:
        return await self._ask("GET", _path("inbox", message_id))

    # The packs.

    async def buy(self, applications: int) -> StartedPurchase:
        return await self._commit("POST", "/purchases", json={"applications": applications})

    async def purchase(self, purchase_id: str) -> Purchase:
        return await self._ask("GET", _path("purchases", purchase_id))

    # The work of a linked computer, as docs/link-protocol.md describes it. These are made once: whoever calls them goes on trying for
    # as long as the person wants, and not for a few seconds.

    async def start_link(self, device: str) -> LinkStarted:
        return await self._ask("POST", "/link/start", repeatable=False, json={"device": device})

    async def poll_link(self, secret: str) -> Linked:
        return await self._ask("POST", "/link/poll", repeatable=False, json={"secret": secret})

    async def greet_link(self, tasks_version: int, plan: str, state: str) -> None:
        """Which plan this computer works with, and whether it can now: ready, signed_out or limit."""
        hello: dict[str, Any] = {"tasksVersion": tasks_version, "plan": plan, "state": state}
        if plan == "chatgpt":
            # A website from before the Claude plan asks for this shape, and a newer one leaves it.
            hello["chatgpt"] = state
        await self._ask("POST", "/link/hello", repeatable=False, json=hello)

    async def next_task(self) -> Any:
        """Work for this computer, or None when none came: the website holds the call for up to 25 seconds."""
        return await self._ask("GET", "/link/next", repeatable=False, timeout=40.0)

    async def finish_task(self, task_id: str, result: dict[str, Any]) -> TaskDone:
        return await self._ask("POST", _path("link", "tasks", task_id, "result"), repeatable=False, json=result)
