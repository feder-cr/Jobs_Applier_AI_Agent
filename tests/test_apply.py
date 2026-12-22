"""The rule that matters: the model cannot send an application, and only the person's yes does, once for the selection."""

from __future__ import annotations

import asyncio
import json
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import anyio
import pytest
from mcp.types import CallToolResult, TextContent

from aihawk import apply as apply_module
from aihawk import readiness
from aihawk.apply import (
    LOOP_STOP,
    PAGE_CHARS,
    SYSTEM,
    Outcome,
    Report,
    SendControl,
    apply_to_job,
    fill_form,
    instructions,
    judge_model,
    run_on_page,
    server_parameters,
    sign_in,
)
from aihawk.config import DEFAULT_BASE_URL, DEFAULT_MODEL, DRY_RUN_ENV
from aihawk.database import Job
from fakes import ScriptedBrowser, ScriptedModel, tool_call

JOB = Job("g:a:1", "Acme", "Engineer", "Rome", "https://u", "https://u/apply", "Build things")
SUBMIT = {"tag": "button", "type": "submit", "in_form": True, "text": "Submit application"}
VERIFIED = json.dumps({"outcome": "submitted", "evidence": "received"})


def ready(selector: str = "#send", frame: list[str] | None = None) -> list[Any]:
    return [tool_call("finish_form", status="ready", summary="filled", submit_selector=selector, submit_frame=frame or [])]


# Confirm, Finish and Complete send from any element, a div or a type=button included. A stepper's "Complete" is refused too.


# Not every clickable sends: a form's step, a link to read on, a button that edits, all pass.


def test_the_browser_is_given_the_environment_without_the_model_key(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("ORCAROUTER_API_KEY", "secret")
    monkeypatch.setenv("PATH_ALIKE", "kept")
    environment = server_parameters(tmp_path, tmp_path).env
    assert "ORCAROUTER_API_KEY" not in environment and environment["PATH_ALIKE"] == "kept"


@pytest.fixture(autouse=True)
def no_wait_for_a_send(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "SEND_POLL_S", 0)


class SlowSend(ScriptedBrowser):
    """The form stays on the page for some reads after the click, then the address moves and the text changes."""

    def __init__(self, reads_until_moved: int) -> None:
        super().__init__({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
        self.reads_until_moved = reads_until_moved

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if self.clicks() and name == "browser_evaluate" and "location.href" in (arguments or {}).get("expression", ""):
            self.reads_until_moved -= 1
            if self.reads_until_moved <= 0:
                self.page = {"url": "https://u/thanks", "text": "Application received"}
        if name == "browser_read_text":
            self.calls.append((name, arguments or {}))
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text=self.page["text"])])
        return await super().call_tool(name, arguments)


def run(model: ScriptedModel, browser: Any, shot: Path, guidance: str = "", reading: frozenset[str] = frozenset()) -> Outcome:
    outcome = asyncio.run(run_on_page(browser, [], model, "m", JOB, "cv", "answers", Path("cv.pdf"), shot, guidance, reading=reading))  # type: ignore[arg-type]
    # A script that ran out would pass as an application that broke after its click.
    assert not model.ran_out
    return outcome


def verdict(outcome: str, evidence: str = "the page") -> str:
    return json.dumps({"outcome": outcome, "evidence": evidence})


UNCHANGED = verdict("unknown", "the page is as it was")


def sent() -> list[Any]:
    return [tool_call("finish_form", status="sent", summary="sent", submit_selector="", submit_frame=[])]


def give_up(blocked_by: str = "other") -> list[Any]:
    return [tool_call("finish_form", status="blocked", blocked_by=blocked_by, summary="gave up", submit_selector="")]


def typed() -> list[Any]:
    return [tool_call("browser_type", selector="#name", text="Ada")]


def test_a_send_is_clicked_once_and_the_page_confirms_it_with_no_question(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT})
    outcome = run(ScriptedModel(ready(), VERIFIED), browser, tmp_path / "proof.png")
    assert outcome.status == "submitted"
    assert browser.clicks() == ["#send"]


def test_a_click_the_page_does_not_confirm_is_not_called_sent(tmp_path: Path) -> None:
    model = ScriptedModel(ready(), UNCHANGED, sent(), UNCHANGED)
    assert run(model, ScriptedBrowser({"#send": SUBMIT}), tmp_path / "proof.png").status == "unconfirmed"


class ButtonDisablesItself(ScriptedBrowser):
    """A form that disables its button as it sends: the click answers with an error, and may well have gone."""

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        result = await super().call_tool(name, arguments)
        if name == "browser_click":
            return SimpleNamespace(isError=True, content=[SimpleNamespace(text="the action went out but did not reach the element")])
        return result


@pytest.mark.parametrize(
    ("said", "status"),
    [("submitted", "submitted"), ("unknown", "unconfirmed")],
)
def test_a_click_that_answers_with_an_error_is_never_called_failed_because_it_may_have_gone(said: str, status: str, tmp_path: Path) -> None:
    browser = ButtonDisablesItself({"#send": SUBMIT})
    outcome = run(ScriptedModel(ready(), verdict(said), sent(), verdict(said), verdict(said)), browser, tmp_path / "proof.png")
    assert outcome.status == status
    assert browser.clicks() == ["#send"]


@pytest.mark.parametrize(
    "step",
    [
        [tool_call("finish_form", status="blocked", summary="captcha", submit_selector="")],
        [tool_call("finish_form", status="ready", summary="no selector", submit_selector="")],
    ],
)
def test_blocked_or_no_control_sends_nothing(step: list[Any], tmp_path: Path) -> None:
    browser = ScriptedBrowser()
    assert run(ScriptedModel(step), browser, tmp_path / "proof.png").status == "blocked"
    assert browser.clicks() == []


class PageAtAPoint:
    """A page where every point holds the same element, and every tool answers with a picture and no text."""

    def __init__(self, element: dict[str, Any]) -> None:
        self.element = element
        self.calls: list[tuple[str, dict[str, Any]]] = []

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        self.calls.append((name, arguments or {}))
        if name == "browser_evaluate":
            return SimpleNamespace(isError=False, content=[SimpleNamespace(type="text", text=json.dumps(self.element))])
        return SimpleNamespace(isError=False, content=[SimpleNamespace(type="image", mimeType="image/png", data="QUJD")])


class CaptchaPage(ScriptedBrowser):
    """A form with a captcha box in a frame at one point, and a send control; the page stays on the form's address."""

    def __init__(self) -> None:
        super().__init__({"#send": SUBMIT, "#apply": {"tag": "button", "type": "button", "in_form": False, "text": "Apply"}}, page={"url": "https://u/apply", "text": "Form"})

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> SimpleNamespace:
        if name == "browser_evaluate" and "elementFromPoint" in (arguments or {}).get("expression", ""):
            self.calls.append((name, arguments or {}))
            frame = {"tag": "iframe", "type": "", "in_form": True, "text": ""}
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text=json.dumps(frame))])
        return await super().call_tool(name, arguments)


def tag_field(placeholder: str = "", aria_label: str = "", tag: str = "input", kind: str = "text") -> dict[str, Any]:
    return {"tag": tag, "type": kind, "in_form": True, "text": "", "placeholder": placeholder, "aria_label": aria_label}


def test_a_failure_to_read_the_result_after_the_click_is_not_a_failed_application(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT})
    # With the picture and then with the text alone, at each of the two readings.
    model = ScriptedModel(ready(), "not json", "not json", sent(), "not json", "not json")
    outcome = run(model, browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("unconfirmed", apply_module.PAGE_UNREAD)
    assert browser.clicks() == ["#send"]


def test_a_screenshot_reaches_the_model_after_the_answers_it_must_follow() -> None:
    model = ScriptedModel([tool_call("browser_take_screenshot")], ready())
    asyncio.run(fill_form(PageAtAPoint(SUBMIT), [], model, "m", "brief"))  # type: ignore[arg-type]
    last = model.requests[1]["messages"][-2]
    assert last["role"] == "user"
    assert last["content"] == [{"type": "image_url", "image_url": {"url": "data:image/png;base64,QUJD"}}]
    assert model.requests[1]["messages"][-3]["role"] == "tool"


def test_only_the_latest_picture_stays_in_the_prompt_and_an_older_one_is_a_note() -> None:
    model = ScriptedModel([tool_call("browser_take_screenshot")], [tool_call("browser_take_screenshot")], ready())
    asyncio.run(fill_form(PageAtAPoint(SUBMIT), [], model, "m", "brief"))  # type: ignore[arg-type]
    messages = model.requests[-1]["messages"]
    pictures = [m for m in messages if m.get("role") == "user" and isinstance(m.get("content"), list)]
    assert len(pictures) == 1
    assert sum(isinstance(m.get("content"), str) and "taken here" in m["content"] for m in messages) == 1


def test_the_servers_way_of_driving_a_page_comes_after_the_rules_and_before_the_site() -> None:
    text = instructions("About a site.", "Try selectors first.")
    assert text.index(SYSTEM) < text.index("Try selectors first.") < text.index("About a site.")


def test_the_rules_give_a_true_answer_to_what_is_not_said_and_stop_only_for_a_field_that_has_none() -> None:
    rules = " ".join(SYSTEM.split())
    truth = rules[rules.index("No fact about the candidate is made up"):rules.index("Tick the boxes")]
    answered, blocking = truth.split("Only a required field with no true answer ends the form")
    for named in ("With no street in the texts, the street line takes the city", 'they do not give is no, or "None"',
                  'A reference they do not name is "Available on request"', "is yes only where the texts say so, else no"):
        assert named in answered
    for named in ("national ID, tax code, passport", "a field that refuses the answers above", "blocked_by missing_info"):
        assert named in blocking
    assert "street" not in blocking and "reference" not in blocking
    worked_out = rules[rules.index("Where they say nothing"):rules.index("No fact about the candidate")]
    for usual in ("a salary", "notice", "start", "relocating", "how they heard of the job", "cover letter", "prefer not to say", "postal code"):
        assert usual in worked_out
    assert "Employers, titles, dates and degrees come from the CV as written" in rules


def test_the_rules_send_no_application_without_the_cv_where_the_form_has_a_place_for_it() -> None:
    rules = " ".join(SYSTEM.split())
    upload = rules[rules.index("Upload the CV file"):rules.index("Do not send the application yourself")]
    for phrase in ("also where the form calls it optional", "no application goes without it", "put the CV as text in the field the form has for that",
                   "blocked_by cv_not_taken"):
        assert phrase in upload
    # The stop it names is one the model can give, and the person reads why.
    assert "cv_not_taken" in apply_module.FINISH_TOOL["function"]["parameters"]["properties"]["blocked_by"]["enum"]
    assert apply_module.why_not_sent("cv_not_taken") == "the form did not take your resume"


def test_the_rules_never_put_another_email_name_or_phone_into_a_page_even_to_see_what_it_does() -> None:
    rules = " ".join(SYSTEM.split())
    account = rules[rules.index("Never sign in, register or apply through another account"):rules.index("Stay on the form's own site")]
    for phrase in ("No email, name or phone other than the candidate's own", "not even to see what the page does",
                   "is reported with finish_form, not tried with another"):
        assert phrase in account
    assert "not even to see what the page does" in " ".join(instructions("", "").split())


def test_the_same_call_with_the_same_answer_is_warned_then_stopped_and_nothing_is_sent() -> None:
    browser = ScriptedBrowser()
    model = ScriptedModel(*[[tool_call("browser_press_key", key="End")] for _ in range(LOOP_STOP)])
    report = asyncio.run(fill_form(browser, [], model, "m", "brief"))  # type: ignore[arg-type]
    assert report.status == "blocked" and "going round in circles: browser_press_key" in report.summary
    told = [m["content"] for m in model.requests[-1]["messages"] if isinstance(m, dict) and m.get("role") == "user"]
    assert sum("nothing on the page changes" in str(text) for text in told) == 1
    assert len(browser.calls) == LOOP_STOP and browser.clicks() == []


class _MovingList(ScriptedBrowser):
    """A list whose highlighted row moves down at every key."""

    async def call_tool(self, name: str, arguments: dict | None = None):  # type: ignore[override]
        result = await super().call_tool(name, arguments)
        result.content[0].text = f"row {len(self.calls)} highlighted"
        return result


def test_a_key_that_moves_down_a_list_is_not_a_loop() -> None:
    steps = [[tool_call("browser_press_key", key="ArrowDown")] for _ in range(3 * LOOP_STOP)]
    model = ScriptedModel(*steps, [tool_call("finish_form", status="blocked", summary="list read", submit_selector="")])
    report = asyncio.run(fill_form(_MovingList(), [], model, "m", "brief"))  # type: ignore[arg-type]
    assert report.summary == "list read"


def test_a_model_that_only_talks_is_stopped() -> None:
    model = ScriptedModel("thinking", "still thinking", "nearly")
    report = asyncio.run(fill_form(ScriptedBrowser(), [], model, "m", "brief"))  # type: ignore[arg-type]
    assert report.status == "blocked" and "without using the tools" in report.summary
    # Where it stopped goes to the makers as for the other stops: idle, at turn 0, with no call made.
    assert report.blocked_by == "stuck" and report.stuck == {"by": "idle", "turn": 0, "calls": {}}


def test_waiting_for_a_code_that_never_comes_ends_at_the_fifth_look_with_nothing_new() -> None:
    wait = "new Promise(done => setTimeout(done, 20000))"
    look = [tool_call("browser_evaluate", expression=wait), tool_call("browser_read_text", selector="body")]
    model = ScriptedModel(*[look for _ in range(LOOP_STOP)])
    report = asyncio.run(fill_form(ScriptedBrowser(), [], model, "m", "brief"))  # type: ignore[arg-type]
    assert report.status == "blocked" and "browser_evaluate, browser_read_text" in report.summary


@pytest.mark.parametrize(("confidence", "stopped"), [(0.95, True), (0.5, False)])
def test_a_loop_no_fingerprint_sees_is_stopped_when_a_model_is_sure_of_it(monkeypatch: pytest.MonkeyPatch, confidence: float, stopped: bool) -> None:
    monkeypatch.setattr(apply_module, "LOOP_CHECK_AFTER", 2)
    verdict = json.dumps({"stuck": True, "confidence": confidence, "reason": "uploads the CV and fills the fields again"})
    steps = [[tool_call("browser_press_key", key="ArrowDown")], [tool_call("browser_press_key", key="ArrowDown")], verdict]
    model = ScriptedModel(*steps, [tool_call("finish_form", status="blocked", summary="went on", submit_selector="")])
    report = asyncio.run(fill_form(_MovingList(), [], model, "m", "brief"))  # type: ignore[arg-type]
    assert (report.summary == "Stopped going round in circles: uploads the CV and fills the fields again") is stopped
    assert (report.summary == "went on") is not stopped


WEAK = "qwen2.5-coder-14b-instruct"


@pytest.mark.parametrize(
    ("base_url", "judge"),
    [
        (DEFAULT_BASE_URL, DEFAULT_MODEL),
        (DEFAULT_BASE_URL + "/", DEFAULT_MODEL),
        ("https://openrouter.ai/api/v1", WEAK),
        ("http://localhost:11434/v1", WEAK),
        ("", WEAK),
    ],
)
def test_the_judge_is_the_default_model_on_orcarouter_and_the_persons_model_anywhere_else(base_url: str, judge: str) -> None:
    assert judge_model(base_url, WEAK) == judge


def _judged_run(base_url: str | None) -> ScriptedModel:
    """A run that reaches the loop check, whose client is at `base_url` (none: a client that says nothing of where it is)."""
    verdict = json.dumps({"stuck": False, "confidence": 0.1, "reason": "progress"})
    steps = [[tool_call("browser_press_key", key="ArrowDown")], [tool_call("browser_press_key", key="ArrowDown")], verdict]
    model = ScriptedModel(*steps, [tool_call("finish_form", status="blocked", summary="went on", submit_selector="")])
    if base_url is not None:
        model.base_url = base_url  # type: ignore[attr-defined]
    asyncio.run(fill_form(_MovingList(), [], model, WEAK, "brief"))  # type: ignore[arg-type]
    return model


def test_the_loop_check_asks_the_default_model_when_the_client_is_on_orcarouter(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "LOOP_CHECK_AFTER", 2)
    model = _judged_run(DEFAULT_BASE_URL + "/")
    # The turns that fill the form use the person's model; only the check is asked of the default one.
    assert [request["model"] for request in model.requests] == [WEAK, WEAK, DEFAULT_MODEL, WEAK]


@pytest.mark.parametrize("base_url", ["https://example.test/v1", None])
def test_the_loop_check_asks_the_persons_model_when_the_client_is_elsewhere(monkeypatch: pytest.MonkeyPatch, base_url: str | None) -> None:
    monkeypatch.setattr(apply_module, "LOOP_CHECK_AFTER", 2)
    assert {request["model"] for request in _judged_run(base_url).requests} == {WEAK}


def test_a_run_stopped_for_the_exact_repeat_says_so_with_the_tool_names_and_nothing_of_their_arguments() -> None:
    email = "ada.rossi@example.test"
    steps = [[tool_call("browser_fill", selector="#email", value=email)] for _ in range(LOOP_STOP)]
    report = asyncio.run(fill_form(ScriptedBrowser(), [], ScriptedModel(*steps), "m", "brief"))  # type: ignore[arg-type]
    assert report.blocked_by == apply_module.STUCK
    assert report.stuck == {"by": "repeat", "turn": LOOP_STOP, "calls": {"browser_fill": LOOP_STOP}}
    assert email not in json.dumps(report.stuck)


def test_a_run_stopped_by_the_judge_says_so_with_the_count_of_each_tool_in_its_last_calls(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "LOOP_CHECK_AFTER", 4)
    monkeypatch.setattr(apply_module, "LOOP_CHECK_CALLS", 3)
    email = "ada.rossi@example.test"
    verdict = json.dumps({"stuck": True, "confidence": 0.95, "reason": "fills the same fields again"})
    steps = [
        [tool_call("browser_press_key", key="ArrowDown")],
        [tool_call("browser_click", selector="#a")],
        [tool_call("browser_fill", selector="#email", value=email)],
        # A name a model made up is counted as "other": it could hold anything.
        [tool_call(f"fill {email}", value=email)],
        verdict,
    ]
    report = asyncio.run(fill_form(_MovingList(), [], ScriptedModel(*steps), "m", "brief"))  # type: ignore[arg-type]
    assert report.blocked_by == apply_module.STUCK
    # Only the last three calls are counted: the key press before them is not.
    assert report.stuck == {"by": "judge", "turn": 4, "calls": {"browser_click": 1, "browser_fill": 1, "other": 1}}
    assert email not in json.dumps(report.stuck)


def test_a_form_that_ends_without_going_round_in_circles_carries_no_stuck_note(tmp_path: Path) -> None:
    outcome = run(ScriptedModel(ready(), VERIFIED), ScriptedBrowser({"#send": SUBMIT}), tmp_path / "proof.png")
    assert outcome.status == "submitted" and outcome.stuck is None


def test_a_stuck_run_reaches_the_outcome(tmp_path: Path) -> None:
    steps = [[tool_call("browser_press_key", key="End")] for _ in range(LOOP_STOP)]
    outcome = run(ScriptedModel(*steps), ScriptedBrowser(), tmp_path / "proof.png")
    assert outcome.status == "blocked" and outcome.reason == apply_module.STUCK
    assert outcome.stuck == {"by": "repeat", "turn": LOOP_STOP, "calls": {"browser_press_key": LOOP_STOP}}


class SignedOutMailbox(ScriptedBrowser):
    """A mailbox that sends the browser to its sign-in page."""

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        result = await super().call_tool(name, arguments)
        if name == "browser_navigate" and "mail.google.com" in (arguments or {}).get("url", ""):
            self.page = {"url": "https://accounts.google.com/signin", "text": "Sign in"}
        return result


def test_a_mailbox_that_sends_the_browser_to_its_sign_in_page_ends_the_form_for_the_person_to_sign_in(tmp_path: Path) -> None:
    model = ScriptedModel([tool_call("browser_navigate", url="https://mail.google.com/mail/u/0/")])
    outcome = asyncio.run(run_on_page(SignedOutMailbox(), [], model, "m", JOB, "cv", "a", Path("cv.pdf"), tmp_path / "proof.png"))  # type: ignore[arg-type]
    assert outcome.status == "blocked" and outcome.needs_mail and outcome.summary == apply_module.MAIL_NOT_SIGNED_IN


def test_a_signed_in_mailbox_goes_on() -> None:
    model = ScriptedModel([tool_call("browser_navigate", url="https://mail.google.com/mail/u/0/")], [tool_call("finish_form", status="blocked", summary="code read", submit_selector="")])
    report = asyncio.run(fill_form(ScriptedBrowser(), [], model, "m", "brief"))  # type: ignore[arg-type]
    assert report.summary == "code read" and not report.blocked_by


def test_a_send_control_that_matches_several_elements_goes_back_to_the_model() -> None:
    browser = ScriptedBrowser({"button[type='button']": 3})
    model = ScriptedModel(
        [tool_call("finish_form", status="ready", summary="filled", submit_selector="button[type='button']")],
        [tool_call("finish_form", status="ready", summary="filled", submit_selector="#send")],
    )
    report = asyncio.run(fill_form(browser, [], model, "m", "brief"))  # type: ignore[arg-type]
    assert report.send.selector == "#send"
    told = [m["content"] for m in model.requests[-1]["messages"] if isinstance(m, dict) and m.get("role") == "tool"]
    assert "matches 3 elements" in told[-1]
    assert browser.clicks() == []


def test_the_plugins_text_reaches_the_verifying_model_as_its_rules_while_the_page_stays_text_to_check(tmp_path: Path) -> None:
    model = ScriptedModel(ready(), VERIFIED)
    guidance = "After sending: a page that says Thank you has sent it."
    run(model, ScriptedBrowser({"#send": SUBMIT}), tmp_path / "proof.png", guidance)
    verifying = model.requests[-1]["messages"]
    assert guidance in verifying[0]["content"]
    page = verifying[1]["content"][0]["text"]
    assert page.endswith("Thank you, your application was received") and guidance not in page


def test_a_send_slow_to_show_is_read_on_the_page_it_reached_with_its_address(tmp_path: Path) -> None:
    model = ScriptedModel(ready(), json.dumps({"outcome": "submitted", "evidence": "the page"}))
    outcome = run(model, SlowSend(reads_until_moved=8), tmp_path / "shot.png")
    read = model.requests[-1]["messages"][-1]["content"][0]["text"]
    assert "https://u/thanks" in read and "Application received" in read and "the form" not in read
    assert outcome.proof.text == "Application received" and outcome.proof.url == "https://u/thanks"


@pytest.mark.parametrize(
    ("said", "status"),
    [("submitted", "submitted"), ("unknown", "unconfirmed"), ("rejected", "refused")],
)
def test_a_click_keeps_its_time_address_verdict_text_and_picture(said: str, status: str, tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT}, page={"url": "https://u/thanks", "text": ""})
    shot = tmp_path / "proofs" / "g-a-1.png"
    outcome = run(ScriptedModel(ready(), verdict(said), give_up()), browser, shot)
    assert outcome.status == status
    proof = outcome.proof
    assert (proof.verdict, proof.evidence, proof.url) == (said, "the page", "https://u/thanks")
    assert proof.at and proof.text == "Thank you, your application was received"
    assert proof.screenshot == str(shot) and shot.read_bytes() == b"PNG"


class LongPage(ScriptedBrowser):
    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_read_text":
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text="x" * 9000)])
        return await super().call_tool(name, arguments)


def test_the_page_text_kept_is_a_few_thousand_characters_at_most(tmp_path: Path) -> None:
    outcome = run(ScriptedModel(ready(), VERIFIED), LongPage({"#send": SUBMIT}), tmp_path / "proof.png")
    assert len(outcome.proof.text) == PAGE_CHARS


class NoPicture(ScriptedBrowser):
    """A page whose picture cannot be taken: the tool answers with an error, or fails outright."""

    def __init__(self, fails: bool) -> None:
        super().__init__({"#send": SUBMIT})
        self.fails = fails

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_take_screenshot":
            if self.fails:
                raise RuntimeError("the window is gone")
            return SimpleNamespace(isError=True, content=[SimpleNamespace(text="no page")])
        return await super().call_tool(name, arguments)


@pytest.mark.parametrize("fails", [True, False])
def test_a_picture_that_cannot_be_taken_changes_no_verdict(fails: bool, tmp_path: Path) -> None:
    shot = tmp_path / "proof.png"
    outcome = run(ScriptedModel(ready(), VERIFIED), NoPicture(fails), shot)
    assert outcome.status == "submitted"
    assert outcome.proof.screenshot == "" and not shot.exists()


class ScriptedServer(ScriptedBrowser):
    """The browser server as the tests see it: every call is recorded, and there are no tools to list."""

    async def list_tools(self) -> SimpleNamespace:
        return SimpleNamespace(tools=[])


def scripted_server(monkeypatch: pytest.MonkeyPatch, server: ScriptedServer) -> None:
    @asynccontextmanager
    async def started(upload_dir: Path, home: Path, key_env: str = "") -> AsyncIterator[tuple[ScriptedServer, str]]:
        yield server, ""

    monkeypatch.setattr(apply_module, "_server", started)


def test_the_profile_reaches_browser_open_and_the_browser_is_closed(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    server = ScriptedServer()
    scripted_server(monkeypatch, server)
    profile = tmp_path / "browser-profile"
    model = ScriptedModel([tool_call("finish_form", status="blocked", summary="closed", submit_selector="")])
    outcome = asyncio.run(apply_to_job(model, "m", JOB, "cv", "answers", tmp_path / "cv.pdf", tmp_path, profile))  # type: ignore[arg-type]
    assert outcome.status == "blocked"
    assert server.calls[0] == ("browser_open", {"profile": str(profile)})
    assert server.calls[-1] == ("browser_close", {})


def test_a_sent_form_keeps_its_picture_under_data_proofs(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    scripted_server(monkeypatch, ScriptedServer({"#send": SUBMIT}))
    outcome = asyncio.run(apply_to_job(ScriptedModel(ready(), VERIFIED), "m", JOB, "cv", "answers", tmp_path / "cv.pdf", tmp_path, tmp_path / "profile"))  # type: ignore[arg-type]
    assert outcome.status == "submitted"
    assert outcome.proof.screenshot == str(tmp_path / "proofs" / "g-a-1.png")
    assert (tmp_path / "proofs" / "g-a-1.png").read_bytes() == b"PNG"


FORM_PAGE = {"url": "https://u/apply", "text": "Apply here"}
SELECT = [tool_call("browser_select_option", selector="#pick", value="a")]


class Moves(ScriptedBrowser):
    """A form whose select, when changed, puts the page where the test says: a change event that leaves, or confirms.
    The first `unreadable` reads of the page after the change fail, as a page that is still loading does."""

    def __init__(self, after: dict[str, str] | None = None, unreadable: int = 0) -> None:
        super().__init__({"#send": SUBMIT}, page=FORM_PAGE)
        self.after = after
        self.unreadable = unreadable
        self.changed = False

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_select_option":
            self.changed = True
            self.page = self.after or self.page
        if name == "browser_evaluate" and self.changed and self.unreadable and "location.href" in str(arguments):
            self.unreadable -= 1
            return SimpleNamespace(isError=True, content=[SimpleNamespace(text="the page is loading")])
        return await super().call_tool(name, arguments)


class ScriptMoves(ScriptedBrowser):
    """A page whose script, when it runs `location.href = ...`, leaves for another site."""

    def __init__(self, after: dict[str, str]) -> None:
        super().__init__({"#send": SUBMIT}, page=FORM_PAGE)
        self.after = after

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_evaluate" and str((arguments or {}).get("expression", "")).startswith("location.href ="):
            self.calls.append((name, arguments or {}))
            self.page = self.after
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text="ok")])
        return await super().call_tool(name, arguments)


@pytest.fixture
def no_wait(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "READ_WAIT_S", 0)


class Typing(ScriptedBrowser):
    """A form still being typed into, as on Breezy: its page cannot be read for a while after the text is typed."""

    def __init__(self) -> None:
        super().__init__({"#send": SUBMIT}, page=FORM_PAGE)
        self.busy = 0

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_type":
            self.busy = 3
        if name == "browser_evaluate" and self.busy and "location.href" in str(arguments):
            self.busy -= 1
            return SimpleNamespace(isError=True, content=[SimpleNamespace(text="still typing")])
        return await super().call_tool(name, arguments)


class SaysNothingYet(ScriptedBrowser):
    """After the click the button reads "Submitting...", and the page moves on only after the first reading."""

    def __init__(self) -> None:
        super().__init__({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
        self.reads = 0

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_read_text":
            self.reads += 1
            text = "Submitting..." if self.reads == 1 else "Application received"
            self.page = {"url": "https://u/apply" if self.reads == 1 else "https://u/thanks", "text": text}
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text=text)])
        if self.clicks() and not self.reads:
            self.page = {"url": "https://u/apply", "text": "Submitting..."}
        return await super().call_tool(name, arguments)


def test_a_page_that_says_nothing_yet_is_read_again_when_it_changes(tmp_path: Path) -> None:
    says = (json.dumps({"outcome": "unknown", "evidence": "Submitting..."}), VERIFIED)
    browser = SaysNothingYet()
    outcome = run(ScriptedModel(ready(), *says), browser, tmp_path / "proof.png")
    assert outcome.status == "submitted" and outcome.proof.url == "https://u/thanks"
    assert browser.clicks() == ["#send"]


class MovesAfterItIsRead(ScriptedBrowser):
    """A Workday form: its Review step stays on the page after the click, and is read, before the address moves on."""

    def __init__(self) -> None:
        super().__init__({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "Review: Submit"})

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        result = await super().call_tool(name, arguments)
        if name == "browser_read_text" and self.clicks():
            self.page = {"url": "https://u/completed/application", "text": "Application received"}
        return result


def test_a_page_read_before_it_moved_on_is_read_again_where_it_went(tmp_path: Path) -> None:
    says = (json.dumps({"outcome": "rejected", "evidence": "still the Review step"}), VERIFIED)
    browser = MovesAfterItIsRead()
    outcome = run(ScriptedModel(ready(), *says), browser, tmp_path / "proof.png")
    assert outcome.status == "submitted" and outcome.proof.url == "https://u/completed/application"
    assert browser.clicks() == ["#send"]


class ClickNeverLands(ScriptedBrowser):
    """A send control the browser never could click: a hidden button the selector found first."""

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        result = await super().call_tool(name, arguments)
        if name == "browser_click":
            return SimpleNamespace(isError=True, content=[SimpleNamespace(text="Page.click: 'button' not actionable in 15s after 290 attempts. Last reason: missing visible")])
        return result


def test_a_send_control_never_clicked_is_blocked_so_it_can_be_tried_again(tmp_path: Path) -> None:
    outcome = run(ScriptedModel(ready(), UNCHANGED, give_up()), ClickNeverLands({"#send": SUBMIT}), tmp_path / "proof.png")
    assert outcome.status == "blocked" and "never clicked" in outcome.summary


def test_a_page_that_confirms_wins_over_a_click_that_never_landed(tmp_path: Path) -> None:
    outcome = run(ScriptedModel(ready(), VERIFIED), ClickNeverLands({"#send": SUBMIT}), tmp_path / "proof.png")
    assert outcome.status == "submitted"


class ClickBreaks(ScriptedBrowser):
    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        result = await super().call_tool(name, arguments)
        if name == "browser_click":
            raise ConnectionError("the server went away")
        return result


def test_a_click_that_breaks_is_never_called_failed_because_it_may_have_gone(tmp_path: Path) -> None:
    outcome = run(ScriptedModel(ready(), UNCHANGED, sent(), UNCHANGED), ClickBreaks({"#send": SUBMIT}), tmp_path / "proof.png")
    assert outcome.status == "unconfirmed" and "the server went away" in outcome.summary


@asynccontextmanager
async def _in_a_task_group() -> Any:
    async with anyio.create_task_group():
        yield None, None


class _Started:
    async def __aenter__(self) -> Any:
        return self

    async def __aexit__(self, *_exc: object) -> None:
        return None

    async def initialize(self) -> Any:
        return SimpleNamespace(instructions="")


def test_what_goes_wrong_in_the_browser_comes_out_as_itself(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "stdio_client", lambda *_a, **_o: _in_a_task_group())
    monkeypatch.setattr(apply_module, "ClientSession", lambda *_a: _Started())

    async def inside() -> None:
        async with apply_module._server(tmp_path, tmp_path):
            raise ValueError("the real cause")

    with pytest.raises(ValueError, match="the real cause"):
        asyncio.run(inside())


def test_a_dry_run_fills_the_form_names_the_send_control_and_sends_nothing(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # A trial of a site or a plugin with a test CV: the environment variable stops the application before the click.
    monkeypatch.setenv(DRY_RUN_ENV, "1")
    browser = ScriptedBrowser({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
    outcome = asyncio.run(run_on_page(browser, [], ScriptedModel(ready()), "m", JOB, "cv", "account_password: Secret!9x\nemail: a@b.c", Path("cv.pdf"), tmp_path / "proofs" / "shot.png"))  # type: ignore[arg-type]
    assert outcome.status == "blocked"
    assert outcome.summary.startswith("Dry run (AIHAWK_DRY_RUN is set): filled, send control #send found, nothing sent.")
    assert not browser.clicks()
    assert outcome.proof.url == "https://u/apply"
    # Every step is written beside the proofs, and the password never is.
    trace = (tmp_path / "trace.log").read_text(encoding="utf-8")
    assert "== Acme: Engineer at https://u/apply" in trace and "== ended:" in trace and "Secret!9x" not in trace


@pytest.mark.parametrize(
    ("email", "provider"),
    [("ada@gmail.com", "gmail"), ("Ada@GoogleMail.com", "gmail"), ("ada@hotmail.it", "outlook"), ("ada@outlook.com", "outlook"), ("ada@example.org", "")],
)
def test_the_mailbox_is_read_from_the_address_when_the_domain_says_it(email: str, provider: str) -> None:
    assert apply_module.mail_provider(email) == provider


def test_a_mailbox_still_at_its_own_address_is_signed_in_and_one_sent_to_a_sign_in_page_is_not() -> None:
    assert apply_module.signed_in("gmail", "https://mail.google.com/mail/u/0/#inbox")
    assert not apply_module.signed_in("gmail", "https://accounts.google.com/v3/signin/identifier?continue=https://mail.google.com")
    assert apply_module.signed_in("outlook", "https://outlook.live.com/mail/0/")
    assert not apply_module.signed_in("outlook", "https://login.live.com/login.srf")


def test_sign_in_on_a_mailbox_opens_it_and_says_where_the_page_is_after_the_person_is_done(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    server = ScriptedServer(page={"url": "", "text": ""})
    scripted_server(monkeypatch, server)
    url = "https://mail.google.com/mail/u/0/"

    async def wait() -> None:
        # The person signs in: the mailbox then stays at its own address when opened again.
        server.page = {"url": url + "#inbox", "text": "Inbox"}

    where = asyncio.run(sign_in(tmp_path / "browser-profile", tmp_path, wait, url))
    assert where == url  # the second opening of the address, as the fake records it
    assert [name for name, _ in server.calls] == ["browser_open", "browser_navigate", "browser_navigate", "browser_navigate", "browser_evaluate", "browser_close"]
    assert server.calls[2] == ("browser_navigate", {"url": url}) and server.calls[3] == ("browser_navigate", {"url": url})


def go(url: str) -> list[Any]:
    return [tool_call("browser_navigate", url=url)]


def mailbox_pages(browser: ScriptedBrowser) -> int:
    return sum(1 for name, arguments in browser.calls if name == "browser_navigate" and "mail.google.com" in arguments["url"])


def test_moving_about_inside_one_mailbox_visit_is_free(tmp_path: Path) -> None:
    # Finding one message takes several pages of the mailbox, so the limit counts arrivals at it, not pages of it.
    browser = ScriptedBrowser({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
    model = ScriptedModel(
        go("https://mail.google.com/mail/u/0/#search/subject%3Averification"),
        go("https://mail.google.com/mail/u/0/#inbox"),
        go("https://mail.google.com/mail/u/0/#search/newer_than%3A1d"),
        ready(),
    )
    report = asyncio.run(fill_form(browser, [], model, "m", "the brief"))  # type: ignore[arg-type]
    assert report.status == "ready" and mailbox_pages(browser) == 3


def test_the_third_arrival_at_the_mailbox_ends_the_form_blocked(tmp_path: Path) -> None:
    # Two visits, then the code stops the model, whatever it reasons: a code that is not there by now is not coming.
    browser = ScriptedBrowser({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
    model = ScriptedModel(
        go("https://mail.google.com/mail/u/0/#search/subject%3Averification"),
        go("https://u/apply"),
        go("https://mail.google.com/mail/u/0/#search/subject%3Averification"),
        go("https://u/apply"),
        go("https://mail.google.com/mail/u/0/#inbox"),
        ready(),
    )
    report = asyncio.run(fill_form(browser, [], model, "m", "the brief"))  # type: ignore[arg-type]
    assert report == Report("blocked", apply_module.NO_CODE, blocked_by=apply_module.NO_CODE_REASON, steps=5)
    assert mailbox_pages(browser) == 2


def test_the_account_a_form_made_is_reported_and_the_brief_says_whether_one_exists(tmp_path: Path) -> None:
    # The site is told to the model once: an account here, or none, so it signs in or registers without being asked.
    browser = ScriptedBrowser({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
    model = ScriptedModel([tool_call("finish_form", status="ready", summary="made one", submit_selector="#send", made_account=True)], VERIFIED)
    outcome = asyncio.run(
        run_on_page(browser, [], model, "m", JOB, "cv", "answers", Path("cv.pdf"), tmp_path / "shot.png", account=None)  # type: ignore[arg-type]
    )
    assert outcome.made_account is True and outcome.status == "submitted"
    assert "No account of yours is known on u: if the form needs one, make it." in model.requests[0]["messages"][1]["content"]
    known = asyncio.run(run_on_page(ScriptedBrowser({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "f"}), [], (m := ScriptedModel(
        [tool_call("finish_form", status="blocked", summary="x", submit_selector="", made_account=False)])), "m", JOB, "cv", "a", Path("cv.pdf"),
        tmp_path / "s.png", account=("ada@example.com", "2026-11-07T09:00:00")))  # type: ignore[arg-type]
    assert known.status == "blocked"
    assert "Your account on u: made on 2026-11-07 with ada@example.com" in m.requests[0]["messages"][1]["content"]


def test_a_form_that_made_no_account_says_so(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
    model = ScriptedModel([tool_call("finish_form", status="blocked", summary="a puzzle", submit_selector="", made_account=False)])
    outcome = asyncio.run(run_on_page(browser, [], model, "m", JOB, "cv", "answers", Path("cv.pdf"), tmp_path / "shot.png"))  # type: ignore[arg-type]
    assert outcome.made_account is False and outcome.status == "blocked"


# A model call that gets no answer is asked again after a wait, not given up on.


def slow_down(headers: dict[str, str] | None = None, status: int = 429) -> Exception:
    import httpx
    from openai import APIStatusError, RateLimitError

    request = httpx.Request("POST", "https://api.orcarouter.ai/v1/chat/completions")
    return (RateLimitError if status == 429 else APIStatusError)(f"Error code: {status}", response=httpx.Response(status, headers=headers or {}, request=request), body=None)


@pytest.fixture
def slept(monkeypatch: pytest.MonkeyPatch) -> list[float]:
    """The waits an application asks for, with no waiting."""
    waits: list[float] = []

    async def sleep(seconds: float) -> None:
        waits.append(seconds)

    monkeypatch.setattr(apply_module.asyncio, "sleep", sleep)
    return waits


class Failing:
    """A call that fails with each of `errors` in turn, then answers."""

    def __init__(self, *errors: Exception) -> None:
        self.errors = list(errors)
        self.calls = 0

    async def __call__(self) -> str:
        self.calls += 1
        if self.errors:
            raise self.errors.pop(0)
        return "answered"


def test_a_call_the_service_does_not_answer_waits_20_40_60_60_seconds_and_then_fails_with_its_own_error(slept: list[float]) -> None:
    from openai import RateLimitError

    assert apply_module.RATE_WAITS == (20, 40, 60, 60)
    call = Failing(*[slow_down() for _ in range(5)])
    with pytest.raises(RateLimitError):
        asyncio.run(apply_module.patiently(call))
    assert slept == [20, 40, 60, 60] and call.calls == 5


def test_a_call_that_answers_after_a_wait_is_the_same_call(slept: list[float]) -> None:
    call = Failing(slow_down(), slow_down(status=503))
    assert asyncio.run(apply_module.patiently(call)) == "answered"
    assert slept == [20, 40] and call.calls == 3


def test_the_wait_the_service_asks_for_is_the_one_taken_and_never_more_than_two_minutes(slept: list[float]) -> None:
    call = Failing(slow_down({"retry-after": "7"}), slow_down({"retry-after-ms": "2500"}), slow_down({"retry-after": "900"}), slow_down({"retry-after": "soon"}))
    assert asyncio.run(apply_module.patiently(call)) == "answered"
    assert slept == [7, 2.5, 120, 60]


@pytest.mark.parametrize("error", [ValueError("no"), slow_down(status=400), slow_down(status=402), slow_down(status=404)])
def test_an_error_that_waiting_cannot_cure_is_not_waited_on(error: Exception, slept: list[float]) -> None:
    call = Failing(error)
    with pytest.raises(type(error)):
        asyncio.run(apply_module.patiently(call))
    assert slept == [] and call.calls == 1


def test_the_screen_is_told_while_it_waits_and_when_the_work_goes_on(slept: list[float]) -> None:
    told: list[str] = []
    token = apply_module.NOTE.set(told.append)
    try:
        asyncio.run(apply_module.patiently(Failing(slow_down({"retry-after": "40"}), slow_down(status=503))))
    finally:
        apply_module.NOTE.reset(token)
    assert told == ["The AI service asked to slow down: waiting 40 seconds…", "", "The AI service is not answering: waiting 40 seconds…", ""]


class SlowedModel(ScriptedModel):
    """The first `slowed` requests are answered 429, then the script goes on; the request that was refused is kept too."""

    def __init__(self, slowed: int, *steps: Any) -> None:
        super().__init__(*steps)
        self.slowed = slowed

    async def _create(self, **request: Any) -> Any:
        if self.slowed:
            self.slowed -= 1
            self.requests.append(request)
            raise slow_down()
        return await super()._create(**request)


def test_a_form_goes_on_after_a_wait_with_what_the_model_is_sent_unchanged(slept: list[float]) -> None:
    model = SlowedModel(2, ready())
    report = asyncio.run(fill_form(ScriptedBrowser({"#send": SUBMIT}), [], model, "m", "brief"))  # type: ignore[arg-type]
    assert report.status == "ready" and slept == [20, 40]
    # Three requests, the same one each time.
    assert len(model.requests) == 3 and model.requests[0]["messages"] == model.requests[1]["messages"] == model.requests[2]["messages"]


def test_the_reading_of_the_page_after_a_send_goes_on_after_a_wait_too(slept: list[float], tmp_path: Path) -> None:
    class SlowedVerdict(ScriptedModel):
        async def _create(self, **request: Any) -> Any:
            # The verifying model is the second call: the first is the form's.
            if len(self.requests) == 1 and not getattr(self, "refused_once", False):
                self.refused_once = True
                raise slow_down()
            return await super()._create(**request)

    outcome = run(SlowedVerdict(ready(), VERIFIED), ScriptedBrowser({"#send": SUBMIT}), tmp_path / "proof.png")
    assert outcome.status == "submitted" and [wait for wait in slept if wait] == [20]


# The browser's engine: what the screen says while it comes, and what a Linux without a screen is told.


def test_the_servers_words_about_its_download_become_one_line_for_the_screen() -> None:
    words = apply_module.getting_the_browser
    assert words("the engine is not on this machine yet and is downloading now: 37% of 270 MB. Call browser_open again in a minute.") == (
        "Getting the browser, only the first time: 37% of 270 MB…"
    )
    assert words("the engine is not on this machine yet; its download is starting. Call browser_open again in a minute.") == (
        "Getting the browser, only the first time: about 270 MB…"
    )
    assert words("the engine has downloaded and is being verified, which takes a moment.") == "Getting the browser, only the first time: almost done…"
    assert words("the page did not load") == ""


def test_the_screen_is_told_while_the_browser_comes_and_when_it_is_open(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "OPEN_RETRY_S", 0)
    answers = iter(["downloading now: 10% of 270 MB.", "downloading now: 60% of 270 MB."])

    class Server:
        async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
            if name == "browser_open":
                return SimpleNamespace(isError=False, content=[SimpleNamespace(text="the engine is not on this machine yet and is " + next(answers, "ready"))])
            if name == "browser_navigate" and next(answers, None) is not None:
                return SimpleNamespace(isError=True, content=[SimpleNamespace(text="not open")])
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text="ok")])

    told: list[str] = []
    token = apply_module.NOTE.set(told.append)
    try:
        asyncio.run(apply_module._open_browser(Server(), Path("profile")))  # type: ignore[arg-type]
    finally:
        apply_module.NOTE.reset(token)
    assert told[0].startswith("Getting the browser, only the first time: ") and told[-1] == ""


def test_a_browser_that_does_not_open_is_named_and_keeps_the_servers_words_for_the_log(monkeypatch: pytest.MonkeyPatch) -> None:
    class Server:
        async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
            return SimpleNamespace(isError=True, content=[SimpleNamespace(text="the browser did NOT start: C:/Users/someone/engine is gone")])

    with pytest.raises(apply_module.BrowserDidNotOpen) as raised:
        asyncio.run(apply_module._open_browser(Server(), Path("profile")))  # type: ignore[arg-type]
    assert isinstance(raised.value, RuntimeError)
    assert raised.value.reason == "browser_did_not_open"
    assert "C:/Users/someone/engine is gone" in str(raised.value)
    assert apply_module.why_not_sent(raised.value.reason) == "the browser did not open"


def test_a_browser_that_is_never_ready_is_named_too(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "OPEN_DEADLINE_S", -1)
    monkeypatch.setattr(apply_module, "OPEN_RETRY_S", 0)

    class Server:
        async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
            return SimpleNamespace(isError=name == "browser_navigate", content=[SimpleNamespace(text="the engine is not on this machine yet")])

    with pytest.raises(apply_module.BrowserDidNotOpen) as raised:
        asyncio.run(apply_module._open_browser(Server(), Path("profile")))  # type: ignore[arg-type]
    assert raised.value.reason == "browser_not_ready"
    assert apply_module.why_not_sent("browser_not_ready") == "the browser took too long to start"


def test_a_computer_the_browser_cannot_open_on_is_not_tried_and_the_application_carries_the_cause_name(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(readiness, "PLATFORM", "linux")
    monkeypatch.delenv("DISPLAY", raising=False)

    @asynccontextmanager
    async def never(upload_dir: Path, home: Path) -> AsyncIterator[Any]:
        raise AssertionError("the browser was opened")
        yield

    monkeypatch.setattr(apply_module, "_server", never)
    outcome = asyncio.run(apply_to_job(ScriptedModel(), "m", JOB, "cv", "answers", tmp_path / "cv.pdf", tmp_path, tmp_path / "profile"))
    assert outcome.status == "blocked" and outcome.reason == "no_display"
    assert outcome.summary == readiness.INSTRUCTIONS["no_display"]
    assert apply_module.why_not_sent("no_display") == "the browser needs a desktop"


def test_two_applications_in_a_row_are_not_blocked_by_the_lock_the_first_ones_browser_has_not_yet_let_go(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(readiness, "PLATFORM", "linux")
    monkeypatch.setenv("DISPLAY", ":0")
    monkeypatch.setattr(readiness.ctypes.util, "find_library", lambda name: "lib.so")
    monkeypatch.setattr(readiness, "profile_is_held", lambda profile: True)
    reached = []

    @asynccontextmanager
    async def server(upload_dir: Path, home: Path) -> AsyncIterator[Any]:
        reached.append(1)
        raise RuntimeError("the server was reached")
        yield

    monkeypatch.setattr(apply_module, "_server", server)
    for _ in range(2):
        with pytest.raises(RuntimeError, match="the server was reached"):
            asyncio.run(apply_to_job(ScriptedModel(), "m", JOB, "cv", "answers", tmp_path / "cv.pdf", tmp_path, tmp_path / "profile"))
    assert len(reached) == 2


@pytest.mark.parametrize("cause", readiness.CAUSES)
def test_every_cause_has_its_words_in_the_list_of_why_not_sent(cause: str) -> None:
    assert apply_module.why_not_sent(cause) == readiness.WHY_NOT_SENT[cause] != ""


def test_a_cause_the_browser_server_names_in_its_structured_answer_is_the_reason_and_its_sentences_are_never_read() -> None:
    def failed(**fields: Any) -> Any:
        return SimpleNamespace(isError=True, content=[SimpleNamespace(text="no_display: it said so")], **fields)

    assert apply_module.server_cause(failed(structuredContent={"cause": "profile_locked"})) == "profile_locked"
    assert apply_module.server_cause(failed(structuredContent={"cause": "a cause nobody here knows"})) == ""
    assert apply_module.server_cause(failed(structuredContent=None)) == ""
    assert apply_module.server_cause(failed()) == "", "its sentence names a cause and is still not read"

    class Server:
        async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
            return failed(structuredContent={"cause": "sandbox_blocked"})

    with pytest.raises(apply_module.BrowserDidNotOpen) as raised:
        asyncio.run(apply_module._open_browser(Server(), Path("profile")))  # type: ignore[arg-type]
    assert raised.value.reason == "sandbox_blocked"


class Readings(ScriptedBrowser):
    """A page whose text is read at length: each reading of it is a different long text, and a click answers in a word."""

    def __init__(self) -> None:
        super().__init__({"#send": SUBMIT})
        self.reads = 0

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_read_text" and (arguments or {}).get("selector") != "body":
            self.reads += 1
            self.calls.append((name, arguments or {}))
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text=f"reading {self.reads}: " + "x" * 4000)])
        return await super().call_tool(name, arguments)


class Snapshots(ScriptedModel):
    """A scripted model that keeps the messages of each request as they were when it was made."""

    def __init__(self, *steps: Any) -> None:
        super().__init__(*steps)
        self.seen: list[list[dict[str, Any]]] = []

    async def _create(self, **request: Any) -> Any:
        self.seen.append(json.loads(json.dumps(request["messages"])))
        return await super()._create(**request)


def read_page() -> list[Any]:
    return [tool_call("browser_read_text", selector="#form")]


def click_somewhere() -> list[Any]:
    return [tool_call("browser_click", selector="#other")]


def fill_with_readings(steps: list[list[Any]]) -> Snapshots:
    model = Snapshots(*steps, ready())
    asyncio.run(fill_form(Readings(), [], model, "m", "the brief"))  # type: ignore[arg-type]
    return model


def tool_answers(messages: list[dict[str, Any]]) -> list[str]:
    return [message["content"] for message in messages if message["role"] == "tool"]


def test_old_large_readings_are_cut_to_their_start_in_one_batch_and_the_latest_stay_whole(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "TRIM_READINGS", True)
    held = apply_module.READINGS_WHOLE + apply_module.READINGS_BATCH
    model = fill_with_readings([read_page()] * (held + 1))
    # Up to the batch's size every reading is whole: nothing was changed.
    assert all(len(answer) > apply_module.LARGE_READING for answer in tool_answers(model.seen[held]))
    # One more, and all but the latest two are cut, to their start and a note, never to nothing.
    after = tool_answers(model.seen[-1])
    cut, kept = after[: -apply_module.READINGS_WHOLE], after[-apply_module.READINGS_WHOLE :]
    assert len(cut) == held + 1 - apply_module.READINGS_WHOLE
    for number, answer in enumerate(cut, 1):
        whole = f"reading {number}: " + "x" * 4000
        assert answer == whole[: apply_module.READING_HEAD] + apply_module.EARLIER_READING
    assert kept == ["reading " + str(held) + ": " + "x" * 4000, "reading " + str(held + 1) + ": " + "x" * 4000]
    assert "Read the page again" in apply_module.EARLIER_READING


def test_the_history_changes_once_per_batch_and_never_under_the_latest_readings_alone(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "TRIM_READINGS", True)
    # The service reuses what is the same as the request before: a request whose earlier messages changed costs the whole again.
    def changes(reads: int) -> int:
        model = fill_with_readings([read_page()] * reads)
        return sum(previous != now[: len(previous)] for previous, now in zip(model.seen, model.seen[1:], strict=False))

    held = apply_module.READINGS_WHOLE + apply_module.READINGS_BATCH
    assert changes(held) == 0
    assert changes(held + 1) == 1
    # After a cut only two are whole: it takes READINGS_BATCH + 1 more to cut again.
    assert changes(held + apply_module.READINGS_BATCH + 1) == 1
    assert changes(held + apply_module.READINGS_BATCH + 2) == 2


def test_small_answers_the_brief_and_the_rules_are_never_cut(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "TRIM_READINGS", True)
    held = apply_module.READINGS_WHOLE + apply_module.READINGS_BATCH
    steps = [step for _ in range(held + 2) for step in (read_page(), click_somewhere())]
    model = fill_with_readings(steps)
    first, last = model.seen[0], model.seen[-1]
    assert last[0] == first[0] and last[1] == first[1] and last[1]["content"] == "the brief"
    answers = tool_answers(last)
    # Eight readings: the batch cut five at the seventh, the latest three are whole. Every click's answer is as it was.
    assert answers.count("ok") == held + 2
    assert sum(apply_module.EARLIER_READING in answer for answer in answers) == held + 1 - apply_module.READINGS_WHOLE
    assert sum(len(answer) > 4000 for answer in answers) == 3


def test_the_cut_is_off_and_no_reading_is_changed() -> None:
    assert apply_module.TRIM_READINGS is False
    model = fill_with_readings([read_page()] * 12)
    assert all(len(answer) > 4000 and apply_module.EARLIER_READING not in answer for answer in tool_answers(model.seen[-1]))


def box(name: str, full: bool = True, refused: str = "") -> dict[str, Any]:
    """A field as FIELDS gives it."""
    return {"name": name, "written": True, "full": full, "refused": refused}


class HoldsBack(ScriptedBrowser):
    """A form whose own validation refuses the click while a required box is empty: the page stays as it was and says nothing in
    its text; the boxes it wants are the refused ones, until one is typed into."""

    def __init__(self, wants: list[dict[str, Any]]) -> None:
        super().__init__({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
        self.wants = wants

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_evaluate" and ":invalid" in (arguments or {}).get("expression", ""):
            self.calls.append((name, arguments or {}))
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text=json.dumps(self.wants))])
        if name == "browser_type":
            self.wants = []
        if name == "browser_click" and not self.wants:
            self.page = {"url": "https://u/thanks", "text": "Application received"}
        return await super().call_tool(name, arguments)


NAME_WANTED = [box("Name", full=False, refused="Please fill out this field")]


def tool_answers_of(model: Snapshots) -> str:
    return " | ".join(tool_answers(model.seen[-1]))


def test_a_field_the_page_refuses_is_told_to_the_model_which_mends_it_and_sends_again_in_the_same_conversation(tmp_path: Path) -> None:
    browser = HoldsBack(NAME_WANTED)
    model = Snapshots(ready(), UNCHANGED, typed(), ready(), VERIFIED)
    outcome = run(model, browser, tmp_path / "proof.png")
    assert outcome.status == "submitted" and outcome.reason == "" and outcome.steps == 3
    assert browser.clicks() == ["#send", "#send"]
    # The second turn holds the first one and the page's own words about the field.
    again = model.seen[2]
    assert again[:2] == model.seen[0] and "Name (Please fill out this field)" in again[-1]["content"]
    assert "aria-invalid" in apply_module.FIELDS


def test_a_refusal_in_the_pages_words_may_be_mended_and_sent_again_more_than_once(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT})
    refused = verdict("rejected", "Phone is not valid")
    model = Snapshots(ready(), refused, typed(), ready(), refused, typed(), ready(), VERIFIED)
    assert run(model, browser, tmp_path / "proof.png").status == "submitted"
    assert browser.clicks() == ["#send"] * 3
    assert "did not take the application: Phone is not valid" in tool_answers(model.seen[-2])[0]


def test_a_form_refused_to_the_end_is_said_refused_and_one_missing_an_answer_blocked(tmp_path: Path) -> None:
    browser = HoldsBack(NAME_WANTED)
    outcome = run(ScriptedModel(ready(), UNCHANGED, give_up()), browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("refused", "refused_by_form")
    assert outcome.summary == "the form refused it: Name (Please fill out this field)" and browser.clicks() == ["#send"]
    outcome = run(ScriptedModel(ready(), UNCHANGED, give_up("missing_info")), HoldsBack(NAME_WANTED), tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("blocked", "missing_info")


ICIMS = ["#icims_content_iframe"]


class InFrame(ScriptedBrowser):
    """A form inside an iframe, as on iCIMS: the page itself says nothing of it. The frame's own text changes when the send
    control is clicked in it, and a frame that is gone does not answer."""

    def __init__(self, frame_gone: bool = False) -> None:
        super().__init__({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the page"})
        self.frame_text, self.frame_gone = "the form", frame_gone

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        arguments = arguments or {}
        if name == "browser_click" and arguments.get("frame"):
            self.frame_text = "Application received"
        if name == "browser_evaluate" and arguments.get("frame") and "location.href" in arguments["expression"]:
            self.calls.append((name, arguments))
            if self.frame_gone:
                return SimpleNamespace(isError=True, content=[SimpleNamespace(text="frame '#icims_content_iframe' matches 0 elements")])
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text=json.dumps({"url": "https://u/inner", "text": self.frame_text}))])
        return await super().call_tool(name, arguments)


def framed(browser: ScriptedBrowser, *names: str) -> list[dict[str, Any]]:
    """The arguments of the calls of these tools."""
    return [arguments for name, arguments in browser.calls if name in names]


def test_finish_form_asks_for_the_frame_of_the_send_control() -> None:
    parameters = apply_module.FINISH_TOOL["function"]["parameters"]
    assert "submit_frame" in parameters["required"]
    assert parameters["properties"]["submit_frame"]["type"] == "array" and parameters["properties"]["submit_frame"]["items"] == {"type": "string"}


def test_a_send_control_in_a_frame_is_checked_clicked_and_read_in_its_frame(tmp_path: Path) -> None:
    browser = InFrame()
    outcome = run(ScriptedModel(ready("#send", ICIMS), VERIFIED), browser, tmp_path / "proof.png")
    assert outcome.status == "submitted"
    in_frame = {"frame": ICIMS}
    # The check that it is one control, in the frame.
    checks = [a for a in framed(browser, "browser_evaluate") if "querySelectorAll" in a["expression"] and ":invalid" not in a["expression"]]
    assert checks and all(a.get("frame") == ICIMS for a in checks)
    # The click.
    assert framed(browser, "browser_click") == [{"selector": "#send", **in_frame}]
    # The page reads that settle the result: the top page's, and the frame's, which is what changed.
    reads = framed(browser, "browser_evaluate")
    reads = [a for a in reads if "location.href" in a["expression"]]
    assert any(a.get("frame") == ICIMS for a in reads) and any("frame" not in a for a in reads)
    # The text of the whole page is the server's read of the top page, which holds every frame's.
    assert framed(browser, "browser_read_text") == [{"selector": "body"}]
    # Nothing carries any frame but the control's.
    assert all(a.get("frame", ICIMS) == ICIMS for _, a in browser.calls)


def test_the_page_that_is_compared_holds_the_frames_text_while_the_frame_answers() -> None:
    send = SendControl("#send", tuple(ICIMS))
    browser = InFrame()
    before = asyncio.run(apply_module._page(browser, send))  # type: ignore[arg-type]
    assert before == {"url": "https://u/apply", "text": "the page", "frame": "the form"}
    browser.frame_text = "Application received"
    assert asyncio.run(apply_module._settled(browser, before, send, [])) == {"url": "https://u/apply", "text": "the page", "frame": "Application received"}  # type: ignore[arg-type]
    # A frame that is gone, or that cannot be read: the top page alone, as for a form with no frame.
    gone = InFrame(frame_gone=True)
    assert asyncio.run(apply_module._page(gone, send)) == {"url": "https://u/apply", "text": "the page"}  # type: ignore[arg-type]


def test_a_send_control_not_in_a_frame_sends_no_frame_to_any_call(tmp_path: Path) -> None:
    calls = []
    for step in (ready("#send", []), [tool_call("finish_form", status="ready", summary="filled", submit_selector="#send")]):
        browser = ScriptedBrowser({"#send": SUBMIT})
        assert run(ScriptedModel(step, VERIFIED), browser, tmp_path / "proof.png").status == "submitted"
        assert all("frame" not in arguments for _, arguments in browser.calls)
        calls.append(browser.calls)
    assert calls[0] == calls[1]
    assert [name for name, _ in calls[0] if name == "browser_click"] == ["browser_click"]


@pytest.mark.parametrize("said", ["#icims_content_iframe", {"0": "#f"}, 7, None, [1], [None], [""], ["  "], ["#a", ""], [["#a"]]])
def test_a_frame_that_is_not_a_list_of_strings_is_no_frame(said: Any) -> None:
    browser = ScriptedBrowser()
    model = ScriptedModel([tool_call("finish_form", status="ready", summary="filled", submit_selector="#send", submit_frame=said)])
    report = asyncio.run(fill_form(browser, [], model, "m", "brief"))  # type: ignore[arg-type]
    assert report.send == SendControl("#send") and report.send.arguments() == {}
    assert all("frame" not in arguments for _, arguments in browser.calls)


def test_the_frame_of_the_send_control_is_what_finish_form_said_outermost_first() -> None:
    model = ScriptedModel(ready("#send", ["#outer", "#inner"]))
    report = asyncio.run(fill_form(ScriptedBrowser(), [], model, "m", "brief"))  # type: ignore[arg-type]
    assert report.send == SendControl("#send", ("#outer", "#inner")) and report.send.arguments() == {"frame": ["#outer", "#inner"]}


class FramedHoldsBack(HoldsBack):
    """HoldsBack for a form in a frame: the page's validation is asked in the frame, and the click is in it."""

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_click" and self.wants:
            self.calls.append((name, arguments or {}))
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text="clicked")])
        return await super().call_tool(name, arguments)


def test_the_fields_are_asked_in_the_frame_of_the_control_and_the_next_click_carries_the_new_one(tmp_path: Path) -> None:
    browser = FramedHoldsBack(NAME_WANTED)
    after = ["#icims_content_iframe", "#step_two"]
    model = ScriptedModel(ready("#send", ICIMS), UNCHANGED, typed(), ready("#send", after), VERIFIED)
    assert run(model, browser, tmp_path / "proof.png").status == "submitted"
    # Before and after the first click, then before and after the second.
    asked = [a.get("frame") for a in framed(browser, "browser_evaluate") if ":invalid" in a["expression"]]
    assert asked == [ICIMS, ICIMS, after, after]
    assert [a.get("frame") for a in framed(browser, "browser_click")] == [ICIMS, after]


STEP_ONE = {"url": "https://u/apply", "text": "Step 1 of 3: your details"}
STEP_TWO = {"url": "https://u/apply", "text": "Step 2 of 3: questions"}
STEP_THREE = {"url": "https://u/apply", "text": "Step 3 of 3: review"}
RECEIVED = {"url": "https://u/thanks", "text": "Application received"}
MORE = verdict("asks_more", "another step to fill")


class InSteps(ScriptedBrowser):
    """A form in steps: each click moves to the next of `pages`, and the last one stays."""

    def __init__(self, *pages: dict[str, str]) -> None:
        super().__init__({"#send": SUBMIT, "#next": SUBMIT}, page=pages[0])
        self.pages, self.at = pages, 0

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_click":
            self.at = min(self.at + 1, len(self.pages) - 1)
            self.page = self.pages[self.at]
        return await super().call_tool(name, arguments)


def test_the_verifying_model_has_four_answers_and_a_controls_label_is_never_a_confirmation() -> None:
    assert apply_module.VERIFY_SCHEMA["properties"]["outcome"]["enum"] == ["submitted", "rejected", "asks_more", "unknown"]
    assert "asks_more" in apply_module.VERIFY_SYSTEM and "label is never a confirmation" in apply_module.VERIFY_SYSTEM
    assert "name it in finish_form" in SYSTEM and "Do not send the application yourself" in SYSTEM
    assert apply_module.FINISH_TOOL["function"]["parameters"]["properties"]["status"]["enum"] == ["ready", "sent", "blocked"]


def test_the_icims_text_no_longer_says_a_submit_button_sends_whatever_the_step_list_shows() -> None:
    text = (Path(apply_module.__file__).parent / "plugins" / "icims.md").read_text(encoding="utf-8")
    assert "whatever the step list shows" not in text and "no review page" not in text
    assert "#quesp_form_submit_i" in text and "#cp_form_submit_i" in text and "never click it" in text


def test_a_form_in_steps_is_one_conversation_until_the_page_confirms_it(tmp_path: Path) -> None:
    browser = InSteps(STEP_ONE, STEP_TWO, STEP_THREE, RECEIVED)
    first = [tool_call("finish_form", status="ready", summary="filled one", submit_selector="#send", submit_frame=[], made_account=True)]
    model = Snapshots(first, MORE, typed(), ready("#next"), MORE, typed(), ready("#next"), VERIFIED)
    outcome = run(model, browser, tmp_path / "proof.png")
    assert outcome.status == "submitted" and outcome.reason == ""
    assert browser.clicks() == ["#send", "#next", "#next"]
    assert outcome.steps == 5 and outcome.made_account is True
    last = model.seen[-2]
    assert last[:2] == model.seen[0]
    assert sum("asks for more" in answer for answer in tool_answers(last)) == 2


def test_a_page_that_asks_for_more_and_gets_no_further_is_blocked_and_not_sent(tmp_path: Path) -> None:
    model = Snapshots(ready(), verdict("asks_more", "tick the box"), give_up())
    outcome = run(model, InSteps(STEP_ONE, STEP_TWO), tmp_path / "proof.png")
    assert (outcome.status, outcome.reason, outcome.proof.verdict) == ("blocked", "other", "asks_more")
    assert "browser_take_screenshot" in tool_answers_of(model)


def test_a_blocked_report_in_a_later_step_ends_as_blocked_with_what_it_missed(tmp_path: Path) -> None:
    blocked = [tool_call("finish_form", status="blocked", blocked_by="missing_info", missing="id_number", summary="asks a passport number")]
    outcome = run(ScriptedModel(ready(), MORE, blocked), InSteps(STEP_ONE, STEP_TWO), tmp_path / "proof.png")
    assert (outcome.status, outcome.reason, outcome.missing, outcome.steps) == ("blocked", "missing_info", "id_number", 2)


def test_sent_reads_the_page_again_and_clicks_nothing(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT})
    outcome = run(ScriptedModel(ready(), UNCHANGED, sent(), VERIFIED), browser, tmp_path / "proof.png")
    assert outcome.status == "submitted" and browser.clicks() == ["#send"]


def test_sent_with_nothing_clicked_is_told_so_and_clicks_nothing(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT})
    model = Snapshots(sent(), UNCHANGED, ready(), VERIFIED)
    assert run(model, browser, tmp_path / "proof.png").status == "submitted"
    assert tool_answers(model.seen[-2]) == [apply_module.NOTHING_CLICKED] and browser.clicks() == ["#send"]


def test_sent_with_nothing_clicked_is_submitted_when_the_page_confirms_it(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT})
    assert run(ScriptedModel(sent(), VERIFIED), browser, tmp_path / "proof.png").status == "submitted"
    assert browser.clicks() == []


class Flashes(ScriptedBrowser):
    """A page that shows a line for one reading after the click, and then is as it was."""

    def __init__(self) -> None:
        super().__init__({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
        self.reads_after = 0

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if self.clicks() and name == "browser_evaluate" and "location.href" in (arguments or {}).get("expression", ""):
            self.reads_after += 1
            self.page = {"url": "https://u/apply", "text": "the form\nThanks, we have it" if self.reads_after == 1 else "the form"}
        return await super().call_tool(name, arguments)


def test_the_verifying_model_gets_the_pages_text_its_picture_and_the_lines_that_went(tmp_path: Path) -> None:
    model = ScriptedModel(ready(), VERIFIED)
    run(model, Flashes(), tmp_path / "proof.png")
    text, picture = model.requests[-1]["messages"][1]["content"]
    assert "Thank you, your application was received" in text["text"]
    assert "gone since:\nThanks, we have it" in text["text"]
    assert picture["type"] == "image_url"


@pytest.mark.parametrize("refuses", [True, False])
def test_a_model_that_takes_no_picture_is_asked_again_with_the_text_alone(refuses: bool, tmp_path: Path) -> None:
    # The request is refused, or answered with nothing.
    model = ScriptedModel(ready(), slow_down(status=400) if refuses else "", VERIFIED)
    assert run(model, ScriptedBrowser({"#send": SUBMIT}), tmp_path / "proof.png").status == "submitted"
    asked = [request["messages"][1]["content"] for request in model.requests[1:]]
    assert isinstance(asked[0], list) and asked[1] == asked[0][0]["text"]


class Fields(ScriptedBrowser):
    """A form whose fields are `before` until the click and `after` from then on; its text stays, unless the click changes it."""

    def __init__(self, before: list[dict[str, Any]], after: list[dict[str, Any]], then: str = "the form") -> None:
        super().__init__({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
        self.before, self.after, self.then = before, after, then

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_evaluate" and ":invalid" in (arguments or {}).get("expression", ""):
            self.calls.append((name, arguments or {}))
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text=json.dumps(self.after if self.clicks() else self.before))])
        if name == "browser_click":
            self.page = {"url": "https://u/apply", "text": self.then}
        return await super().call_tool(name, arguments)


FILLED = [box("Name"), box("Email")]
CLEARED = [box("Name", full=False, refused="Please fill out this field"), box("Email", full=False)]


@pytest.mark.parametrize("said", ["unknown", "asks_more"])
def test_a_form_cleared_after_the_click_with_no_word_ends_at_once_and_is_not_sent_twice(said: str, tmp_path: Path) -> None:
    browser = Fields(FILLED, CLEARED)
    model = ScriptedModel(ready(), verdict(said))
    outcome = run(model, browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("unconfirmed", apply_module.FORM_EMPTIED)
    assert browser.clicks() == ["#send"] and len(model.requests) == 2
    assert "fields that were filled are empty" in model.requests[1]["messages"][1]["content"][0]["text"]


def test_other_fields_after_the_click_are_a_next_step_and_not_a_cleared_form(tmp_path: Path) -> None:
    browser = Fields(FILLED, [box("Notice", full=False), box("Salary", full=False)], then="Step 2")
    model = ScriptedModel(ready(), MORE, give_up())
    outcome = run(model, browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("blocked", "other") and len(model.requests) == 3


def test_a_cleared_form_that_the_page_refuses_in_words_is_filled_again(tmp_path: Path) -> None:
    browser = Fields(FILLED, CLEARED)
    model = Snapshots(ready(), verdict("rejected", "Try again later"), give_up())
    outcome = run(model, browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("refused", "refused_by_form") and "Try again later" in tool_answers_of(model)


class Requests(ScriptedBrowser):
    """A browser that lists the requests the page made since the click: those in `made`."""

    def __init__(self, made: list[str], moves: str = "") -> None:
        super().__init__({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
        self.made, self.moves = made, moves

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name in ("browser_network_clear", "browser_network"):
            self.calls.append((name, arguments or {}))
            answer = {"last_id": 5, "dropped": 0} if name == "browser_network_clear" else {"entries": self.made, "dropped": 0}
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text=json.dumps(answer))])
        if name == "browser_click" and self.moves:
            self.page = {"url": self.moves, "text": "Working on it"}
        return await super().call_tool(name, arguments)


def test_a_click_after_which_the_page_sent_no_data_is_not_sent_and_the_model_is_told(tmp_path: Path) -> None:
    browser = Requests([])
    model = Snapshots(ready(), UNCHANGED, give_up())
    outcome = run(model, browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("blocked", apply_module.NOTHING_SENT)
    assert "this click sent nothing" in tool_answers_of(model)
    assert framed(browser, "browser_network")[0] == {"since_id": 5, "methods": ["POST", "PUT", "PATCH"], "max_entries": 1, "strip_query": True}
    names = [name for name, _ in browser.calls]
    assert names.index("browser_network_clear") < names.index("browser_click") < names.index("browser_network")


@pytest.mark.parametrize(
    ("made", "moves", "reason"),
    [(["POST /apply"], "", "page_silent"), ([], "https://u/somewhere", "page_moved"), (["POST /apply"], "https://u/somewhere", "page_moved")],
)
def test_a_click_that_may_have_gone_is_unconfirmed_with_why(made: list[str], moves: str, reason: str, tmp_path: Path) -> None:
    browser = Requests(made, moves)
    # A page that went elsewhere and says nothing is read once more after the click.
    outcome = run(ScriptedModel(ready(), *([UNCHANGED] * (2 if moves else 1)), sent(), UNCHANGED), browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("unconfirmed", reason) and browser.clicks() == ["#send"]


def test_the_second_silent_reading_in_a_row_ends_the_application(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT, "#next": SUBMIT})
    model = ScriptedModel(ready(), UNCHANGED, typed(), ready("#next"), UNCHANGED, ready())
    outcome = run(model, browser, tmp_path / "proof.png")
    assert outcome.status == "unconfirmed" and browser.clicks() == ["#send", "#next"] and len(model.steps) == 1


def test_a_reading_in_which_the_page_says_something_starts_the_silent_count_again(tmp_path: Path) -> None:
    model = ScriptedModel(ready(), UNCHANGED, typed(), ready(), MORE, typed(), ready(), UNCHANGED, give_up())
    assert run(model, ScriptedBrowser({"#send": SUBMIT}), tmp_path / "proof.png").status == "unconfirmed"
    assert not model.steps


@pytest.mark.parametrize(
    ("between", "clicks"),
    [
        ([tool_call("browser_take_screenshot")], 1),
        ([tool_call("browser_type", selector="#name", text="Ada")], 2),
    ],
)
def test_the_same_control_is_clicked_again_only_after_the_model_did_something_on_the_page(between: list[Any], clicks: int, tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT})
    model = ScriptedModel(ready(), UNCHANGED, between, ready(), UNCHANGED)
    outcome = run(model, browser, tmp_path / "proof.png", reading=frozenset({"browser_take_screenshot"}))
    assert outcome.status == "unconfirmed" and browser.clicks() == ["#send"] * clicks


def test_an_action_the_browser_refused_is_not_something_done_on_the_page(tmp_path: Path) -> None:
    class Refuses(ScriptedBrowser):
        async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
            result = await super().call_tool(name, arguments)
            result.isError = name == "browser_type"
            return result

    browser = Refuses({"#send": SUBMIT})
    run(ScriptedModel(ready(), UNCHANGED, typed(), ready(), UNCHANGED), browser, tmp_path / "proof.png")
    assert browser.clicks() == ["#send"]


def test_another_control_is_clicked_with_nothing_done_between(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT, "#next": SUBMIT})
    run(ScriptedModel(ready(), UNCHANGED, ready("#next"), UNCHANGED), browser, tmp_path / "proof.png")
    assert browser.clicks() == ["#send", "#next"]


def test_the_tools_that_change_nothing_are_the_ones_the_server_marks_read_only(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    class Marked(ScriptedServer):
        async def list_tools(self) -> SimpleNamespace:
            tool = SimpleNamespace(name="browser_take_screenshot", description="", inputSchema={}, annotations=SimpleNamespace(readOnlyHint=True))
            return SimpleNamespace(tools=[tool])

    server = Marked({"#send": SUBMIT})
    scripted_server(monkeypatch, server)
    model = ScriptedModel(ready(), UNCHANGED, [tool_call("browser_take_screenshot")], ready(), UNCHANGED)
    asyncio.run(apply_to_job(model, "m", JOB, "cv", "answers", tmp_path / "cv.pdf", tmp_path, tmp_path / "profile"))  # type: ignore[arg-type]
    assert server.clicks() == ["#send"] and not model.ran_out


@pytest.mark.parametrize(
    ("clicked", "blocked_by", "status", "reason"),
    [
        ("unconfirmed", "captcha", "blocked", "captcha"),
        ("unconfirmed", "missing_info", "blocked", "missing_info"),
        ("unconfirmed", "cv_not_taken", "blocked", "cv_not_taken"),
        ("unconfirmed", apply_module.MAILBOX_SIGNED_OUT, "unconfirmed", "page_silent"),
        ("unconfirmed", "login", "unconfirmed", "page_silent"),
        ("unconfirmed", "closed", "unconfirmed", "page_silent"),
        ("unconfirmed", apply_module.NO_CODE_REASON, "unconfirmed", "page_silent"),
        ("unconfirmed", "broken_page", "unconfirmed", "page_silent"),
        ("unconfirmed", apply_module.STUCK, "unconfirmed", "page_silent"),
        ("unconfirmed", "other", "unconfirmed", "page_silent"),
        ("refused", "other", "refused", "page_silent"),
        ("refused", "broken_page", "blocked", "broken_page"),
        (None, "none", "blocked", "other"),
    ],
)
def test_the_models_last_word_takes_back_an_unconfirmed_click_only_for_what_the_page_still_waits_for(
    clicked: str | None, blocked_by: str, status: str, reason: str
) -> None:
    last = None if clicked is None else Outcome(clicked, "clicked", reason="page_silent")
    ended = apply_module._ended(Report("blocked", "stopped", blocked_by=blocked_by, steps=4), last)
    assert (ended.status, ended.reason, ended.steps) == (status, reason, 4)


def test_an_error_after_a_click_that_may_have_gone_is_told_as_not_confirmed(tmp_path: Path) -> None:
    model = ScriptedModel(ready(), UNCHANGED, RuntimeError("the model service broke"))
    outcome = run(model, ScriptedBrowser({"#send": SUBMIT}), tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("unconfirmed", apply_module.PAGE_SILENT)


@pytest.mark.parametrize("steps", [[], [ready(), UNCHANGED]])
def test_an_error_with_nothing_that_may_have_gone_is_raised(steps: list[Any], tmp_path: Path) -> None:
    # Before any click, and after a control that was never clicked.
    model = ScriptedModel(*steps, RuntimeError("the model service broke"))
    with pytest.raises(RuntimeError, match="broke"):
        run(model, ClickNeverLands({"#send": SUBMIT}), tmp_path / "proof.png")


@pytest.mark.parametrize(
    ("blocked_by", "said", "kind"),
    [
        ("missing_info", "id_number", "id_number"),
        ("missing_info", "street_address", "street_address"),
        ("missing_info", "Passport 123 for Ada Rossi", "other"),  # a free string from the model never goes through
        ("missing_info", "none", "other"),
        ("missing_info", "", "other"),
        ("missing_info", None, "other"),
        ("captcha", "id_number", ""),
        ("none", "id_number", ""),
    ],
)
def test_a_form_blocked_for_missing_info_says_the_kind_of_field_from_the_fixed_list_and_no_other_stop_does(
    blocked_by: str, said: Any, kind: str, tmp_path: Path
) -> None:
    arguments: dict[str, Any] = {"status": "blocked", "blocked_by": blocked_by, "summary": "stopped", "submit_selector": ""}
    if said is not None:
        arguments["missing"] = said
    outcome = run(ScriptedModel([tool_call("finish_form", **arguments)]), ScriptedBrowser(), tmp_path / "proof.png")
    assert (outcome.status, outcome.reason, outcome.missing) == ("blocked", blocked_by if blocked_by != "none" else "other", kind)


def test_the_kind_of_field_is_asked_for_by_finish_form_from_the_same_list_the_code_checks() -> None:
    parameters = apply_module.FINISH_TOOL["function"]["parameters"]
    assert "missing" in parameters["required"]
    assert parameters["properties"]["missing"]["enum"] == ["none", *apply_module.MISSING_KINDS]


def test_a_form_the_page_refuses_and_the_model_then_blocks_for_missing_info_keeps_the_kind(tmp_path: Path) -> None:
    blocked = [tool_call("finish_form", status="blocked", blocked_by="missing_info", missing="third_person", summary="a reference", submit_selector="")]
    outcome = run(ScriptedModel(ready(), UNCHANGED, blocked), HoldsBack(NAME_WANTED), tmp_path / "proof.png")
    assert (outcome.reason, outcome.missing) == ("missing_info", "third_person")


def test_a_page_that_moved_on_is_never_taken_for_a_refusal(tmp_path: Path) -> None:
    # Refused boxes are still in the old form, but the page went elsewhere: that is "not confirmed".
    browser = HoldsBack(NAME_WANTED)

    async def moves(name: str, arguments: dict[str, Any] | None = None) -> Any:
        result = await HoldsBack.call_tool(browser, name, arguments)
        if name == "browser_click":
            browser.page = {"url": "https://u/somewhere", "text": "Working on it"}
        return result

    browser.call_tool = moves  # type: ignore[method-assign]
    outcome = run(ScriptedModel(ready(), UNCHANGED, UNCHANGED, sent(), UNCHANGED), browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("unconfirmed", apply_module.PAGE_MOVED) and browser.clicks() == ["#send"]


class SecondClick(ScriptedBrowser):
    """The page takes the first click and says nothing. The next one is never made (`never`), or makes the page send nothing."""

    def __init__(self, never: bool) -> None:
        super().__init__({"#send": SUBMIT, "#other": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
        self.never = never

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name in ("browser_network_clear", "browser_network"):
            self.calls.append((name, arguments or {}))
            made = ["POST /apply"] if len(self.clicks()) < 2 else []
            answer = {"last_id": 5, "dropped": 0} if name == "browser_network_clear" else {"entries": made, "dropped": 0}
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text=json.dumps(answer))])
        result = await super().call_tool(name, arguments)
        if name == "browser_click" and self.never and len(self.clicks()) == 2:
            return SimpleNamespace(isError=True, content=[SimpleNamespace(text="'#other' not actionable in 15s")])
        return result


@pytest.mark.parametrize("never", [True, False])
def test_a_click_that_never_happened_or_sent_nothing_does_not_clear_an_earlier_one_that_may_have_gone(never: bool, tmp_path: Path) -> None:
    browser = SecondClick(never)
    outcome = run(ScriptedModel(ready(), UNCHANGED, ready("#other"), UNCHANGED), browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("unconfirmed", apply_module.PAGE_SILENT)
    assert browser.clicks() == ["#send", "#other"]


def judged(model: ScriptedModel) -> list[str]:
    """The text of each request made to the verifying model."""
    return [request["messages"][1]["content"][0]["text"] for request in model.requests if "response_format" in request]


def test_the_verifying_model_is_told_of_an_earlier_click_that_may_have_sent_the_application(tmp_path: Path) -> None:
    model = ScriptedModel(ready(), UNCHANGED, typed(), ready(), UNCHANGED)
    run(model, ScriptedBrowser({"#send": SUBMIT}), tmp_path / "proof.png")
    first, second = judged(model)
    known = "An earlier click may have sent the application."
    assert known not in first and known in second


REJECTED = verdict("rejected", "Phone is not valid")


def test_three_refusals_in_a_row_end_the_application(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT})
    model = ScriptedModel(ready(), REJECTED, ready(), REJECTED, ready(), REJECTED, ready())
    outcome = run(model, browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("refused", "refused_by_form")
    assert browser.clicks() == ["#send"] * 3 and len(model.steps) == 1


def test_a_page_that_asks_for_more_starts_the_count_of_refusals_again(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT})
    model = ScriptedModel(ready(), REJECTED, ready(), REJECTED, ready(), MORE, ready(), REJECTED, ready(), REJECTED, give_up())
    run(model, browser, tmp_path / "proof.png")
    assert browser.clicks() == ["#send"] * 5 and not model.steps


def test_sent_on_a_page_unchanged_since_the_last_reading_asks_the_verifying_model_once(tmp_path: Path) -> None:
    model = ScriptedModel(ready(), UNCHANGED, sent(), UNCHANGED, UNCHANGED)
    run(model, ScriptedBrowser({"#send": SUBMIT}), tmp_path / "proof.png")
    assert len(judged(model)) == 2


MAIL = "https://mail.google.com/mail/u/0/"
TWO_VISITS = (go(MAIL), go("https://u/apply"), go(MAIL), go("https://u/apply"))


def test_sent_does_not_give_the_mailbox_visits_back(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
    outcome = run(ScriptedModel(*TWO_VISITS, sent(), UNCHANGED, go(MAIL), give_up()), browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("blocked", apply_module.NO_CODE_REASON) and mailbox_pages(browser) == 2


def test_a_click_gives_the_mailbox_visits_back(tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
    run(ScriptedModel(*TWO_VISITS, ready(), UNCHANGED, go(MAIL), give_up()), browser, tmp_path / "proof.png")
    assert mailbox_pages(browser) == 3


def test_an_error_of_the_ai_service_after_a_click_keeps_the_account_made_and_the_steps(tmp_path: Path) -> None:
    first = [tool_call("finish_form", status="ready", summary="filled", submit_selector="#send", made_account=True)]
    model = ScriptedModel(typed(), first, UNCHANGED, slow_down(status=402))
    outcome = run(model, ScriptedBrowser({"#send": SUBMIT}), tmp_path / "proof.png")
    assert (outcome.status, outcome.made_account, outcome.steps) == ("unconfirmed", True, 2)


class WontClose(ScriptedServer):
    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_close":
            raise ConnectionError("the server went away")
        return await super().call_tool(name, arguments)


def test_a_browser_that_fails_to_close_changes_no_outcome(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    scripted_server(monkeypatch, WontClose({"#send": SUBMIT}))
    outcome = asyncio.run(apply_to_job(ScriptedModel(ready(), VERIFIED), "m", JOB, "cv", "answers", tmp_path / "cv.pdf", tmp_path, tmp_path / "profile"))  # type: ignore[arg-type]
    assert outcome.status == "submitted"


def test_a_browser_that_fails_to_close_does_not_lose_where_the_sign_in_ended(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    scripted_server(monkeypatch, WontClose(page={"url": "", "text": ""}))

    async def wait() -> None:
        return None

    assert asyncio.run(sign_in(tmp_path / "browser-profile", tmp_path, wait, MAIL)) == MAIL


def server_that(monkeypatch: pytest.MonkeyPatch, grouped: bool, ends_badly: bool) -> None:
    """A browser server for _server: its errors come out wrapped in a group when `grouped`; when `ends_badly`, ending it fails."""

    @asynccontextmanager
    async def client(*_a: Any, **_o: Any) -> AsyncIterator[tuple[None, None]]:
        try:
            yield None, None
        except Exception as error:
            if grouped:
                raise ExceptionGroup("tasks", [error]) from error
            raise
        if ends_badly:
            broken = ConnectionError("broke while ending")
            raise ExceptionGroup("tasks", [broken]) if grouped else broken

    monkeypatch.setattr(apply_module, "stdio_client", client)
    monkeypatch.setattr(apply_module, "ClientSession", lambda *_a: _Started())


@pytest.mark.parametrize("grouped", [False, True])
def test_an_error_while_the_server_ends_after_the_work_is_over_is_not_raised(grouped: bool, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    server_that(monkeypatch, grouped, ends_badly=True)

    async def work() -> str:
        async with apply_module._server(tmp_path, tmp_path):
            return "done"

    assert asyncio.run(work()) == "done"


@pytest.mark.parametrize("grouped", [False, True])
def test_an_error_of_the_work_comes_out_of_the_server_as_itself(grouped: bool, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    server_that(monkeypatch, grouped, ends_badly=False)

    async def work() -> None:
        async with apply_module._server(tmp_path, tmp_path):
            raise ValueError("the real cause")

    with pytest.raises(ValueError, match="the real cause"):
        asyncio.run(work())


@pytest.mark.parametrize(
    "after",
    [
        tool_call("finish_form", call_id="b", status="ready", summary="again", submit_selector="#next"),
        tool_call("browser_click", call_id="b", selector="#next"),
    ],
)
def test_a_call_asked_in_the_same_turn_after_finish_form_is_not_done(after: Any, tmp_path: Path) -> None:
    browser = ScriptedBrowser({"#send": SUBMIT, "#next": SUBMIT})
    model = Snapshots([*ready(), after], UNCHANGED, give_up())
    run(model, browser, tmp_path / "proof.png")
    assert browser.clicks() == ["#send"]
    assert tool_answers(model.seen[-1])[1] == apply_module.ASKED_TOO_SOON


def dialog(number: int, message: str, kind: str = "confirm", answered: str = "cancel") -> dict[str, Any]:
    """A dialog as browser_status gives it."""
    return {"id": number, "kind": kind, "message": message, "answered": answered}


class Dialogs(ScriptedBrowser):
    """A page that had said `earlier` before any click, and says the next of `per_click` in dialogs at each one."""

    def __init__(self, *per_click: list[dict[str, Any]], earlier: tuple[dict[str, Any], ...] = ()) -> None:
        super().__init__({"#send": SUBMIT}, page={"url": "https://u/apply", "text": "the form"})
        self.said, self.per_click = list(earlier), list(per_click)

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        if name == "browser_status":
            self.calls.append((name, arguments or {}))
            return SimpleNamespace(isError=False, content=[SimpleNamespace(text="open")], structuredContent={"dialogs": list(self.said)})
        if name == "browser_click" and self.per_click:
            self.said += self.per_click.pop(0)
        return await super().call_tool(name, arguments)


SEND_IT = "Send your application?"


def test_the_verifying_model_gets_what_a_dialog_said_after_the_click_and_nothing_from_before(tmp_path: Path) -> None:
    said = [dialog(2, "Thank you,\n we have it.", "alert", "ok"), dialog(3, SEND_IT), dialog(4, "Keep your data?", answered="ok")]
    model = ScriptedModel(ready(), VERIFIED)
    run(model, Dialogs(said, earlier=(dialog(1, "Accept cookies?"),)), tmp_path / "proof.png")
    [text] = judged(model)
    assert 'A dialog said: "Thank you, we have it."' in text
    assert 'A dialog asked: "Send your application?", and got Cancel.' in text
    assert 'A dialog asked: "Keep your data?", and got OK.' in text
    assert "Accept cookies?" not in text


def test_a_question_that_got_cancel_is_put_to_the_model_and_the_same_control_clicked_again_sends(tmp_path: Path) -> None:
    browser = Dialogs([dialog(1, SEND_IT)], [dialog(2, SEND_IT, answered="ok")])
    model = Snapshots(ready(), verdict("asks_more", "a question before the send"), ready(), VERIFIED)
    outcome = run(model, browser, tmp_path / "proof.png")
    assert outcome.status == "submitted" and browser.clicks() == ["#send", "#send"]
    [answer] = tool_answers(model.seen[-2])
    assert answer.endswith(apply_module.SAY_YES % SEND_IT) and "the same control" in answer
    names = [name for name, _ in browser.calls]
    first, second = [at for at, name in enumerate(names) if name == "browser_click"]
    assert "browser_snapshot" in names[first:second]


def test_of_two_questions_in_one_click_the_one_that_got_cancel_is_named(tmp_path: Path) -> None:
    browser = Dialogs([dialog(1, "Is your phone right?", answered="ok"), dialog(2, SEND_IT)])
    model = Snapshots(ready(), verdict("asks_more"), give_up())
    run(model, browser, tmp_path / "proof.png")
    [answer] = tool_answers(model.seen[-1])
    assert answer.endswith(apply_module.SAY_YES % SEND_IT) and "phone" not in answer


@pytest.mark.parametrize("said", [dialog(1, "Fill in your phone.", "alert", "ok"), dialog(1, SEND_IT, answered="ok")])
def test_an_alert_or_a_question_that_got_ok_asks_the_model_to_look_and_takes_no_snapshot(said: dict[str, Any], tmp_path: Path) -> None:
    browser = Dialogs([said])
    model = Snapshots(ready(), verdict("asks_more"), give_up())
    run(model, browser, tmp_path / "proof.png")
    assert tool_answers(model.seen[-1])[0].endswith(apply_module.LOOK)
    assert "browser_snapshot" not in [name for name, _ in browser.calls]


@pytest.mark.parametrize("state", ["none", None, {"typing": {"state": "idle"}}])
def test_a_server_that_keeps_no_dialogs_changes_nothing(state: Any, tmp_path: Path) -> None:
    class Older(ScriptedBrowser):
        async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
            result = await super().call_tool(name, arguments)
            if name == "browser_status" and state != "none":
                result.structuredContent = state
            return result

    browser = Older({"#send": SUBMIT})
    model = Snapshots(ready(), verdict("asks_more"), give_up())
    outcome = run(model, browser, tmp_path / "proof.png")
    assert (outcome.status, outcome.reason) == ("blocked", "other") and browser.clicks() == ["#send"]
    assert tool_answers(model.seen[-1])[0].endswith(apply_module.LOOK)
    assert "browser_snapshot" not in [name for name, _ in browser.calls] and "dialog" not in judged(model)[0]


def served(text: str, typing: dict[str, Any] | None = None, error: bool = False) -> Any:
    """An answer of the browser server: its sentence, and its typing as structured content when it gives one."""
    state = None if typing is None else {"typing": {"state": "idle", "selector": None, "done": None, "total": None, "kept": None, **typing}}
    return CallToolResult(content=[TextContent(type="text", text=text)], structuredContent=state, isError=error)


class Server:
    """A browser server that answers each tool with the next of its scripted answers (the last one stays)."""

    def __init__(self, **scripts: list[Any]) -> None:
        self.scripts = scripts
        self.calls: list[tuple[str, dict[str, Any]]] = []

    async def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        self.calls.append((name, arguments or {}))
        script = self.scripts[name]
        return script.pop(0) if len(script) > 1 else script[0]

    def named(self, name: str) -> int:
        return sum(call == name for call, _ in self.calls)


TYPING = {"state": "typing", "selector": "#cover", "total": 2000}
TYPED = {"state": "finished", "selector": "#cover", "done": 2000, "total": 2000, "kept": 1990}


@pytest.fixture
def no_pause(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "TYPING_POLL_S", 0)


def fill_with(server: Server, *steps: list[Any]) -> Snapshots:
    model = Snapshots(*steps, ready())
    asyncio.run(fill_form(apply_module._Patient(server), [], model, "m", "the brief"))  # type: ignore[arg-type]
    return model


@pytest.mark.usefixtures("no_pause")
def test_a_typing_that_outlives_the_call_is_waited_for_and_the_model_hears_once_that_it_ended() -> None:
    server = Server(
        browser_type=[served("still typing into #cover", TYPING)],
        browser_status=[served("typing", {**TYPING, "done": 10}), served("typing", {**TYPING, "done": 900}), served("finished", TYPED)],
    )
    model = fill_with(server, [tool_call("browser_type", selector="#cover", text="x" * 2000)])
    assert server.named("browser_type") == 1 and server.named("browser_status") == 3
    answers = tool_answers(model.seen[-1])
    assert len(answers) == 1 and "finished typing into #cover" in answers[0] and "1990 of 2000 characters" in answers[0]
    assert len(model.seen) == 2  # the model was asked twice: before the call, and after its one answer


@pytest.mark.usefixtures("no_pause")
def test_an_action_refused_while_typing_waits_for_the_end_and_is_asked_again_once() -> None:
    refusal = served("the browser is still typing into #cover", error=True)
    server = Server(
        browser_click=[refusal, served("clicked #next")],
        browser_status=[served("typing", TYPING), served("typing", TYPING), served("finished", TYPED)],
    )
    model = fill_with(server, [tool_call("browser_click", selector="#next")])
    assert server.named("browser_click") == 2
    answers = tool_answers(model.seen[-1])
    assert len(answers) == 1 and "1990 of 2000" in answers[0] and "clicked #next" in answers[0]


@pytest.mark.usefixtures("no_pause")
def test_a_refusal_that_still_stands_after_the_wait_is_not_asked_a_third_time() -> None:
    refusal = served("the browser is still typing into #cover", TYPING, error=True)
    server = Server(browser_type=[refusal], browser_status=[served("finished", TYPED)])
    result = asyncio.run(apply_module._Patient(server).call_tool("browser_type", {"selector": "#a", "text": "b"}))  # type: ignore[arg-type]
    assert result.isError and server.named("browser_type") == 2


def test_the_wait_ends_at_its_ceiling_with_the_servers_last_status_as_it_is(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(apply_module, "TYPING_POLL_S", 0)
    monkeypatch.setattr(apply_module, "TYPING_MAX_S", 0.05)
    last = served("typing on", {**TYPING, "done": 3})
    server = Server(browser_type=[served("still typing", TYPING)], browser_status=[last])
    result = asyncio.run(apply_module._Patient(server).call_tool("browser_type", {"selector": "#cover", "text": "x"}))  # type: ignore[arg-type]
    assert result is last and server.named("browser_status") > 1


def test_the_ceiling_is_the_characters_at_a_slow_pace_and_a_margin_and_never_more_than_the_cap() -> None:
    patient = apply_module._Patient(Server(browser_status=[served("done", TYPED)]))  # type: ignore[arg-type]
    told: list[str] = []
    patient.on_wait = told.append
    asyncio.run(patient._until_ended({**TYPING, "total": 100}, None))
    asyncio.run(patient._until_ended({**TYPING, "total": 5000}, None))
    assert "at most 110s" in told[0] and f"at most {apply_module.TYPING_MAX_S:.0f}s" in told[2]


@pytest.mark.usefixtures("no_pause")
def test_a_typing_that_stopped_is_said_so_with_no_number_invented() -> None:
    stopped = served("stopped", {**TYPING, "state": "stopped"})
    server = Server(browser_type=[served("still typing", TYPING)], browser_status=[stopped])
    result = asyncio.run(apply_module._Patient(server).call_tool("browser_type", {"selector": "#cover", "text": "x"}))  # type: ignore[arg-type]
    assert "stopped before it finished" in result.content[0].text and "of 2000" not in result.content[0].text


def test_a_type_that_finished_within_the_call_and_other_errors_pass_through_untouched() -> None:
    quick = served("all 5 characters are in", {"state": "idle"})
    broken = served("no such selector", error=True)
    server = Server(browser_type=[quick], browser_click=[broken], browser_status=[served("ok", {"state": "idle"})])
    patient = apply_module._Patient(server)  # type: ignore[arg-type]
    assert asyncio.run(patient.call_tool("browser_type", {"selector": "#a", "text": "hello"})) is quick
    assert asyncio.run(patient.call_tool("browser_click", {"selector": "#b"})) is broken
    assert server.named("browser_type") == 1 and server.named("browser_click") == 1


def test_a_server_that_gives_no_typing_state_is_left_alone() -> None:
    plain = SimpleNamespace(isError=False, content=[SimpleNamespace(text="still typing into #x")])
    server = Server(browser_type=[plain])
    assert asyncio.run(apply_module._Patient(server).call_tool("browser_type", {}))  is plain  # type: ignore[arg-type]
    assert server.named("browser_status") == 0


@pytest.mark.usefixtures("no_pause")
def test_the_trace_says_the_wait_in_two_lines_and_not_every_poll(tmp_path: Path) -> None:
    server = Server(browser_type=[served("still typing", TYPING)], browser_status=[served("t", TYPING), served("t", TYPING), served("f", TYPED)])
    traced = apply_module._Traced(apply_module._Patient(server), tmp_path / "trace.log", ())  # type: ignore[arg-type]
    asyncio.run(traced.call_tool("browser_type", {"selector": "#cover", "text": "x"}))
    lines = (tmp_path / "trace.log").read_text(encoding="utf-8").splitlines()
    assert server.named("browser_status") == 3
    assert [line for line in lines if "browser_status" in line] == []
    assert len([line for line in lines if "typing" in line and "-> " not in line and "<- " not in line]) == 2
