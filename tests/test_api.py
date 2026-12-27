"""The client of the API: what it sends, what it tries again and what it never does, and what it makes of a refusal."""

from __future__ import annotations

import asyncio
import json
import re
import ssl
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import Any, get_type_hints

import httpx
import pytest

from aihawk import api, shapes
from aihawk.api import Api, ApiError, base_url, site_url
from aihawk.config import ConfigError
from fake_api import KEY, FakeApi

SCHEMA = Path(__file__).resolve().parents[1] / "web" / "src" / "contract" / "schema.ts"
DOWN = httpx.ConnectError("no route")
BUSY = (503, "unavailable", "AIHawk has a problem on its side.")


def call(work: Callable[[Api], Awaitable[Any]], key: str = KEY) -> Any:
    async def run() -> Any:
        async with Api(key) as client:
            return await work(client)

    return asyncio.run(run())


def refused(work: Callable[[Api], Awaitable[Any]], key: str = KEY) -> ApiError:
    with pytest.raises(ApiError) as caught:
        call(work, key)
    return caught.value


# What the shapes are.


def keys_in_schema() -> dict[str, set[str]]:
    """The names of the fields of each object the contract describes, with the ones it takes from another object."""
    text = re.sub(r"/\*\*.*?\*/|//[^\n]*", "", SCHEMA.read_text(encoding="utf-8"), flags=re.DOTALL)
    found: dict[str, set[str]] = {}
    for name, base, body in re.findall(r"export const (\w+) = (?:z\.object|(\w+)\.extend)\(\{(.*?)\}\);", text, flags=re.DOTALL):
        depth, names = 0, set()
        for token in re.findall(r"[{}()\[\]]|\w+(?=:)", body):
            if token in "{([":
                depth += 1
            elif token in "})]":
                depth -= 1
            elif depth == 0:
                names.add(token)
        found[name] = names | found.get(base, set())
    return found


@pytest.mark.parametrize(
    ("shape", "schema"),
    [
        (shapes.Offer, "offerSchema"), (shapes.SignInStarted, "signInStartedSchema"), (shapes.SignedIn, "signedInSchema"), (shapes.Ready, "readySchema"),
        (shapes.Account, "accountSchema"), (shapes.WorkAuthorization, "workAuthorizationSchema"), (shapes.Details, "detailsSchema"), (shapes.Search, "searchSchema"),
        (shapes.Resume, "resumeSchema"), (shapes.Mail, "mailSchema"), (shapes.Profile, "profileSchema"), (shapes.ResumeUploaded, "resumeUploadedSchema"),
        (shapes.Job, "jobSchema"), (shapes.JobDetail, "jobDetailSchema"), (shapes.JobPage, "jobPageSchema"),
        (shapes.Application, "applicationSchema"), (shapes.ApplicationDetail, "applicationDetailSchema"), (shapes.ApplicationPage, "applicationPageSchema"),
        (shapes.Question, "questionSchema"), (shapes.ReviewField, "reviewFieldSchema"), (shapes.Edit, "editSchema"), (shapes.Review, "reviewSchema"),
        (shapes.Message, "messageSchema"), (shapes.MessageDetail, "messageDetailSchema"), (shapes.MessagePage, "messagePageSchema"),
        (shapes.Purchase, "purchaseSchema"), (shapes.StartedPurchase, "startedPurchaseSchema"), (shapes.Pack, "packSchema"), (shapes.Score, "scoreSchema"),
    ],
)  # fmt: skip
def test_the_shapes_are_the_contracts(shape: Any, schema: str) -> None:
    assert set(get_type_hints(shape)) == keys_in_schema()[schema]


def test_the_api_the_tests_play_answers_in_the_contracts_shapes(fake: FakeApi) -> None:
    schema = keys_in_schema()
    review = fake.add("lst_0", "needs_review")["applicationId"]
    asks = fake.add("lst_1", "needs_answers")["applicationId"]
    assert set(call(Api.offer)) == schema["offerSchema"]
    assert set(call(Api.account)) == schema["accountSchema"]
    assert set(call(Api.profile)) == schema["profileSchema"] and set(call(Api.profile)["details"]) == schema["detailsSchema"]
    assert set(call(Api.jobs)["jobs"][0]) == schema["jobSchema"]
    assert set(call(lambda client: client.job("lst_0"))) == schema["jobDetailSchema"]
    assert set(call(Api.applications)["applications"][0]) == schema["applicationSchema"]
    assert set(call(lambda client: client.application(asks))) == schema["applicationDetailSchema"]
    read = call(lambda client: client.review(review))
    assert set(read) == schema["reviewSchema"] and set(read["fields"][0]) == schema["reviewFieldSchema"]
    assert set(call(lambda client: client.buy(100))) == schema["startedPurchaseSchema"]


# What is sent.


def test_the_key_goes_with_the_calls_and_signing_in_needs_none(new: FakeApi) -> None:
    started = call(lambda client: client.start_sign_in("jane@example.com"), key="")
    signed_in = call(lambda client: client.verify_sign_in(started["signInId"], "12345678", "a" * 90), key="")
    assert signed_in["apiKey"] == KEY
    assert new.called("POST", "/sign-in/verify")[0]["acceptTerms"] is True
    assert refused(Api.account, key="ahk_another").code == "signed_out"
    assert call(Api.account)["email"] == "jane@example.com"


def test_a_search_sends_what_it_was_given_and_nothing_it_was_not(monkeypatch: pytest.MonkeyPatch) -> None:
    seen: list[httpx.Request] = []
    answer = {"jobs": [], "nextCursor": None, "unknownPlaces": []}
    monkeypatch.setattr(api, "transport", lambda: httpx.MockTransport(lambda request: seen.append(request) or httpx.Response(200, json=answer)))
    call(lambda client: client.jobs(["Data Engineer", "Analyst"], ["Berlin"], remote=False, days=7, exclude=["senior"], limit=10))
    call(Api.jobs)
    assert seen[0].url.params.multi_items() == [
        ("title", "Data Engineer"), ("title", "Analyst"), ("place", "Berlin"), ("exclude", "senior"), ("remote", "false"), ("postedWithinDays", "7"), ("limit", "10"),
    ]  # fmt: skip
    # With nothing to look for it is the saved search, which is the API's to know.
    assert seen[1].url.query == b""


def test_a_chatgpt_hello_also_has_the_shape_of_a_website_from_before_the_claude_plan(monkeypatch: pytest.MonkeyPatch) -> None:
    seen: list[httpx.Request] = []
    monkeypatch.setattr(api, "transport", lambda: httpx.MockTransport(lambda request: seen.append(request) or httpx.Response(204)))
    call(lambda client: client.greet_link(1, "chatgpt", "limit"))
    call(lambda client: client.greet_link(1, "claude", "ready"))
    assert [json.loads(request.content) for request in seen] == [
        {"tasksVersion": 1, "plan": "chatgpt", "state": "limit", "chatgpt": "limit"},
        {"tasksVersion": 1, "plan": "claude", "state": "ready"},
    ]


def test_a_resumes_name_goes_with_it_whatever_letters_it_has(fake: FakeApi) -> None:
    call(lambda client: client.put_resume("Žofie Nováková (1).pdf", b"%PDF-1.4"))
    assert fake.resume and fake.resume["fileName"] == "Žofie Nováková (1).pdf"
    assert call(Api.resume) == b"%PDF-1.4"


def test_an_id_from_the_command_line_cannot_reach_another_address(fake: FakeApi) -> None:
    refused(lambda client: client.job("../account"))
    assert fake.calls[-1][1] in ("/jobs/../account", "/jobs/..%2Faccount") and not fake.called("GET", "/account")


# A connection that is not made.


def test_a_certificate_that_is_not_trusted_is_told_from_no_connection(monkeypatch: pytest.MonkeyPatch) -> None:
    def refuse(_: httpx.Request) -> httpx.Response:
        # As httpx gives it: the reason is under two errors of the connection.
        try:
            raise OSError("connect") from ssl.SSLCertVerificationError("certificate has expired")
        except OSError as error:
            raise httpx.ConnectError("connect") from error

    monkeypatch.setattr(api, "transport", lambda: httpx.MockTransport(refuse))
    error = refused(Api.account)
    assert error.code == "unreachable" and "Check this computer's date and time." in error.message and "internet connection" not in error.message


# What is tried again.


@pytest.mark.parametrize("trouble", [DOWN, BUSY, (429, "rate_limited", "Too many calls.")])
def test_a_read_is_tried_again_when_the_service_does_not_answer(fake: FakeApi, trouble: Any) -> None:
    fake.instead["GET /account"] = [trouble, trouble, trouble]
    assert call(Api.account)["email"] == "jane@example.com"
    assert len(fake.called("GET", "/account")) == 4
    fake.instead["GET /account"] = [trouble] * 4
    assert refused(Api.account).code in ("unreachable", "unavailable", "rate_limited")


@pytest.mark.parametrize("trouble", [DOWN, BUSY, (429, "rate_limited", "Too many calls.")])
@pytest.mark.parametrize("name", ["approve", "reject", "answers", "purchases"])
def test_what_sends_something_is_never_tried_again_by_itself(fake: FakeApi, name: str, trouble: Any) -> None:
    works = {
        "approve": ("/applications/app_1/review/approve", lambda client: client.approve("app_1", "rev", [])),
        "reject": ("/applications/app_1/review/reject", lambda client: client.reject("app_1", "rev")),
        "answers": ("/applications/app_1/answers", lambda client: client.answer("app_1", [])),
        "purchases": ("/purchases", lambda client: client.buy(100)),
    }
    path, work = works[name]
    fake.instead[f"POST {path}"] = [trouble]
    error = refused(work)
    assert len(fake.called("POST", path)) == 1
    # Whether it was done is not known only when no answer came or the service failed.
    assert error.unanswered == (trouble is DOWN or trouble is BUSY)


def test_applying_is_tried_again_with_the_same_request_id_and_starts_each_job_once(fake: FakeApi) -> None:
    fake.instead["POST /applications"] = ["done", DOWN]
    result = call(lambda client: client.apply("11111111-1111-4111-8111-111111111111", [{"listingId": "lst_0"}], True))
    assert [body["requestId"] for body in fake.called("POST", "/applications")] == ["11111111-1111-4111-8111-111111111111"] * 2
    assert result["results"][0]["ok"] and len(fake.applications) == 1


def test_a_refusal_is_not_tried_again(fake: FakeApi) -> None:
    assert refused(lambda client: client.job("lst_99")).code == "job_not_found"
    assert len(fake.called("GET", "/jobs/lst_99")) == 1


def test_the_service_says_how_long_to_wait_and_a_long_wait_is_told_and_not_waited(monkeypatch: pytest.MonkeyPatch) -> None:
    waits: list[float] = []

    async def sleep(seconds: float) -> None:
        waits.append(seconds)

    monkeypatch.setattr(api.asyncio, "sleep", sleep)
    seen: list[httpx.Request] = []
    after = {"seconds": "7"}

    def limited(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        return httpx.Response(429, headers={"Retry-After": after["seconds"]}, json={"code": "rate_limited", "message": "Too many searches. Wait a moment."})

    monkeypatch.setattr(api, "transport", lambda: httpx.MockTransport(limited))
    assert refused(Api.jobs).message == "Too many searches. Wait a moment."
    assert waits == [7.0, 7.0, 7.0] and len(seen) == 4
    after["seconds"] = "3600"
    refused(Api.jobs)
    assert len(seen) == 5 and len(waits) == 3


# What a refusal says.


def test_a_refusal_has_the_services_words_and_what_else_it_said(fake: FakeApi) -> None:
    fields = {"details.phone": "This number is too short or too long."}
    fake.instead["PATCH /profile"] = [(422, "invalid_details", "Some of this does not fit.", {"fields": fields})]
    error = refused(lambda client: client.update_profile(details={"phone": "1"}))
    assert (error.status, error.code, str(error), error.extra) == (422, "invalid_details", "Some of this does not fit.", {"fields": fields})
    assert not error.unanswered


@pytest.mark.parametrize("answer", [httpx.Response(502, text="<html>Bad gateway</html>"), httpx.Response(500, json=["?"]), httpx.Response(404, text="")])
def test_an_answer_that_is_not_the_apis_never_shows_its_text(monkeypatch: pytest.MonkeyPatch, answer: httpx.Response) -> None:
    monkeypatch.setattr(api, "transport", lambda: httpx.MockTransport(lambda request: httpx.Response(answer.status_code, content=answer.content)))
    assert str(refused(Api.account)) == "AIHawk has a problem on its side. Try again in a few minutes."


def test_a_page_in_place_of_an_answer_is_a_problem_of_the_service(monkeypatch: pytest.MonkeyPatch) -> None:
    # A hotel's sign-in page answers 200 to everything.
    monkeypatch.setattr(api, "transport", lambda: httpx.MockTransport(lambda request: httpx.Response(200, text="<html>Welcome</html>")))
    assert refused(Api.account).code == "unavailable"


def test_a_redirect_is_not_followed_so_the_key_goes_to_no_other_address(monkeypatch: pytest.MonkeyPatch) -> None:
    seen: list[str] = []

    def moved(request: httpx.Request) -> httpx.Response:
        seen.append(request.url.host)
        return httpx.Response(307, headers={"Location": "https://elsewhere.example.com/"})

    monkeypatch.setattr(api, "transport", lambda: httpx.MockTransport(moved))
    refused(Api.account)
    assert set(seen) == {"aihawk.app"}


def test_a_companys_words_cannot_move_the_cursor_or_turn_the_text(fake: FakeApi) -> None:
    fake.jobs[0]["title"] = "Engineer\x1b[2J\x07 \u202erenignE"
    fake.jobs[0]["locations"] = ["Ber\x9blin"]
    job = call(Api.jobs)["jobs"][0]
    assert job["title"] == "Engineer[2J renignE" and job["locations"] == ["Berlin"]
    # What makes a text a text stays.
    assert "\n\n- Python" in call(lambda client: client.job("lst_1"))["description"]


# Where it goes, and the dry run.


def test_the_address_can_be_changed_but_the_key_never_goes_in_the_clear(monkeypatch: pytest.MonkeyPatch) -> None:
    assert (base_url(), site_url()) == ("https://aihawk.app/api/v1", "https://aihawk.app")
    for given in ("http://127.0.0.1:3012/api/v1/", "http://localhost:3012/api/v1", "https://aihawk.example.com/api/v1"):
        monkeypatch.setenv("AIHAWK_API", given)
        assert base_url() == given.rstrip("/")
    assert site_url() == "https://aihawk.example.com"
    for given in ("http://aihawk.example.com/api/v1", "aihawk.example.com", "ftp://127.0.0.1/", "http://127.0.0.1.example.com/"):
        monkeypatch.setenv("AIHAWK_API", given)
        with pytest.raises(ConfigError, match="AIHAWK_API"):
            base_url()


def test_a_dry_run_sends_no_application_no_approval_no_answer_and_no_purchase(fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("AIHAWK_DRY_RUN", "1")
    works = [
        lambda client: client.apply("id", [{"listingId": "lst_0"}], True), lambda client: client.answer("app_1", []), lambda client: client.approve("app_1", "rev", []),
        lambda client: client.reject("app_1", "rev"), lambda client: client.buy(100),
    ]  # fmt: skip
    for work in works:
        error = refused(work)
        assert (error.code, error.message, error.unanswered) == ("dry_run", "This is a dry run: nothing was sent.", False)
    assert fake.calls == []
    assert call(Api.account)["email"] == "jane@example.com"


def test_no_call_that_sends_something_goes_around_the_dry_run() -> None:
    """Every call that writes is either one a trial may make, named here, or goes through `_commit`."""
    source = Path(api.__file__).read_text(encoding="utf-8")
    writes = re.findall(r"self\._ask\(\"(POST|PUT|PATCH|DELETE)\", (.+?)[,)]", source)
    harmless = {'"/sign-in/start"', '"/sign-in/verify"', '"/keys/current"', '"/profile"', '"/resume"', '_path("applications"'}
    # What the person's own AI made of jobs and forms. The website sends none of it to an employer.
    own_ai = {'"/scores"', '"/link/start"', '"/link/poll"', '"/link/hello"', '_path("link"'}
    assert {path for _, path in writes} == harmless | own_ai
    assert json.dumps(re.findall(r'_ask\("(\w+)", _path\("applications", application_id, "review", "(\w+)"', source)) == '[["PUT", "draft"]]'
