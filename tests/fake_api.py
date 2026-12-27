"""AIHawk's API as the tests see it: one invented person, invented jobs and an invented company's form, all in memory. It keeps to the
shapes of web/src/contract/schema.ts, which test_api.py checks, and records every call."""

from __future__ import annotations

import json
import re
from collections.abc import Callable
from typing import Any
from urllib.parse import unquote

import httpx

KEY = "ahk_test_abcdefgh1234"
CODE = "12345678"
PDF = b"%PDF-1.4\n%invented\n"
NOW = "2026-12-23T10:00:00.000Z"
ADDRESS = "jane.doe@inbox.example.com"
PACKS = [{"applications": 100, "amountCents": 600}, {"applications": 250, "amountCents": 1500}, {"applications": 1000, "amountCents": 6000}]
DETAILS = {
    "firstName": "Jane", "lastName": "Doe", "email": "jane@example.com", "phone": "+13125550142", "country": "US", "postalCode": "60601", "city": "Chicago",
    "state": "IL", "linkedin": None, "github": None, "website": None, "workAuthorizations": [{"country": "US", "authorized": True, "needsSponsorship": False}],
}  # fmt: skip
NO_DETAILS = {name: [] if name == "workAuthorizations" else None if value is None or name in ("city", "state") else "" for name, value in DETAILS.items()}
SEARCH = {"titles": ["Backend Engineer"], "places": ["Berlin"], "remote": True, "exclude": [], "postedWithinDays": 14}
NO_SEARCH = {"titles": [], "places": [], "remote": True, "exclude": [], "postedWithinDays": 14}
COMPANIES = ("Northwind Robotics", "Harbor Analytics", "Juniper Labs", "Cobalt Freight", "Maple Health", "Quarry Bank", "Tidewater Energy", "Lantern Media")
ROLES = ("Backend Engineer", "Platform Engineer", "Data Engineer", "Software Engineer, Payments", "Site Reliability Engineer")


def job(number: int, **changes: Any) -> dict[str, Any]:
    company = COMPANIES[number % len(COMPANIES)]
    return {
        "listingId": f"lst_{number}", "title": ROLES[number % len(ROLES)], "company": company, "logo": None, "locations": ["Berlin, Germany"], "workplace": "hybrid",
        "employment": "Full time", "salary": "€70k to €90k a year", "postedAt": "2026-12-20T09:00:00.000Z", "url": f"https://jobs.example.com/{number}",
        "application": None, "score": None, **changes,
    }  # fmt: skip


def field(field_id: str, label: str, kind: str = "text", value: Any = None, **changes: Any) -> dict[str, Any]:
    return {
        "fieldId": field_id, "section": "Application questions", "label": label, "kind": kind, "value": value, "shown": None, "options": None, "required": True,
        "editable": True, "needsAnswer": False, "fileName": None, "removable": False, "links": [], "draft": None, **changes,
    }  # fmt: skip


def options(*labels: str) -> list[dict[str, str]]:
    return [{"label": label, "value": label.lower().replace(" ", "_")} for label in labels]


def form() -> list[dict[str, Any]]:
    """A company's form as it comes back filled in, with one of each thing a person can meet in it."""
    about = {"section": "About you"}
    return [
        field("name", "Full name", value="Jane Doe", **about),
        field("email", "Email", "email", ADDRESS, editable=False, **about),
        field("resume", "Resume", "file", fileName="Jane-Doe.pdf", editable=False, **about),
        field("letter", "Cover letter", "file", fileName="Letter.pdf", removable=True, required=False, **about),
        field("start", "When can you start?", "single_select", options=options("Right away", "In one month", "Later"), needsAnswer=True),
        field("salary", "Salary you expect", value=None, required=False, draft={"value": "85000", "basis": "from your last answer"}),
        field("tools", "Which of these do you use?", "multi_select", ["python"], options=options("Python", "Go", "Rust")),
        field("relocate", "Would you relocate?", "boolean", False),
        field("why", "Why this company?", "textarea", "I like robots.\nAnd warehouses."),
        field("terms", "I have read the privacy notice", "checkbox", True, links=[{"label": "Privacy notice", "url": "https://jobs.example.com/privacy"}]),
    ]


class FakeApi:
    def __init__(self, new: bool = False, jobs: int = 8) -> None:
        # A new person has an account with nothing in it; the other has all that an application needs.
        self.calls: list[tuple[str, str, Any]] = []
        self.key = KEY
        self.left = {"free": 25, "paid": 0, "total": 25}
        self.packs_on_sale = True
        self.details = dict(NO_DETAILS if new else DETAILS)
        self.search = dict(NO_SEARCH if new else SEARCH)
        self.resume: dict[str, Any] | None = None if new else {"fileName": "Jane-Doe.pdf", "bytes": len(PDF), "uploadedAt": NOW}
        self.pdf = PDF
        self.suggestions: dict[str, Any] = {}
        # Where companies write to: made with the first application.
        self.address = None if new else ADDRESS
        # How many looks at the purchase before the person has done their part in the browser.
        self.looks = 1
        self.jobs = [job(number) for number in range(jobs)]
        self.unknown_places: list[str] = []
        self.applications: dict[str, dict[str, Any]] = {}
        self.requests: dict[str, dict[str, Any]] = {}
        self.forms: dict[str, dict[str, Any]] = {}
        # What a job is refused with, by its id: a code of the contract.
        self.refused: dict[str, str] = {}
        self.messages: list[dict[str, Any]] = []
        self.purchases: dict[str, dict[str, Any]] = {}
        # Answers to give instead of the true ones, by "METHOD /path": an exception to raise, a response, or a status, a code and a message. With
        # `done` first, the call is done all the same, and only its answer is lost.
        self.instead: dict[str, list[Any]] = {}
        # The link of a computer: the key it was given, what it said of itself, the work it is still to get, and what it answered.
        self.link_key = "ahk_link_abcdefgh1234"
        self.linked = False
        self.approved = True
        self.greeted: list[str] = []
        # The plan each hello named; the website takes work from these.
        self.plans: list[str] = []
        self.offered = {"chatgpt", "claude"}
        self.tasks: list[dict[str, Any]] = []
        self.in_hand: dict[str, dict[str, Any]] = {}
        self.results: dict[str, dict[str, Any]] = {}
        self.scores: dict[str, dict[str, Any]] = {}

    def transport(self) -> httpx.MockTransport:
        return httpx.MockTransport(self.answer)

    def called(self, method: str, path: str) -> list[Any]:
        """The bodies of the calls to one address."""
        return [body for made, where, body in self.calls if (made, where) == (method, path)]

    def answer(self, request: httpx.Request) -> httpx.Response:
        path = request.url.path.removeprefix("/api/v1") or "/"
        body: Any = request.content
        if request.headers.get("content-type") == "application/json":
            body = json.loads(body)
        self.calls.append((request.method, path, body))
        planned = self.instead.get(f"{request.method} {path}", [])
        scripted = planned.pop(0) if planned else None
        if scripted == "done":
            self._answer(request, path, body)
            scripted = planned.pop(0)
        if isinstance(scripted, Exception):
            raise scripted
        if isinstance(scripted, httpx.Response):
            return scripted
        if scripted:
            status, code, message, *extra = scripted
            return self.refusal(status, code, message, **(extra[0] if extra else {}))
        return self._answer(request, path, body)

    @staticmethod
    def refusal(status: int, code: str, message: str, **extra: Any) -> httpx.Response:
        return httpx.Response(status, json={"code": code, "message": message, **extra})

    def _answer(self, request: httpx.Request, path: str, body: Any) -> httpx.Response:
        public = path in ("/", "/link/start", "/link/poll") or path.startswith("/sign-in/")
        if path.startswith("/link/") and not public:
            # The key of a linked computer opens these, and these alone.
            if not self.linked or request.headers.get("authorization") != f"Bearer {self.link_key}":
                return self.refusal(401, "signed_out", "This computer is not linked any more. Run aihawk link again.")
        elif not public and request.headers.get("authorization") != f"Bearer {self.key}":
            return self.refusal(401, "signed_out", "You are signed out. Sign in again.")
        for pattern, handler in self.routes():
            if found := re.fullmatch(pattern, f"{request.method} {path}"):
                done = handler(request, body, *(unquote(part) for part in found.groups()))
                return done if isinstance(done, httpx.Response) else httpx.Response(200, json=done)
        return self.refusal(404, "not_found", "There is nothing at this address.")

    def routes(self) -> list[tuple[str, Callable[..., Any]]]:
        one = r"/([^/]+)"
        return [
            (r"GET /", lambda *_: self.offer()),
            (r"POST /sign-in/start", self.start),
            (r"POST /sign-in/verify", self.verify),
            (r"DELETE /keys/current", lambda *_: httpx.Response(204)),
            (r"GET /account", lambda *_: self.account()),
            (r"GET /profile", lambda *_: self.profile()),
            (r"PATCH /profile", self.patch),
            (r"PUT /resume", self.put_resume),
            (r"GET /resume", lambda *_: httpx.Response(200, content=self.pdf, headers={"Content-Type": "application/pdf"})),
            (r"GET /jobs", self.list_jobs),
            (rf"GET /jobs{one}", self.one_job),
            (r"PUT /scores", self.save_scores),
            (r"POST /applications", self.apply),
            (r"GET /applications", self.list_applications),
            (rf"GET /applications{one}", lambda _, __, key: self.applications.get(key) or self.refusal(404, "application_not_found", "There is no such application.")),
            (rf"POST /applications{one}/answers", self.answers),
            (rf"GET /applications{one}/review", lambda _, __, key: self.review(key)),
            (rf"PUT /applications{one}/review/draft", self.save),
            (rf"POST /applications{one}/review/approve", self.approve),
            (rf"POST /applications{one}/review/reject", self.reject),
            (r"GET /inbox", lambda *_: {"messages": [{name: value for name, value in item.items() if name not in ("to", "text")} for item in self.messages], "nextCursor": None}),
            (rf"GET /inbox{one}", lambda _, __, key: next((item for item in self.messages if item["messageId"] == key), None) or self.refusal(404, "message_not_found", "There is no such message.")),
            (r"POST /purchases", self.buy),
            (rf"GET /purchases{one}", self.purchase),
            (r"POST /link/start", self.start_link),
            (r"POST /link/poll", self.poll_link),
            (r"POST /link/hello", self.greet_link),
            (r"GET /link/next", lambda *_: self.next_task()),
            (rf"POST /link/tasks{one}/result", self.take_result),
        ]

    # Signing in.

    def offer(self) -> dict[str, Any]:
        return {
            "freeApplications": 25, "priceCents": 6, "currency": "usd", "packs": PACKS, "packsOnSale": self.packs_on_sale, "termsVersion": "1",
            "termsUrl": "https://example.com/terms", "privacyUrl": "https://example.com/privacy",
        }  # fmt: skip

    def start(self, _: httpx.Request, body: Any) -> Any:
        if "@" not in body["email"]:
            return self.refusal(400, "invalid_email", "That is not an email address. Check it and try again.")
        return httpx.Response(202, json={"signInId": "sgn_1", "sentTo": f"{body['email'][0]}***@example.com", "expiresInSeconds": 600})

    def verify(self, _: httpx.Request, body: Any) -> Any:
        if body["code"] != CODE:
            return self.refusal(400, "wrong_code", "That code is not right.", triesLeft=4)
        assert body["acceptTerms"] is True and 0 < len(body["device"]) <= 60
        return {"apiKey": self.key, "keyId": "key_1", "email": "jane@example.com", "created": True}

    # The person.

    def ready(self) -> dict[str, Any]:
        has = {
            "resume": self.resume is not None,
            "details": all(self.details[name] for name in ("firstName", "lastName", "email", "phone", "country", "postalCode", "workAuthorizations")),
        }
        return {**has, "missing": [name for name, there in has.items() if not there]}

    def account(self) -> dict[str, Any]:
        return {
            "email": "jane@example.com", "applicationsLeft": self.left, "hasBought": False, "priceCents": 6, "packs": PACKS,
            "packsOnSale": self.packs_on_sale, "ready": self.ready(),
        }  # fmt: skip

    def profile(self) -> dict[str, Any]:
        return {"details": self.details, "resume": self.resume, "search": self.search, "mail": {"address": self.address}, "ready": self.ready()}

    def patch(self, _: httpx.Request, body: Any) -> Any:
        details = body.get("details") or {}
        if "x" in details.get("postalCode", ""):
            return self.refusal(422, "invalid_details", "Some details are not right.", fields={"details.postalCode": "This is not a postal code of that country."})
        self.details.update(details)
        self.search.update(body.get("search") or {})
        return self.profile()

    def put_resume(self, request: httpx.Request, body: bytes) -> Any:
        assert request.headers["content-type"] == "application/pdf"
        self.pdf = body
        self.resume = {"fileName": unquote(request.headers["x-file-name"]), "bytes": len(body), "uploadedAt": f"2026-12-23T10:00:{len(self.calls) % 60:02d}.000Z"}
        # What was empty is filled in with what the resume says.
        self.details.update({name: value for name, value in self.suggestions.items() if name in self.details and not self.details[name]})
        self.search["titles"] = self.search["titles"] or self.suggestions.get("titles", [])
        return {"resume": self.resume, "suggestions": self.suggestions}

    # The jobs.

    def list_jobs(self, request: httpx.Request, _: Any) -> Any:
        given = request.url.params
        start, size = int(given.get("cursor") or 0), int(given.get("limit") or 50)
        applied = {item["listingId"]: {"applicationId": item["applicationId"], "status": item["status"]} for item in self.applications.values()}
        page = [{**item, "application": item["application"] or applied.get(item["listingId"])} for item in self.jobs[start : start + size]]
        return {"jobs": page, "nextCursor": str(start + size) if start + size < len(self.jobs) else None, "unknownPlaces": self.unknown_places}

    def one_job(self, _: httpx.Request, __: Any, listing_id: str) -> Any:
        found = next((item for item in self.jobs if item["listingId"] == listing_id), None)
        if found is None:
            return self.refusal(404, "job_not_found", "This job is no longer listed.")
        return {**found, "description": f"{found['company']} looks for a {found['title']}.\n\n- Python\n- Postgres", "tailoredResume": None}

    def save_scores(self, _: httpx.Request, body: Any) -> Any:
        assert 1 <= len(body["scores"]) <= 100
        for item in body["scores"]:
            assert item["score"].keys() == {"value", "reason"} and item["score"]["value"] in (1, 2, 3, 4, 5) and len(item["score"]["reason"]) <= 400
            self.scores[item["listingId"]] = item["score"]
        return {"saved": len(body["scores"])}

    # The applications.

    def add(self, listing_id: str = "lst_0", status: str = "sending", review: bool = True, **changes: Any) -> dict[str, Any]:
        """An application of the person's, wherever it was started."""
        about = next((item for item in self.jobs if item["listingId"] == listing_id), None) or {"title": None, "company": None, "url": None}
        number = len(self.applications) + 1
        item = {
            "applicationId": f"app_{number}", "status": "sending", "listingId": listing_id, "title": about["title"], "company": about["company"], "url": about["url"],
            "createdAt": f"2026-12-23T10:00:{number:02d}.000Z", "updatedAt": NOW, "sentAt": None, "confirmed": None, "failure": None, "charged": None, "questionCount": 0,
            "review": review, "reviewExpiresAt": None, "questions": [], "answers": [],
        }  # fmt: skip
        self.applications[item["applicationId"]] = item
        self.move(item["applicationId"], status)
        item.update(changes)
        return item

    def move(self, application_id: str, status: str) -> None:
        item = self.applications[application_id]
        item["status"] = status
        if status == "needs_review":
            self.forms[application_id] = {"reviewId": f"rev_{application_id}_1", "fields": form(), "edits": []}
            item.update(questionCount=1, reviewExpiresAt="2026-12-30T10:00:00.000Z")
        elif status == "needs_answers":
            item.update(questionCount=2, questions=[
                {"questionId": "q1", "label": "Do you hold a driving licence?", "kind": "yes_no", "choices": None, "context": None},
                {"questionId": "q2", "label": "Notice period", "kind": "text", "choices": None, "context": "Your current job"},
            ])  # fmt: skip
        elif status == "sent":
            item.update(sentAt=NOW, confirmed=True, charged=True, answers=[{"label": "Full name", "value": "Jane Doe"}])
        elif status == "failed":
            item.update(charged=False, failure={"reason": "job_closed", "message": "The company closed this job before the application was sent.", "canRetry": False})

    def apply(self, _: httpx.Request, body: Any) -> Any:
        if body["requestId"] in self.requests:
            return self.requests[body["requestId"]]
        if self.ready()["missing"]:
            return self.refusal(409, "profile_incomplete", "Add your resume first.", missing=self.ready()["missing"])
        if not self.left["total"]:
            return self.refusal(402, "no_applications_left", "You have no applications left.")
        self.address = ADDRESS
        results = []
        for asked in body["jobs"]:
            listing_id = asked.get("listingId")
            about = {"listingId": listing_id, "jobUrl": asked.get("jobUrl")}
            code = self.refused.get(listing_id or asked["jobUrl"])
            if code and not (code == "not_reviewable" and not body["review"]):
                results.append({**about, "ok": False, "code": code, "message": f"This one cannot go: {code.replace('_', ' ')}."})
                continue
            self.left = {**self.left, "free": self.left["free"] - 1, "total": self.left["total"] - 1}
            item = self.add(listing_id or "", review=body["review"], **({} if listing_id else {"listingId": None, "url": asked["jobUrl"]}))
            results.append({**about, "ok": True, "application": {name: value for name, value in item.items() if name not in ("questions", "answers")}})
        self.requests[body["requestId"]] = {"results": results, "applicationsLeft": self.left}
        return self.requests[body["requestId"]]

    def list_applications(self, request: httpx.Request, _: Any) -> Any:
        given = request.url.params
        items = [item for item in reversed(self.applications.values()) if given.get("status") in (None, item["status"])]
        start, size = int(given.get("cursor") or 0), int(given.get("limit") or 50)
        counted = [item["status"] for item in self.applications.values()]
        return {
            "applications": [{name: value for name, value in item.items() if name not in ("questions", "answers")} for item in items[start : start + size]],
            "nextCursor": str(start + size) if start + size < len(items) else None,
            "counts": {
                "waiting": counted.count("needs_review") + counted.count("needs_answers"), "sending": counted.count("sending"),
                "sent": counted.count("sent") + counted.count("not_confirmed"), "failed": counted.count("failed"),
            },
        }  # fmt: skip

    def answers(self, _: httpx.Request, body: Any, key: str) -> Any:
        if self.applications[key]["status"] != "needs_answers":
            return self.refusal(409, "not_waiting", "This application is not waiting for you.")
        if len(body["answers"]) < len(self.applications[key]["questions"]):
            return self.refusal(422, "invalid_answer", "Answer every question.", questionId="q2")
        self.move(key, "sending")
        return self.applications[key]

    # The review.

    def review(self, key: str) -> Any:
        if self.applications[key]["status"] != "needs_review":
            return self.refusal(409, "not_waiting", "This application is not waiting for you.")
        kept = self.forms[key]
        return {
            "application": self.applications[key], "reviewId": kept["reviewId"], "fields": kept["fields"], "edits": kept["edits"], "expiresAt": "2026-12-30T10:00:00.000Z",
            "sentWithIt": {"name": "Jane Doe", "email": ADDRESS, "phone": "+13125550142", "place": "Chicago, IL", "resumeFileName": "Jane-Doe.pdf", "tailored": False},
        }  # fmt: skip

    def change_form(self, key: str) -> None:
        """The company's form is another one from now on, with one question more."""
        kept = self.forms[key]
        self.forms[key] = {"reviewId": f"{kept['reviewId']}b", "fields": [*form(), field("visa", "Do you need a visa?", "boolean", needsAnswer=True)], "edits": []}

    def _stale(self, key: str, body: Any) -> httpx.Response | None:
        if self.applications[key]["status"] != "needs_review":
            return self.refusal(409, "not_waiting", "This application is not waiting for you.")
        if body["reviewId"] != self.forms[key]["reviewId"]:
            return self.refusal(409, "form_changed", "The company's form has changed since you read it.")
        return None

    def save(self, _: httpx.Request, body: Any, key: str) -> Any:
        if refused := self._stale(key, body):
            return refused
        self.forms[key]["edits"] = body["edits"]
        return httpx.Response(204)

    def problems(self, key: str, body: Any) -> list[dict[str, str]]:
        given = {edit["fieldId"]: edit["value"] for edit in body["edits"]}
        return [
            {"fieldId": item["fieldId"], "message": "This one needs an answer."} for item in self.forms[key]["fields"] if item["needsAnswer"] and given.get(item["fieldId"]) in (None, "")
        ]

    def approve(self, _: httpx.Request, body: Any, key: str) -> Any:
        if refused := self._stale(key, body):
            return refused
        if problems := self.problems(key, body):
            return self.refusal(422, "fix_answers", "Some answers need another look.", problems=problems)
        self.forms[key]["approved"] = body
        self.move(key, "sending")
        return self.applications[key]

    def reject(self, _: httpx.Request, body: Any, key: str) -> Any:
        if refused := self._stale(key, body):
            return refused
        self.move(key, "failed")
        self.applications[key]["failure"] = {"reason": "rejected", "message": "You chose not to send it.", "canRetry": True}
        return self.applications[key]

    # The packs.

    def buy(self, _: httpx.Request, body: Any) -> Any:
        if not self.packs_on_sale:
            return self.refusal(503, "not_on_sale", "Packs are not on sale yet.")
        pack = next(pack for pack in PACKS if pack["applications"] == body["applications"])
        made = {"purchaseId": f"pur_{len(self.purchases) + 1}", "status": "pending", **pack, "takenBack": 0, "createdAt": NOW, "paidAt": None}
        self.purchases[made["purchaseId"]] = made
        return httpx.Response(201, json={**made, "checkoutUrl": f"https://pay.example.com/{made['purchaseId']}"})

    def purchase(self, _: httpx.Request, __: Any, key: str) -> Any:
        made = self.purchases[key]
        self.looks -= 1
        if self.looks < 0 and made["status"] == "pending":
            made.update(status="paid", paidAt=NOW)
            self.left = {"free": self.left["free"], "paid": self.left["paid"] + made["applications"], "total": self.left["total"] + made["applications"]}
        return made


    # The link of a computer, as docs/link-protocol.md has it.

    def start_link(self, _: httpx.Request, body: Any) -> Any:
        assert 0 < len(body["device"]) <= 60
        return {"secret": "poll-secret-1", "code": "K7M4QXR", "url": "https://elsewhere.example.com/link", "expiresInSeconds": 600, "askAgainAfterSeconds": 0}

    def poll_link(self, _: httpx.Request, body: Any) -> Any:
        assert body == {"secret": "poll-secret-1"}
        if not self.approved:
            return {"state": "waiting"}
        if self.linked:
            return self.refusal(404, "code_expired", "This code is no longer good. Run aihawk link again.")
        self.linked = True
        return {"state": "linked", "apiKey": self.link_key, "email": "jane@example.com"}

    def greet_link(self, _: httpx.Request, body: Any) -> Any:
        assert body["state"] in ("ready", "signed_out", "limit")
        # A ChatGPT computer also says its state the way websites from before the Claude plan ask for it.
        assert body == {"tasksVersion": body["tasksVersion"], "plan": body["plan"], "state": body["state"]} | ({"chatgpt": body["state"]} if body["plan"] == "chatgpt" else {})
        if body["tasksVersion"] != 1:
            return self.refusal(409, "update_needed", "AIHawk on this computer is out of date. Update it and link it again.")
        if body["plan"] not in self.offered:
            return self.refusal(409, "plan_not_offered", "This website does not take work from your Claude plan yet.")
        self.plans.append(body["plan"])
        self.greeted.append(body["state"])
        return httpx.Response(204)

    def next_task(self) -> Any:
        if not self.greeted:
            return self.refusal(409, "say_hello", "Say hello first.")
        if not self.tasks:
            return httpx.Response(204)
        task = self.tasks.pop(0)
        self.in_hand[task["taskId"]] = task
        return {"answerWithinSeconds": 240, **task}

    def take_result(self, _: httpx.Request, body: Any, key: str) -> Any:
        if key not in self.in_hand:
            return self.refusal(404, "task_not_found", "This computer does not have this task.")
        self.results.setdefault(key, body)
        return {"taskId": key, "kind": self.in_hand[key]["kind"], "state": "done" if "output" in body else "failed", "message": None}


def message(number: int, **changes: Any) -> dict[str, Any]:
    return {
        "messageId": f"msg_{number}", "from": "jobs@northwind.example.com", "fromName": "Northwind Robotics", "subject": "Your application", "preview": "Thank you",
        "receivedAt": NOW, "isCode": False, "to": ADDRESS, "text": "Thank you for applying.\n\nWe read every application.", **changes,
    }  # fmt: skip
