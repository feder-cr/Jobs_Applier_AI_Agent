"""The search with no screen in it: signing in, the applications asked for exactly once, and a decision made exactly once."""

from __future__ import annotations

import asyncio
import csv
import sqlite3
import stat
import sys
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import Any

import httpx
import pytest

from aihawk import session as session_module
from aihawk.api import ApiError
from aihawk.config import KEY_FILE
from aihawk.session import Session, as_request, device
from fake_api import CODE, KEY, FakeApi

DOWN = httpx.ConnectError("no route")
SILENT = [DOWN] * 4


def run(home: Path, work: Callable[[Session], Awaitable[Any]]) -> Any:
    async def whole() -> Any:
        session = Session(home)
        try:
            if session.signed_in():
                await session.refresh()
            return await work(session)
        finally:
            await session.close()

    return asyncio.run(whole())


# Who the person is.


def test_the_key_made_by_signing_in_is_kept_for_its_owner_alone_and_the_orcarouter_key_is_never_touched(tmp_path: Path, new: FakeApi) -> None:
    (tmp_path / KEY_FILE).write_text("sk-orca-the-persons", encoding="utf-8")

    async def sign_in(session: Session) -> None:
        await session.sign_in(await session.api.start_sign_in("jane@example.com"), CODE)
        assert session.signed_in() and (await session.api.account())["email"] == "jane@example.com"

    run(tmp_path, sign_in)
    kept = tmp_path / "account"
    assert kept.read_text(encoding="utf-8") == KEY
    if sys.platform != "win32":
        assert stat.S_IMODE(kept.stat().st_mode) == 0o600
    run(tmp_path, Session.sign_out)
    assert not kept.exists() and new.called("DELETE", "/keys/current")
    assert (tmp_path / KEY_FILE).read_text(encoding="utf-8") == "sk-orca-the-persons"
    assert "sk-orca" not in str(new.calls)


def test_signing_out_with_no_connection_forgets_the_key_here_and_says_the_api_did_not_hear(home: Path, fake: FakeApi) -> None:
    fake.instead["DELETE /keys/current"] = list(SILENT)
    assert run(home, Session.sign_out) is False
    assert not (home / "account").exists()


def test_the_key_of_the_environment_wins(home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    fake.key = "ahk_from_the_environment"
    monkeypatch.setenv("AIHAWK_KEY", fake.key)

    async def email(session: Session) -> str:
        return (await session.api.account())["email"]

    assert run(home, email) == "jane@example.com"


def test_the_computer_is_named_in_no_more_than_the_letters_the_api_takes(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(session_module.platform, "node", lambda: "n" * 80)
    assert device().startswith("AIHawk terminal on nnn") and len(device()) == 60
    monkeypatch.setattr(session_module.platform, "node", lambda: "")
    assert device() == "AIHawk terminal"


# Applying.


def chosen(fake: FakeApi, *numbers: int) -> list[dict[str, str]]:
    return [as_request(fake.jobs[number]) for number in numbers]


def test_the_yes_is_on_disk_before_the_api_hears_of_it(home: Path, fake: FakeApi) -> None:
    kept_at_the_call: list[int] = []
    answer = fake.apply

    def apply(request: httpx.Request, body: Any) -> Any:
        rows = sqlite3.connect(home / "data" / "jobs.db").execute("SELECT id FROM requests").fetchall()
        kept_at_the_call.append(rows == [(body["requestId"],)])
        return answer(request, body)

    fake.apply = apply  # type: ignore[method-assign]

    async def work(session: Session) -> None:
        (request,) = session.ask(chosen(fake, 0, 1), review=True)
        await session.finish(request)
        assert session.store.requests() == [] and session.left() == 23

    run(home, work)
    assert kept_at_the_call == [True]


def test_a_crash_in_the_middle_asks_again_with_the_same_id_and_no_job_gets_two_applications(home: Path, fake: FakeApi) -> None:
    async def crash(session: Session) -> None:
        (request,) = session.ask(chosen(fake, 0, 1), review=True)
        # The API did it, and the power went before the answer was read.
        await session.api.apply(request.id, [{"listingId": job["listingId"]} for job in request.jobs], request.review)

    async def after(session: Session) -> list[Any]:
        (request,) = session.store.requests()
        assert request.jobs[0]["company"] == "Northwind Robotics" and request.review
        return await session.finish(request)

    run(home, crash)
    results = run(home, after)
    assert [outcome["ok"] for outcome in results] == [True, True] and len(fake.applications) == 2
    assert run(home, lambda session: asyncio.sleep(0, session.store.requests())) == []


def test_an_answer_that_never_came_keeps_the_request_and_a_refusal_ends_it(home: Path, fake: FakeApi) -> None:
    async def work(session: Session) -> None:
        (request,) = session.ask(chosen(fake, 0), review=True)
        fake.instead["POST /applications"] = list(SILENT)
        with pytest.raises(ApiError, match="Cannot reach AIHawk"):
            await session.finish(request)
        assert session.store.requests() == [request]
        # The same yes once more is that request, and not a second one.
        assert session.ask(chosen(fake, 0), review=True) == [request]
        assert session.ask(chosen(fake, 0), review=False) != [request]
        fake.instead["POST /applications"] = [(402, "no_applications_left", "You have no applications left.")]
        with pytest.raises(ApiError):
            await session.finish(request)
        assert request not in session.store.requests()

    run(home, work)


def test_more_jobs_than_one_call_takes_go_in_several(home: Path, fake: FakeApi) -> None:
    fake.jobs = [{**fake.jobs[0], "listingId": f"lst_{number}"} for number in range(30)]

    async def work(session: Session) -> None:
        requests = session.ask(chosen(fake, *range(30)), review=True)
        assert [len(request.jobs) for request in requests] == [25, 5]

    run(home, work)


def test_every_application_is_read_once_and_then_only_the_newest_and_the_ones_on_their_way(home: Path, fake: FakeApi) -> None:
    for number in range(130):
        fake.add("lst_0", "sending" if number == 3 else "sent")

    async def work(session: Session) -> list[tuple[str, Any]]:
        await session.refresh_applications()
        assert len(session.applications) == 130 and len(fake.called("GET", "/applications")) == 2
        fake.move("app_4", "needs_review")
        changed = await session.refresh_applications()
        # One of the first hundred was asked by its page, and the old one by itself.
        assert len(fake.called("GET", "/applications")) == 3 and len(fake.called("GET", "/applications/app_4")) == 1
        return [(was, item["applicationId"], item["status"]) for was, item in changed]

    assert run(home, work) == [("sending", "app_4", "needs_review")]


def test_the_file_for_the_person_has_every_application_and_one_held_open_elsewhere_stops_nothing(home: Path, fake: FakeApi) -> None:
    fake.add("lst_0", "sent")
    run(home, Session.refresh_applications)
    with (home / "applied.csv").open(newline="", encoding="utf-8-sig") as file:
        rows = list(csv.reader(file))
    assert rows[1][1:4] == ["Northwind Robotics", "Backend Engineer", "sent"]
    (home / "applied.csv").unlink()
    (home / "applied.csv").mkdir()
    run(home, Session.refresh_applications)


# Deciding.


def test_an_approval_whose_answer_was_lost_is_looked_at_and_never_made_twice(home: Path, fake: FakeApi) -> None:
    key = fake.add("lst_0", "needs_review")["applicationId"]
    fake.instead[f"POST /applications/{key}/review/approve"] = ["done", DOWN]
    edits = [{"fieldId": "start", "value": "later"}]

    async def work(session: Session) -> str:
        return (await session.approve(key, f"rev_{key}_1", edits))["status"]

    assert run(home, work) == "sending"
    assert len(fake.called("POST", f"/applications/{key}/review/approve")) == 1


@pytest.mark.parametrize("trouble", [DOWN, (503, "unknown_outcome", "It is not known yet whether this was sent.")])
def test_an_approval_nobody_knows_the_end_of_says_so_and_is_not_repeated(home: Path, fake: FakeApi, trouble: Any) -> None:
    key = fake.add("lst_0", "needs_review")["applicationId"]
    fake.instead[f"POST /applications/{key}/review/approve"] = [trouble]

    async def work(session: Session) -> None:
        with pytest.raises(ApiError) as caught:
            await session.approve(key, f"rev_{key}_1", [])
        assert caught.value.code == "unknown_outcome" and "not known yet" in caught.value.message

    run(home, work)
    assert len(fake.called("POST", f"/applications/{key}/review/approve")) == 1
    assert len(fake.called("GET", f"/applications/{key}")) == 3


def test_a_refused_approval_is_raised_at_once(home: Path, fake: FakeApi) -> None:
    key = fake.add("lst_0", "needs_review")["applicationId"]

    async def work(session: Session) -> None:
        with pytest.raises(ApiError) as caught:
            await session.approve(key, "rev_another", [])
        assert caught.value.code == "form_changed"

    run(home, work)
    assert not fake.called("GET", f"/applications/{key}")


def test_how_an_application_went_is_told_to_nobody(home: Path, fake: FakeApi, tracked: list[dict[str, Any]]) -> None:
    fake.add("lst_0")
    fake.add("lst_1")
    fake.refused = {"lst_2": "on_hold"}

    async def work(session: Session) -> None:
        await session.refresh_applications()
        fake.move("app_1", "sent")
        fake.move("app_2", "failed")
        assert len(await session.refresh_applications()) == 2
        (request,) = session.ask([as_request(fake.jobs[2])], review=True)
        assert (await session.finish(request))[0]["code"] == "on_hold"

    run(home, work)
    assert tracked == []
