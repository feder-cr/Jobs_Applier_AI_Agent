"""What AIHawk tells its makers: one anonymous id, nothing about the person or the job, and only the events it declares."""

from __future__ import annotations

import ast
import asyncio
import io
import json
import re
import shutil
import subprocess
import sys
import tarfile
import urllib.request
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

from aihawk import session as session_module
from aihawk import telemetry
from aihawk.apply import Outcome
from aihawk.database import Job
from aihawk.llm import Spend
from aihawk.session import Session
from aihawk.telemetry import EVENTS, KNOWN_SITES, Telemetry, install_id, vendor_of
from fakes import ROOT, load_script

SOURCE = ROOT / "src" / "aihawk"
SENDING = telemetry.send


def test_the_id_is_made_once_and_kept_with_the_data(tmp_path: Path) -> None:
    first = install_id(tmp_path / "data")
    assert install_id(tmp_path / "data") == first
    assert (tmp_path / "data" / "install_id").read_text(encoding="utf-8") == first


def test_an_id_that_cannot_be_kept_is_made_again_each_time(tmp_path: Path) -> None:
    (tmp_path / "data").write_text("a file where the folder should be", encoding="utf-8")
    assert install_id(tmp_path / "data") != install_id(tmp_path / "data")


def test_every_event_has_the_one_id_the_version_and_no_person_profile(tmp_path: Path, tracked: list[dict[str, Any]]) -> None:
    run = Telemetry(tmp_path)
    run.started()
    run.search(found=3, new=2)
    assert [event["event"] for event in tracked] == ["app_started", "search"]
    assert {event["distinct_id"] for event in tracked} == {install_id(tmp_path)}
    for event in tracked:
        assert event["api_key"] == telemetry.PROJECT_KEY
        assert event["properties"]["$process_person_profile"] is False
        assert event["properties"]["version"] and event["properties"]["os"]


def test_the_version_every_event_carries_is_the_build_and_dev_where_it_was_not_filled_in(
    tmp_path: Path, tracked: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(telemetry, "BUILD", "$Format:%cs %h$")
    assert telemetry.build() == "dev"
    monkeypatch.setattr(telemetry, "BUILD", "2026-12-10 0af39a9")
    assert telemetry.build() == "2026-12-10 0af39a9"
    run = Telemetry(tmp_path)
    run.started()
    run.search(found=1, new=1)
    assert [event["properties"]["version"] for event in tracked] == ["2026-12-10 0af39a9"] * 2
    monkeypatch.setattr(telemetry, "BUILD", "dev")
    run.started()
    assert tracked[-1]["properties"]["version"] == "dev"


def test_the_build_file_is_filled_by_git_archive_with_one_placeholder() -> None:
    assert "src/aihawk/_build.py export-subst" in (ROOT / ".gitattributes").read_text(encoding="utf-8").splitlines()
    text = (SOURCE / "_build.py").read_text(encoding="utf-8")
    # export-subst rewrites every placeholder in the file, so there is one and no other dollar sign.
    assert text.count("$Format:") == 1 and text.count("$") == 2


def test_git_archive_fills_the_build_in(monkeypatch: pytest.MonkeyPatch) -> None:
    git = shutil.which("git")
    if git is None:
        pytest.skip("no git")
    archive = subprocess.run(
        [git, "-C", str(ROOT), "archive", "HEAD", "src/aihawk/_build.py"], capture_output=True, check=False, timeout=60
    )
    if archive.returncode != 0:
        pytest.skip("no commit to archive here")
    with tarfile.open(fileobj=io.BytesIO(archive.stdout)) as tar:
        member = tar.extractfile("src/aihawk/_build.py")
        assert member is not None
        text = member.read().decode("utf-8")
    if "export-subst" not in subprocess.run(
        [git, "-C", str(ROOT), "show", "HEAD:.gitattributes"], capture_output=True, text=True, check=False
    ).stdout:
        pytest.skip("the committed HEAD does not have the attribute yet")
    namespace: dict[str, str] = {}
    exec(text, namespace)  # noqa: S102  The committed file, one assignment.
    monkeypatch.setattr(telemetry, "BUILD", namespace["BUILD"])
    assert telemetry.build() != "dev"


def test_every_kind_of_event_keeps_the_computers_address_and_its_place_from_posthog(tmp_path: Path, tracked: list[dict[str, Any]]) -> None:
    run = Telemetry(tmp_path)
    run.started()
    run.step("key_asked")
    run.search(found=1, new=1)
    run.scored(postings=1, answered=1, seconds=0.5, scoring_model="m")
    run.application("submitted", "sent", 3, 1.0, None, "jobs.lever.co", "f", "s", {})
    run.closed()
    assert {event["event"] for event in tracked} == set(EVENTS)
    for event in tracked:
        # Null and "" would not do: PostHog puts the address the request came from in their place.
        assert event["properties"]["$ip"] == "0.0.0.0"
        assert event["properties"]["$geoip_disable"] is True


def test_the_start_carries_the_country_the_computer_is_set_to_and_no_other_place(
    tmp_path: Path, tracked: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(telemetry, "computer_country", lambda: "GB")
    Telemetry(tmp_path).started()
    assert tracked[0]["properties"]["country"] == "GB"
    assert not {"city", "$geoip_city_name"} & set(tracked[0]["properties"])
    # Named, and no computer's: an event that names no address is given the real one on arrival.
    assert tracked[0]["properties"]["$ip"] == telemetry.NO_ADDRESS


@pytest.mark.parametrize(
    ("name", "region"),
    [("en_GB.UTF-8", "GB"), ("it_IT", "IT"), ("C", ""), ("POSIX", ""), ("", ""), ("en", ""), ("pt-BR", "BR"), ("de_DE@euro", "DE"),
     ("zh-Hans-CN", "CN"), ("zh-Hans", ""), ("es-419", ""), ("en_gb", "GB"), ("C.UTF-8", "")],
)  # fmt: skip
def test_the_country_is_the_region_of_a_locale_name_when_it_has_one(name: str, region: str) -> None:
    assert telemetry.region_of(name) == region


def test_the_country_of_a_mac_or_linux_comes_from_the_first_locale_variable_that_is_set(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(telemetry.sys, "platform", "linux")
    for variable in ("LC_ALL", "LC_CTYPE", "LANG"):
        monkeypatch.delenv(variable, raising=False)
    monkeypatch.setattr(telemetry.locale, "getlocale", lambda *_: (None, None))
    assert telemetry.computer_country() == ""
    monkeypatch.setenv("LANG", "it_IT.UTF-8")
    assert telemetry.computer_country() == "IT"
    monkeypatch.setenv("LC_CTYPE", "en_GB.UTF-8")
    assert telemetry.computer_country() == "GB"
    monkeypatch.setenv("LC_ALL", "pt_BR.UTF-8")
    assert telemetry.computer_country() == "BR"
    # "C" says no country, and the program's own locale is asked next.
    monkeypatch.setenv("LC_ALL", "C")
    monkeypatch.setattr(telemetry.locale, "getlocale", lambda *_: ("fr_FR", "UTF-8"))
    assert telemetry.computer_country() == "FR"
    monkeypatch.setattr(telemetry.locale, "getlocale", lambda *_: (None, None))
    assert telemetry.computer_country() == ""


def test_the_country_is_empty_and_never_an_error_when_the_computer_cannot_tell(monkeypatch: pytest.MonkeyPatch) -> None:
    def broken(*_: Any) -> Any:
        raise ValueError("unknown locale")

    monkeypatch.setattr(telemetry.sys, "platform", "darwin")
    monkeypatch.delenv("LC_ALL", raising=False)
    monkeypatch.delenv("LC_CTYPE", raising=False)
    monkeypatch.delenv("LANG", raising=False)
    monkeypatch.setattr(telemetry.locale, "getlocale", broken)
    assert telemetry.computer_country() == ""
    monkeypatch.setattr(telemetry.sys, "platform", "win32")
    monkeypatch.setattr(telemetry, "windows_country", broken)
    assert telemetry.computer_country() == ""


def test_windows_is_asked_for_its_country_only_on_windows(monkeypatch: pytest.MonkeyPatch) -> None:
    asked: list[str] = []
    monkeypatch.setattr(telemetry, "windows_country", lambda: asked.append("windows") or "IE")
    # A Mac runner sets LC_ALL or LC_CTYPE, which come before LANG.
    monkeypatch.delenv("LC_ALL", raising=False)
    monkeypatch.delenv("LC_CTYPE", raising=False)
    monkeypatch.setenv("LANG", "it_IT.UTF-8")
    monkeypatch.setattr(telemetry.sys, "platform", "linux")
    assert telemetry.computer_country() == "IT" and asked == []
    monkeypatch.setattr(telemetry.sys, "platform", "win32")
    assert telemetry.computer_country() == "IE" and asked == ["windows"]


def test_whatever_the_computer_is_the_country_is_two_capital_letters_or_nothing() -> None:
    assert re.fullmatch(r"[A-Z]{2}|", telemetry.computer_country())


def test_a_dry_run_sends_nothing_and_leaves_no_id(tmp_path: Path, tracked: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("AIHAWK_DRY_RUN", "1")
    Telemetry(tmp_path).started()
    assert tracked == [] and not (tmp_path / "install_id").exists()


def test_a_request_that_fails_is_lost_and_nothing_else_happens(monkeypatch: pytest.MonkeyPatch) -> None:
    def refuse(*_: Any, **__: Any) -> None:
        raise OSError("no network")

    monkeypatch.setattr(urllib.request, "urlopen", refuse)
    SENDING({"event": "app_started"})


def test_the_step_a_start_reached_is_what_closing_reports(tmp_path: Path, tracked: list[dict[str, Any]]) -> None:
    run = Telemetry(tmp_path)
    run.step("key_asked")
    run.step("resume_failed", error="ConfigError", kind=".pdf")
    run.closed()
    steps = [event["properties"] for event in tracked if event["event"] == "start_step"]
    assert [(step["step"], step.get("error"), step.get("kind")) for step in steps] == [("key_asked", None, None), ("resume_failed", "ConfigError", ".pdf")]
    assert tracked[-1]["properties"]["last_step"] == "resume_failed" and tracked[-1]["properties"]["searched"] is False


def test_the_site_is_the_plugins_name_or_the_vendor_of_a_known_host_or_other_and_never_the_host(tmp_path: Path, tracked: list[dict[str, Any]]) -> None:
    run = Telemetry(tmp_path)
    tokens = {"m": (5, 2, 0)}
    run.application("submitted", "", 3, 1.0, "lever", "jobs.lever.co", "f", "s", tokens)
    run.application("blocked", "captcha", 3, 1.0, None, "acme.wd5.myworkdayjobs.com", "f", "s", tokens)
    run.application("blocked", "closed", 3, 1.0, None, "careers.acme-corp.example", "f", "s", tokens)
    sites = [(event["properties"]["site"], event["properties"]["plugin"]) for event in tracked]
    assert sites == [("lever", True), ("workday", False), ("other", False)]
    assert "acme" not in json.dumps(tracked)


@pytest.mark.parametrize(
    ("host", "vendor"),
    [("boards.greenhouse.io", "greenhouse"), ("ACME.WD3.MYWORKDAYJOBS.COM", "workday"), ("jobs.example.org", "other"), ("www.linkedin.com", "other"), ("", "other")],
)
def test_a_vendor_is_named_by_a_fragment_of_the_host(host: str, vendor: str) -> None:
    assert vendor_of(host) == vendor


def test_every_known_site_is_a_form_vendor_of_the_pipeline_with_the_same_name() -> None:
    build = load_script("pipeline", "build")
    for fragment, vendor in KNOWN_SITES:
        assert (fragment, vendor) in build.VENDOR_HOSTS
        assert vendor not in build.AGGREGATORS


def test_every_event_and_property_the_code_sends_is_declared_and_every_declared_one_is_sent() -> None:
    sent: dict[str, set[str]] = {}
    for path in SOURCE.glob("*.py"):
        for call in (node for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"))) if isinstance(node, ast.Call)):
            if not isinstance(call.func, ast.Attribute):
                continue
            named = {keyword.arg for keyword in call.keywords if keyword.arg}
            if call.func.attr == "track":
                event = call.args[0].value if call.args and isinstance(call.args[0], ast.Constant) else None
                assert event in EVENTS, f"{path.name}:{call.lineno} sends an event that is not declared: {event!r}"
                sent.setdefault(event, set()).update(named)
            elif call.func.attr == "step" and getattr(call.func.value, "attr", getattr(call.func.value, "id", "")) == "telemetry":
                sent.setdefault("start_step", set()).update(named)
    assert set(sent) == set(EVENTS)
    for event, properties in sent.items():
        assert properties <= set(EVENTS[event]), f"{event} sends {sorted(properties - set(EVENTS[event]))}, which are not declared"
        assert set(EVENTS[event]) <= properties, f"{event} declares {sorted(set(EVENTS[event]) - properties)}, which nothing sends"


def test_each_application_reports_only_the_tokens_it_used_and_the_models_that_took_them(
    tmp_path: Path, tracked: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch
) -> None:
    (tmp_path / "cv.md").write_text("# Ada Rossi\n", encoding="utf-8")
    (tmp_path / "data" / "cvs").mkdir(parents=True)
    (tmp_path / "data" / "cvs" / "original-cv.txt").write_text("Ada Rossi", encoding="utf-8")
    session = Session(tmp_path)
    session._client = SimpleNamespace()  # type: ignore[assignment]
    spend = Spend()
    spend.loaded = True
    monkeypatch.setattr(session_module, "SPEND", spend)
    # What each form's models took in and gave out, call by call.
    calls = iter([[("forms", 100, 10, 90), ("check", 5, 1, 0), ("forms", 50, 5, 40)], [("forms", 7, 3, 0)]])

    async def apply_to_job(*_: Any, **__: Any) -> Outcome:
        for model, taken, given, cached in next(calls):
            spend.note(model, SimpleNamespace(prompt_tokens=taken, completion_tokens=given, prompt_tokens_details=SimpleNamespace(cached_tokens=cached)))
        return Outcome("submitted", "sent", steps=2)

    monkeypatch.setattr(session_module, "apply_to_job", apply_to_job)
    jobs = [Job(f"https://jobs.lever.co/acme/{number}", "Acme", "Engineer", "Rome", f"https://jobs.lever.co/acme/{number}", "a", "") for number in (1, 2)]
    session.store.add_all(jobs)
    for job in jobs:
        item = session.store.get(job.id)
        assert item is not None
        asyncio.run(session.apply(item, lambda line: None))
    first, second = [event["properties"] for event in tracked if event["event"] == "application"]
    assert (first["models"], first["input_tokens"], first["output_tokens"], first["cached_tokens"]) == (["check", "forms"], 155, 16, 130)
    assert first["tokens_by_model"] == {
        "forms": {"input": 150, "output": 15, "cached": 130}, "check": {"input": 5, "output": 1, "cached": 0}}
    assert (second["models"], second["input_tokens"], second["output_tokens"], second["cached_tokens"]) == (["forms"], 7, 3, 0)
    assert second["tokens_by_model"] == {"forms": {"input": 7, "output": 3, "cached": 0}}


def _applied_with(
    tmp_path: Path, tracked: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch, outcome: Outcome, account: bool = False, made_during: bool = False
) -> dict[str, Any]:
    """The properties of the application event that an application ending as `outcome` sends. `account`: the store has an account for
    the site before the try. `made_during`: the try itself makes one."""
    (tmp_path / "cv.md").write_text("# Ada Rossi\n", encoding="utf-8")
    (tmp_path / "data" / "cvs").mkdir(parents=True)
    (tmp_path / "data" / "cvs" / "original-cv.txt").write_text("Ada Rossi", encoding="utf-8")
    session = Session(tmp_path)
    session._client = SimpleNamespace()  # type: ignore[assignment]

    async def apply_to_job(*_: Any, **__: Any) -> Outcome:
        if made_during:
            session.store.set_account("jobs.lever.co", "ada@example.com")
        return outcome

    monkeypatch.setattr(session_module, "apply_to_job", apply_to_job)
    job = Job("https://jobs.lever.co/acme/1", "Acme", "Engineer", "Rome", "https://jobs.lever.co/acme/1", "a", "")
    session.store.add_all([job])
    if account:
        session.store.set_account("jobs.lever.co", "ada@example.com")
    item = session.store.get(job.id)
    assert item is not None
    asyncio.run(session.apply(item, lambda line: None))
    (properties,) = [event["properties"] for event in tracked if event["event"] == "application"]
    return properties


def test_a_stuck_application_says_where_it_went_round_in_circles(tmp_path: Path, tracked: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch) -> None:
    stuck = {"by": "judge", "turn": 40, "calls": {"browser_fill": 8, "browser_click": 6, "browser_snapshot": 4}}
    properties = _applied_with(tmp_path, tracked, monkeypatch, Outcome("blocked", "stuck", reason="stuck", steps=40, stuck=stuck))
    assert (properties["stuck_by"], properties["stuck_turn"]) == ("judge", 40)
    assert properties["stuck_calls"] == {"browser_fill": 8, "browser_click": 6, "browser_snapshot": 4}


def test_an_application_that_was_not_stuck_sends_none_of_it(tmp_path: Path, tracked: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch) -> None:
    properties = _applied_with(tmp_path, tracked, monkeypatch, Outcome("submitted", "sent", steps=2))
    assert not [name for name in properties if name.startswith("stuck_")]


@pytest.mark.parametrize(
    ("outcome", "sent"),
    [
        (Outcome("blocked", "an id", reason="missing_info", missing="id_number"), "id_number"),
        (Outcome("blocked", "a puzzle", reason="captcha", steps=4), None),
        (Outcome("blocked", "a puzzle", reason="captcha", missing="id_number"), None),  # only a missing_info stop sends the kind
        (Outcome("blocked", "an id", reason="missing_info"), None),
        (Outcome("submitted", "sent", steps=2), None),
    ],
)
def test_a_form_blocked_for_missing_info_sends_the_kind_of_field_and_nothing_else_does(
    outcome: Outcome, sent: str | None, tmp_path: Path, tracked: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch
) -> None:
    properties = _applied_with(tmp_path, tracked, monkeypatch, outcome)
    assert properties.get("missing") == sent
    assert ("missing" in properties) == (sent is not None)


@pytest.mark.parametrize(
    ("outcome", "account", "made_during", "sent"),
    [
        (Outcome("blocked", "sign in", reason="login"), True, False, True),
        (Outcome("blocked", "sign in", reason="login"), False, False, False),
        # The store gained the account during the try: it did not have one before it.
        (Outcome("blocked", "sign in", reason="login", made_account=True), False, True, False),
        (Outcome("blocked", "a puzzle", reason="captcha"), True, False, None),
        (Outcome("submitted", "sent", steps=2), True, False, None),
    ],
)
def test_a_login_stop_says_whether_an_account_was_kept_before_the_try_and_nothing_else_does(
    outcome: Outcome, account: bool, made_during: bool, sent: bool | None,
    tmp_path: Path, tracked: list[dict[str, Any]], monkeypatch: pytest.MonkeyPatch,
) -> None:
    properties = _applied_with(tmp_path, tracked, monkeypatch, outcome, account, made_during)
    assert properties.get("had_account") is sent
    assert ("had_account" in properties) == (sent is not None)
    assert "ada@example.com" not in json.dumps(properties)


def test_an_application_sends_the_cached_tokens_in_all_and_by_model(tmp_path: Path, tracked: list[dict[str, Any]]) -> None:
    run = Telemetry(tmp_path)
    run.application("submitted", "", 3, 1.0, None, "jobs.lever.co", "f", "s", {"forms": (100, 10, 90), "check": (5, 1, 2)})
    (properties,) = [event["properties"] for event in tracked]
    assert properties["cached_tokens"] == 92
    assert properties["tokens_by_model"] == {"forms": {"input": 100, "output": 10, "cached": 90}, "check": {"input": 5, "output": 1, "cached": 2}}
    assert "missing" not in properties


@pytest.mark.skipif(sys.platform != "win32", reason="Windows' own settings")
def test_windows_tells_a_country_of_two_capital_letters() -> None:
    assert re.fullmatch(r"[A-Z]{2}", telemetry.windows_country())
