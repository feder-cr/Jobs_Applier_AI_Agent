"""The commands: what each prints and to where, how each ends, and that nothing is sent, bought or answered without the person's yes."""

from __future__ import annotations

import base64
import json
import os
import sqlite3
import sys
from collections.abc import Callable
from pathlib import Path
from types import SimpleNamespace
from typing import Any
from urllib.parse import parse_qs, urlsplit

import httpx
import pytest
from click.testing import CliRunner, Result

from aihawk import api, cli, shapes
from aihawk.api import ApiError
from aihawk.chatgpt import ChatGpt
from aihawk.config import Config
from aihawk.store import Store
from fake_api import ADDRESS, CODE, KEY, PDF, FakeApi, field, message
from fake_claude import FakeClaude
from fake_openai import FakeOpenAi
from fakes import ROOT
from terminal import CTRL_C, Terminal

DOWN = httpx.ConnectError("no route")
APPROVE = "/applications/app_1/review/approve"
Command = Callable[..., Result]


@pytest.fixture
def aihawk(home: Path, monkeypatch: pytest.MonkeyPatch) -> Command:
    """Runs a command as a script does: with no terminal, unless the test says there is one, and what the person types."""
    monkeypatch.setattr(cli, "default_home", lambda: home)
    monkeypatch.setattr(cli, "EVERY", 0.0)

    def run(*args: str, person: bool = False, types: str = "") -> Result:
        monkeypatch.setattr(cli, "attended", lambda: person)
        result = CliRunner().invoke(cli.main, args, input=types)
        assert KEY not in result.output, "the key was printed"
        assert result.exception is None or isinstance(result.exception, SystemExit), result.exc_info
        return result

    return run


def printed(result: Result) -> Any:
    """The JSON on stdout, which must be all there is on it."""
    assert result.exit_code == 0, result.output
    return json.loads(result.stdout)


# Alone, and with a resume.


@pytest.fixture
def app_opened(monkeypatch: pytest.MonkeyPatch) -> list[Any]:
    from aihawk import tui

    seen: list[Any] = []
    monkeypatch.setattr(tui, "AIHawk", lambda workspace, resume: SimpleNamespace(run=lambda: seen.append((workspace, resume))))
    return seen


def test_alone_it_opens_the_app_and_a_file_opens_it_with_that_resume(aihawk: Command, home: Path, tmp_path: Path, app_opened: list[Any]) -> None:
    resume = tmp_path / "Jane-Doe.pdf"
    resume.write_bytes(b"%PDF-1.4")
    assert aihawk().exit_code == 0 and aihawk(str(resume)).exit_code == 0
    assert app_opened == [(home.resolve(), None), (home.resolve(), resume.resolve())]


def test_a_word_that_is_neither_a_command_nor_a_file_is_a_wrong_use(aihawk: Command, app_opened: list[Any]) -> None:
    result = aihawk("aply")
    assert result.exit_code == 2 and "There is no command and no file called 'aply'." in result.stderr and app_opened == []


def test_the_help_names_every_command_and_each_has_its_own(aihawk: Command) -> None:
    listed = aihawk("--help").stdout
    names = ["account", "answer", "applications", "apply", "buy", "connect", "inbox", "job", "jobs", "link", "login", "logout", "mail", "profile", "resume", "review", "web"]
    assert sorted(cli.main.commands) == names
    for name in names:
        assert f"\n  {name} " in listed and aihawk(name, "--help").exit_code == 0


def test_every_command_and_option_is_in_the_docs() -> None:
    text = (Path(__file__).parents[1] / "docs" / "cli.md").read_text(encoding="utf-8")
    for name, command in cli.main.commands.items():
        assert f"`aihawk {name}" in text, name
        for option in command.params:
            for flag in option.opts if option.param_type_name == "option" else ():
                assert f"`{flag}" in text or f" {flag}" in text, f"{name} {flag}"


def test_the_docs_name_every_field_the_json_has() -> None:
    text = (Path(__file__).parents[1] / "docs" / "cli.md").read_text(encoding="utf-8")
    for shape in (shapes.Account, shapes.Profile, shapes.Details, shapes.Search, shapes.Resume, shapes.Mail, shapes.JobPage, shapes.JobDetail, shapes.ApplyResult,
                  shapes.ApplyOutcome, shapes.ApplicationPage, shapes.ApplicationDetail, shapes.Question, shapes.Review, shapes.ReviewField, shapes.StartedPurchase):  # fmt: skip
        for name in shape.__annotations__.keys() - {"tailoredResume"}:
            assert f"`{name}`" in text or f'"{name}"' in text or f"{name}`" in text, f"{shape.__name__}.{name}"


# How a command ends.


@pytest.mark.parametrize("args", [("account",), ("jobs",), ("apply", "lst_0"), ("review", "app_1"), ("logout",), ("buy", "100")])
def test_with_nobody_signed_in_every_command_that_needs_it_ends_with_3(aihawk: Command, home: Path, fake: FakeApi, args: tuple[str, ...]) -> None:
    (home / "account").unlink()
    result = aihawk(*args)
    assert result.exit_code == 3 and result.stdout == "" and result.stderr == "You are not signed in. Run: aihawk login\n" and fake.calls == []


def test_a_key_the_api_no_longer_takes_ends_with_3_and_says_what_to_run(aihawk: Command, fake: FakeApi) -> None:
    fake.key = "ahk_another"
    result = aihawk("account")
    assert (result.exit_code, result.stdout, result.stderr) == (3, "", "You are signed out. Sign in again. Run: aihawk login\n")


def test_a_key_of_the_environment_that_is_no_longer_good_is_named(aihawk: Command, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("AIHAWK_KEY", "ahk_revoked")
    result = aihawk("account")
    assert (result.exit_code, result.stderr) == (3, "The key in AIHAWK_KEY is no longer good. Remove or replace it, and start AIHawk again.\n")


def test_with_json_an_error_is_json_too_on_stderr(aihawk: Command, fake: FakeApi) -> None:
    result = aihawk("job", "lst_nowhere", "--json")
    assert result.exit_code == 1 and result.stdout == ""
    assert json.loads(result.stderr) == {"code": "job_not_found", "message": "This job is no longer listed."}


def test_a_service_that_cannot_be_reached_ends_with_1_in_plain_words(aihawk: Command, fake: FakeApi) -> None:
    fake.instead["GET /account"] = [DOWN] * 4
    result = aihawk("account")
    assert (result.exit_code, result.stderr) == (1, "Cannot reach AIHawk. Check your internet connection and try again.\n")


def test_the_key_in_the_environment_wins_over_the_file_and_logout_does_not_touch_either(aihawk: Command, home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    (home / "account").write_text("ahk_old", encoding="utf-8")
    monkeypatch.setenv("AIHAWK_KEY", KEY)
    assert printed(aihawk("account", "--json"))["email"] == "jane@example.com"
    result = aihawk("logout")
    assert result.exit_code == 1 and "AIHAWK_KEY" in result.stderr and (home / "account").exists() and not fake.called("DELETE", "/keys/current")
    assert aihawk("login", "--email", "jane@example.com").exit_code == 1


@pytest.mark.skipif(sys.platform == "win32", reason="run.sh is for Linux and macOS")
def test_what_someone_who_started_it_with_run_sh_is_told_to_run_works_for_them(home: Path) -> None:
    (home / "account").unlink()
    uvx = home / ".local" / "bin" / "uvx"
    uvx.parent.mkdir(parents=True)
    # uv, as far as run.sh needs it: it starts AIHawk, and leaves no aihawk on the path.
    uvx.write_text(f'#!/bin/sh\nwhile [ "$1" != aihawk ]; do shift; done\nshift\nexec "{sys.executable}" -m aihawk "$@"\n', encoding="utf-8")
    uvx.chmod(0o755)
    with Terminal("sh", str(ROOT / "run.sh"), "account", folder=home, PYTHONPATH=str(ROOT / "src")) as person:
        assert person.ends() == 3
    told = person.said.partition("You are not signed in. Run: ")[2].strip()
    assert told.endswith(" aihawk login")
    with Terminal("sh", "-c", f"{told} --help", folder=home, PYTHONPATH=str(ROOT / "src")) as person:
        assert person.ends() == 0 and "Sign in, or make an account" in person.said


def test_every_command_it_tells_a_person_to_run_is_the_one_they_have(aihawk: Command, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("AIHAWK_COMMAND", "uvx --from 'a @ b' aihawk")
    fake.add("lst_1", "needs_review")
    assert "Run: uvx --from 'a @ b' aihawk review ID, or for questions: uvx --from 'a @ b' aihawk answer ID" in aihawk("applications").stderr
    fake.left = {"free": 0, "paid": 0, "total": 0}
    assert json.loads(aihawk("apply", "lst_0", "--json").stderr)["message"].endswith("Run: uvx --from 'a @ b' aihawk buy")


# Signing in and out.


def test_a_person_signs_in_with_the_code_from_their_email(aihawk: Command, home: Path, new: FakeApi) -> None:
    (home / "account").unlink()
    result = aihawk("login", person=True, types=f"jane@example.com\n999999\n{CODE}\n")
    assert result.exit_code == 0 and "Signed in" not in result.stdout
    # What happens with what is theirs is said before the code is asked for.
    said = result.stderr
    assert said.index("Your resume, your details and your applications are kept by AIHawk") < said.index("The code")
    for words in ("so are your first 25 applications. After that, 100 applications for $6.", "https://example.com/terms", "https://example.com/privacy"):
        assert words in said
    assert "That code is not right. 4 tries left." in said and said.endswith("Signed in as jane@example.com.\n")
    assert (home / "account").read_text(encoding="utf-8") == KEY


def test_a_coding_agent_signs_a_person_in_with_two_commands(aihawk: Command, home: Path, new: FakeApi) -> None:
    (home / "account").unlink()
    assert aihawk("login").exit_code == 2 and new.called("POST", "/sign-in/start") == []
    assert aihawk("login", "--code", CODE).exit_code == 2
    first = aihawk("login", "--email", "jane@example.com")
    assert first.exit_code == 0 and "Now run: aihawk login --code CODE" in first.stderr and "terms: https://example.com/terms" in first.stderr
    wrong = aihawk("login", "--code", "999999")
    assert wrong.exit_code == 1 and "That code is not right. 4 tries left." in wrong.stderr
    assert aihawk("login", "--code", CODE).exit_code == 0 and (home / "account").read_text(encoding="utf-8") == KEY
    assert new.called("POST", "/sign-in/verify")[-1]["signInId"] == "sgn_1"


def test_logout_removes_the_key_here_and_there(aihawk: Command, home: Path, fake: FakeApi) -> None:
    (home / "key").write_text("sk-orca-invented", encoding="utf-8")
    result = aihawk("logout")
    assert result.exit_code == 0 and result.stderr == "Signed out.\n" and not (home / "account").exists() and fake.called("DELETE", "/keys/current")
    assert (home / "key").read_text(encoding="utf-8") == "sk-orca-invented"


def test_logout_that_nobody_heard_says_what_is_left_to_do(aihawk: Command, home: Path, fake: FakeApi) -> None:
    fake.instead["DELETE /keys/current"] = [DOWN] * 4
    result = aihawk("logout")
    assert result.exit_code == 0 and "also remove this computer on the website" in result.stderr and not (home / "account").exists()


def test_someone_from_before_reads_once_what_changed_before_anything_goes_anywhere(aihawk: Command, home: Path, fake: FakeApi) -> None:
    (home / "cv.md").write_text("Jane Doe", encoding="utf-8")
    first, second = aihawk("account"), aihawk("account")
    assert "AIHawk works differently now" in first.stderr and "are now kept by AIHawk's service" in first.stderr
    assert "works differently" not in second.stderr and first.exit_code == second.exit_code == 0


# Ctrl+C at a question.

AT_THE_FAKE_API = """
from pathlib import Path
from aihawk import api, cli
from fake_api import FakeApi
fake = FakeApi()
api.transport = fake.transport
cli.default_home = Path.cwd
try:
    cli.run()
finally:
    print("asked for", len(fake.called("POST", "/applications")), "times")
"""


@pytest.mark.skipif(sys.platform == "win32", reason="needs a terminal of Linux or macOS")
@pytest.mark.parametrize(("args", "question"), [(("apply", "lst_0", "--no-review"), "Send 1 application in your name"), (("login",), "Your email")])
def test_one_ctrl_c_at_a_question_ends_the_command_and_nothing_goes(home: Path, args: tuple[str, ...], question: str) -> None:
    if args == ("login",):
        (home / "account").unlink()
    with Terminal(sys.executable, "-c", AT_THE_FAKE_API, *args, folder=home, PYTHONPATH=os.pathsep.join((str(ROOT / "src"), str(ROOT / "tests")))) as person:
        person.sees(question)
        person.types(CTRL_C)
        assert person.ends() == 1
        assert "Aborted!" in person.said and "asked for 0 times" in person.said
    assert Store(home / "data" / "jobs.db").requests() == []


# Reading: for a person, and as JSON.


def test_account_says_who_and_how_much_is_left(aihawk: Command, fake: FakeApi) -> None:
    text = aihawk("account").stdout
    assert "jane@example.com" in text and "25 applications left: 25 free, 0 from packs" in text and "yes" in text
    assert printed(aihawk("account", "--json")) == fake.account()


def test_resume_shows_the_one_there_is_and_sends_another(aihawk: Command, fake: FakeApi, tmp_path: Path) -> None:
    assert aihawk("resume").stdout == "Jane-Doe.pdf  1 KB\n"
    file = tmp_path / "Jane Roe.pdf"
    file.write_bytes(PDF + b"Roe")
    assert aihawk("resume", str(file)).stderr == "Your resume is in your account: Jane Roe.pdf.\n" and fake.pdf == PDF + b"Roe"
    assert set(printed(aihawk("resume", str(file), "--json"))) == {"resume", "suggestions"}
    assert printed(aihawk("resume", "--json"))["fileName"] == "Jane Roe.pdf"
    letter = tmp_path / "Jane.docx"
    letter.write_bytes(b"PK")
    result = aihawk("resume", str(letter))
    assert result.exit_code == 1 and "PDF" in result.stderr and fake.pdf == PDF + b"Roe"


def test_profile_shows_each_line_with_the_name_set_takes(aihawk: Command, fake: FakeApi) -> None:
    text = aihawk("profile").stdout
    for name, value in {"firstName": "Jane", "postalCode": "60601", "titles": "Backend Engineer", "places": "Berlin", "resume": "Jane-Doe.pdf", "mail": ADDRESS}.items():
        assert any(line.split()[:1] == [name] and line.endswith(value) for line in text.splitlines()), (name, text)
    result = aihawk("profile", "--set", "city=Boston", "--set", "titles=Data Engineer, Analyst", "--set", "places=Austin, TX; Berlin", "--set", "remote=no")
    assert result.exit_code == 0 and "Data Engineer, Analyst" in result.stdout
    assert fake.called("PATCH", "/profile") == [{"details": {"city": "Boston"}, "search": {"titles": ["Data Engineer", "Analyst"], "places": ["Austin, TX", "Berlin"], "remote": False}}]
    assert printed(aihawk("profile", "--json")) == fake.profile()


def test_profile_refuses_a_name_or_a_value_it_does_not_know_and_changes_nothing(aihawk: Command, fake: FakeApi) -> None:
    assert aihawk("profile", "--set", "town=Boston").exit_code == 2 and aihawk("profile", "--set", "Boston").exit_code == 2
    result = aihawk("profile", "--set", "postedWithinDays=soon")
    assert result.exit_code == 1 and "postedWithinDays: Type a whole number of days, from 1 to 30." in result.stderr and not fake.called("PATCH", "/profile")
    result = aihawk("profile", "--set", "postalCode=60x")
    assert result.exit_code == 1 and "postalCode: This is not a postal code of that country." in result.stderr
    assert json.loads(aihawk("profile", "--set", "postalCode=60x", "--json").stderr)["fields"] == {"details.postalCode": "This is not a postal code of that country."}


def test_jobs_searches_as_told_and_prints_one_job_on_a_line(aihawk: Command, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    fake.add("lst_1", "sent")
    asked: list[httpx.URL] = []
    answer = fake.answer
    monkeypatch.setattr(fake, "answer", lambda request: asked.append(request.url) or answer(request))
    result = aihawk("jobs", "Backend Engineer", "SRE", "--where", "Berlin", "--where", "Munich, Germany", "--remote", "--days", "7", "--exclude", "Senior", "--limit", "2")
    given = parse_qs(urlsplit(str(asked[0])).query)
    assert given["title"] == ["Backend Engineer", "SRE"] and given["place"] == ["Berlin", "Munich, Germany"]
    assert given["remote"] == ["true"] and given["postedWithinDays"] == ["7"] and given["exclude"] == ["Senior"] and given["limit"] == ["2"]
    assert result.stdout.splitlines() == [
        "lst_0\tBackend Engineer\tNorthwind Robotics\tBerlin, Germany\tDec 20\t", "lst_1\tPlatform Engineer\tHarbor Analytics\tBerlin, Germany\tDec 20\tsent",
    ]  # fmt: skip
    assert result.stderr == "More: the same command with --cursor 2\n"
    page = printed(aihawk("jobs", "--cursor", "2", "--json"))
    assert set(page) == {"jobs", "nextCursor", "unknownPlaces"} and page["jobs"][0]["listingId"] == "lst_2"


def test_jobs_says_when_nothing_is_found_and_which_place_is_unknown(aihawk: Command, fake: FakeApi) -> None:
    fake.jobs, fake.unknown_places = [], ["Atlantis"]
    result = aihawk("jobs", "--where", "Atlantis")
    assert (result.exit_code, result.stdout) == (0, "") and "does not know Atlantis" in result.stderr and "No jobs found for this." in result.stderr
    assert aihawk("jobs", "--days", "90").exit_code == 2


def test_job_prints_the_posting_whole(aihawk: Command, fake: FakeApi) -> None:
    text = aihawk("job", "lst_0").stdout
    assert text.startswith("Backend Engineer\nNorthwind Robotics · Berlin, Germany · hybrid") and "https://jobs.example.com/0" in text and "- Postgres" in text
    assert printed(aihawk("job", "lst_0", "--json"))["description"].startswith("Northwind Robotics looks for")


def test_applications_lists_them_and_shows_one(aihawk: Command, fake: FakeApi) -> None:
    assert "No applications yet." in aihawk("applications").stderr
    fake.add("lst_0", "sent")
    fake.add("lst_1", "needs_review")
    result = aihawk("applications")
    assert [line.split("\t")[:3] for line in result.stdout.splitlines()] == [["app_2", "ready to review", "Harbor Analytics"], ["app_1", "sent", "Northwind Robotics"]]
    assert "1 wait" in result.stderr and "aihawk review ID" in result.stderr
    assert [item["applicationId"] for item in printed(aihawk("applications", "--status", "sent", "--json"))["applications"]] == ["app_1"]
    assert "Full name\nJane Doe" in aihawk("applications", "app_1").stdout
    assert printed(aihawk("applications", "app_1", "--json"))["answers"] == [{"label": "Full name", "value": "Jane Doe"}]
    assert aihawk("applications", "app_9").exit_code == 1


def test_colour_is_for_a_terminal_and_not_with_no_color(aihawk: Command, monkeypatch: pytest.MonkeyPatch) -> None:
    def styled(**env: str) -> str:
        monkeypatch.setattr(cli, "attended", lambda: True)
        return CliRunner().invoke(cli.main, ["job", "lst_0"], env=env, color=True).stdout

    fake = FakeApi()
    monkeypatch.setattr(api, "transport", fake.transport)
    assert "\x1b[" in styled() and "\x1b[" not in styled(NO_COLOR="1")


def test_what_a_company_writes_cannot_move_the_cursor_of_the_terminal(aihawk: Command, fake: FakeApi) -> None:
    fake.jobs[0].update(title="Engineer\x1b[2J\r", company="Acme\u202e")
    assert "\x1b" not in aihawk("jobs").stdout and "lst_0\tEngineer[2J\tAcme\t" in aihawk("jobs").stdout


# Applying.


def test_apply_prepares_each_form_for_the_person_to_read(aihawk: Command, home: Path, fake: FakeApi) -> None:
    result = aihawk("apply", "lst_0", "lst_1", "lst_0", "https://jobs.example.com/elsewhere/7")
    assert result.exit_code == 0 and result.stdout.splitlines()[0] == "app_1  Northwind Robotics: Backend Engineer  on its way"
    assert "aihawk review APPLICATION_ID" in result.stderr and "22 applications left" in result.stderr
    (body,) = fake.called("POST", "/applications")
    assert body["review"] is True and body["jobs"] == [{"listingId": "lst_0"}, {"listingId": "lst_1"}, {"jobUrl": "https://jobs.example.com/elsewhere/7"}]
    assert Store(home / "data" / "jobs.db").requests() == []


def test_apply_with_json_says_what_came_of_each(aihawk: Command, fake: FakeApi) -> None:
    fake.refused = {"lst_1": "job_closed"}
    given = printed(aihawk("apply", "lst_0", "lst_1", "lst_gone", "--json"))
    assert set(given) == {"results", "applicationsLeft"} and given["applicationsLeft"]["total"] == 24
    came = {item["listingId"]: item for item in given["results"]}
    assert came["lst_0"]["ok"] and came["lst_0"]["application"]["status"] == "sending"
    assert (came["lst_1"]["code"], came["lst_gone"]["code"]) == ("job_closed", "job_not_found")
    assert aihawk("apply", "lst_gone").exit_code == 1


def test_without_a_terminal_applying_without_review_needs_yes_and_nothing_else_does(aihawk: Command, fake: FakeApi) -> None:
    result = aihawk("apply", "lst_0", "--no-review")
    assert result.exit_code == 2 and "Add --yes if that is what the person wants." in result.stderr and fake.calls == []
    result = aihawk("apply", "lst_0", "--no-review", "--yes")
    assert result.exit_code == 0 and fake.called("POST", "/applications")[0]["review"] is False
    assert "aihawk review" not in result.stderr


def test_a_person_is_shown_the_list_before_it_goes_without_review(aihawk: Command, fake: FakeApi) -> None:
    result = aihawk("apply", "lst_0", "lst_1", "--no-review", person=True, types="n\n")
    assert "Northwind Robotics: Backend Engineer\nHarbor Analytics: Platform Engineer\nSend 2 applications in your name, without reading the forms first?" in result.stderr
    assert result.stderr.endswith("Nothing was sent.\n") and not fake.called("POST", "/applications")
    assert aihawk("apply", "lst_0", "--no-review", person=True, types="y\n").exit_code == 0 and len(fake.called("POST", "/applications")) == 1


def test_a_form_that_cannot_be_reviewed_is_not_sent_and_the_line_says_how(aihawk: Command, fake: FakeApi) -> None:
    fake.refused = {"lst_0": "not_reviewable"}
    result = aihawk("apply", "lst_0")
    assert result.exit_code == 1 and "To send it without review: aihawk apply lst_0 --no-review" in result.stderr and fake.applications == {}


def test_with_no_applications_left_it_ends_with_4_and_says_what_to_run(aihawk: Command, fake: FakeApi) -> None:
    fake.left = {"free": 0, "paid": 0, "total": 0}
    result = aihawk("apply", "lst_0")
    assert result.exit_code == 4 and result.stderr == "You have no applications left. Run: aihawk buy\n"
    assert json.loads(aihawk("apply", "lst_0", "--json").stderr)["code"] == "no_applications_left"


def test_an_incomplete_profile_says_what_is_missing(aihawk: Command, fake: FakeApi) -> None:
    fake.resume = None
    result = aihawk("apply", "lst_0", "--json")
    assert result.exit_code == 1 and json.loads(result.stderr) == {"code": "profile_incomplete", "message": "Add your resume first.", "missing": ["resume"]}


def test_the_same_command_again_after_a_lost_answer_asks_again_and_starts_nothing_twice(aihawk: Command, home: Path, fake: FakeApi) -> None:
    fake.instead["POST /applications"] = ["done", DOWN, DOWN, DOWN, DOWN]
    result = aihawk("apply", "lst_0")
    assert result.exit_code == 1 and "Run the same command again: no job is applied to twice." in result.stderr
    assert len(Store(home / "data" / "jobs.db").requests()) == 1
    assert aihawk("apply", "lst_0").exit_code == 0
    assert len({body["requestId"] for body in fake.called("POST", "/applications")}) == 1 and len(fake.applications) == 1
    assert Store(home / "data" / "jobs.db").requests() == []


@pytest.mark.parametrize(
    ("trouble", "code", "words"),
    [([DOWN] * 4, "unreachable", "Run the same command again: no job is applied to twice."), ([(429, "rate_limited", "Too many at once. Wait a minute.")] * 4, "rate_limited", "Wait a minute.")],
)  # fmt: skip
def test_when_a_later_part_of_a_long_list_fails_every_job_still_has_its_result(aihawk: Command, monkeypatch: pytest.MonkeyPatch, trouble: list[Any], code: str, words: str) -> None:
    fake = FakeApi(jobs=60)
    fake.left = {"free": 0, "paid": 100, "total": 100}
    monkeypatch.setattr(api, "transport", fake.transport)
    first = fake.apply

    def once(request: httpx.Request, body: Any) -> Any:
        fake.instead["POST /applications"] = list(trouble)
        return first(request, body)

    monkeypatch.setattr(fake, "apply", once)
    ids = [f"lst_{number}" for number in range(60)]
    result = aihawk("apply", *ids, "--json")
    given = printed(result)
    assert [item["listingId"] for item in given["results"]] == ids and words not in result.stderr
    assert [item["ok"] for item in given["results"]] == [True] * 25 + [False] * 35 and given["applicationsLeft"]["total"] == 75
    for item in given["results"][25:]:
        assert set(item) == {"listingId", "jobUrl", "ok", "code", "message"} and item["code"] == code and words in item["message"]


def test_what_was_started_is_said_also_when_the_account_cannot_be_read_after_it(aihawk: Command, fake: FakeApi) -> None:
    fake.instead["GET /account"] = [DOWN] * 20
    assert printed(aihawk("apply", "lst_0", "--json"))["applicationsLeft"]["total"] == 24
    result = aihawk("apply", "lst_1")
    assert result.exit_code == 0 and result.stdout.startswith("app_2  ") and "23 applications left" in result.stderr
    # Nothing was asked for, so nothing said how many are left.
    gone = aihawk("apply", "lst_gone", "--json")
    assert gone.exit_code == 1 and json.loads(gone.stdout) == {"results": [{"listingId": "lst_gone", "jobUrl": None, "ok": False, "code": "job_not_found", "message": "This job is no longer listed."}], "applicationsLeft": None}


def test_a_job_an_earlier_version_sent_is_not_applied_to_again(aihawk: Command, home: Path, fake: FakeApi) -> None:
    (home / "data").mkdir()
    connection = sqlite3.connect(home / "data" / "jobs.db")
    connection.executescript((Path(__file__).parent / "stores" / "v6.sql").read_text(encoding="utf-8"))
    connection.close()
    url = "https://acme.wd5.myworkdayjobs.com/Careers/job/Munich/Backend-Engineer_R-7?source=board"
    fake.jobs[0]["url"] = url
    result = aihawk("apply", "lst_0", url)
    assert result.exit_code == 1 and result.stderr.count("An earlier version of AIHawk sent this one from this computer.") == 2
    assert not fake.called("POST", "/applications")
    assert aihawk("jobs", "--limit", "1").stdout.endswith("\tsent and confirmed\n")
    given = printed(aihawk("apply", "lst_0", "lst_1", "--json"))
    assert [(item["listingId"], item["ok"]) for item in given["results"]] == [("lst_0", False), ("lst_1", True)] and given["results"][0]["code"] == "already_applied"


# The review.


def test_review_prints_the_form_with_the_ids_and_sends_nothing(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    text = aihawk("review", "app_1").stdout
    for words in (
        "Backend Engineer · Northwind Robotics", f"Goes with it: Jane Doe · {ADDRESS}", "* When can you start?  start\n    needs an answer\n    One of: Right away, In one month, Later",
        "Your AI suggests: 85000", "Privacy notice  https://jobs.example.com/privacy", "Form rev_app_1_1, waits until Dec 30", "Nothing is submitted until you approve.",
    ):  # fmt: skip
        assert words in text, text
    read = printed(aihawk("review", "app_1", "--json"))
    assert set(read) == {"application", "reviewId", "fields", "edits", "sentWithIt", "expiresAt"} and read["reviewId"] == "rev_app_1_1"
    assert [call[0] for call in fake.calls if call[0] != "GET"] == []


def test_send_needs_the_form_that_was_read_when_nobody_is_at_the_terminal(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    assert aihawk("review", "app_1", "--set", "start=Later").exit_code == 0
    for args in (("--send",), ("--reject",), ("--send", "--json")):
        result = aihawk("review", "app_1", *args)
        assert result.exit_code == 2 and "Add --form REVIEW_ID" in result.stderr
    assert aihawk("review", "app_1", "--send", "--reject", "--form", "rev_app_1_1").exit_code == 2
    assert not fake.called("POST", APPROVE) and fake.applications["app_1"]["status"] == "needs_review"
    result = aihawk("review", "app_1", "--send", "--form", "rev_app_1_1")
    assert result.exit_code == 0 and result.stderr == "On its way to Northwind Robotics.\n"
    assert fake.called("POST", APPROVE) == [{"reviewId": "rev_app_1_1", "edits": [{"fieldId": "start", "value": "later"}]}]


def test_a_form_that_changed_since_it_was_read_is_not_sent(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    aihawk("review", "app_1", "--set", "start=Later")
    fake.change_form("app_1")
    result = aihawk("review", "app_1", "--send", "--form", "rev_app_1_1", "--json")
    assert result.exit_code == 1 and json.loads(result.stderr) == {
        "code": "form_changed", "message": "The company's form is another one now. Read it again: nothing was sent.", "reviewId": "rev_app_1_1b",
    }  # fmt: skip
    assert not fake.called("POST", APPROVE)


def test_a_form_with_a_field_unanswered_is_not_sent_and_names_it(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    result = aihawk("review", "app_1", "--send", "--form", "rev_app_1_1")
    assert result.exit_code == 1 and result.stderr == "Nothing was sent. These need an answer: When can you start?\n" and not fake.called("POST", APPROVE)
    fake.instead[f"POST {APPROVE}"] = [(422, "fix_answers", "Some answers need another look.", {"problems": [{"fieldId": "name", "message": "Too short."}]})]
    result = aihawk("review", "app_1", "--set", "start=Later", "--send", "--form", "rev_app_1_1")
    assert result.exit_code == 1 and result.stderr == "Full name: Too short.\nSome answers need another look.\n"


def test_a_person_reads_the_form_and_says_yes_to_it(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    result = aihawk("review", "app_1", "--set", "start=Later", "--send", person=True, types="n\n")
    assert "Later  (changed)" in result.stdout and "Send this application to Northwind Robotics?" in result.stderr and not fake.called("POST", APPROVE)
    assert aihawk("review", "app_1", "--send", person=True, types="y\n").exit_code == 0 and len(fake.called("POST", APPROVE)) == 1


def test_reject_drops_it_and_sends_nothing(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    given = printed(aihawk("review", "app_1", "--reject", "--form", "rev_app_1_1", "--json"))
    assert given["status"] == "failed" and given["failure"]["reason"] == "rejected" and not fake.called("POST", APPROVE)


def test_set_takes_each_kind_of_field_by_its_id_or_its_label(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    changes = ("start=In one month", "Full name=Jane = Roe", "tools=Go", "tools=rust", "relocate=yes", "salary=85000", "letter=")
    result = aihawk("review", "app_1", *(part for change in changes for part in ("--set", change)))
    assert result.exit_code == 0 and "    left out  (changed)" in result.stdout
    assert {edit["fieldId"]: edit["value"] for edit in fake.forms["app_1"]["edits"]} == {
        "start": "in_one_month", "name": "Jane = Roe", "tools": ["go", "rust"], "relocate": True, "salary": "85000", "letter": None,
    }  # fmt: skip


def test_set_refuses_what_does_not_fit_and_saves_nothing(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_review")
    fake.forms["app_1"]["fields"].append(field("other", "Full name"))
    for given, words in {
        "start=Yesterday": "'Yesterday' is not one of the choices. They are: Right away, In one month, Later", "email=a@example.com": "Email cannot be changed here.",
        "town=Boston": "No field is called 'town'.", "Full name=Jane": "Several fields are called 'Full name'. Use the field's id.",
    }.items():  # fmt: skip
        result = aihawk("review", "app_1", "--set", given)
        assert result.exit_code == 1 and words in result.stderr, given
    assert not fake.called("PUT", "/applications/app_1/review/draft")


def test_one_that_does_not_wait_says_so(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "sent")
    assert aihawk("review", "app_1").exit_code == 1 and aihawk("answer", "app_1").exit_code == 1


# The questions of a form that is not reviewed.


def test_answer_shows_the_questions_and_sends_the_answers_only_when_all_are_there(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_answers")
    result = aihawk("answer", "app_1")
    assert result.exit_code == 0 and "Do you hold a driving licence?  q1" in result.stdout
    assert [question["questionId"] for question in printed(aihawk("answer", "app_1", "--json"))["questions"]] == ["q1", "q2"]
    result = aihawk("answer", "app_1", "--set", "q1=yes")
    assert result.exit_code == 1 and "These need an answer too: Notice period" in result.stderr and not fake.called("POST", "/applications/app_1/answers")
    assert printed(aihawk("answer", "app_1", "--set", "q1=yes", "--set", "Notice period=Two months", "--json"))["status"] == "sending"
    assert fake.called("POST", "/applications/app_1/answers") == [{"answers": [{"questionId": "q1", "value": "yes"}, {"questionId": "q2", "value": "Two months"}]}]


def test_a_person_is_asked_the_questions_one_by_one(aihawk: Command, fake: FakeApi) -> None:
    fake.add("lst_0", "needs_answers")
    result = aihawk("answer", "app_1", person=True, types="maybe\nno\nTwo months\n")
    assert result.exit_code == 0 and "'maybe' is not one of the choices" in result.stderr and "goes on" in result.stderr
    assert [item["value"] for item in fake.called("POST", "/applications/app_1/answers")[0]["answers"]] == ["no", "Two months"]


# The mail and the packs.


def test_mail_prints_the_address_companies_write_to_which_the_first_application_makes(aihawk: Command, fake: FakeApi) -> None:
    fake.address = None
    before = aihawk("mail")
    assert (before.exit_code, before.stdout, before.stderr) == (0, "", "No mail yet. The address companies write to is made with your first application.\n")
    assert printed(aihawk("mail", "--json")) == {"address": None} and "made with your first application" in aihawk("profile").stdout
    aihawk("apply", "lst_0")
    assert aihawk("mail").stdout == f"{ADDRESS}\n" and printed(aihawk("mail", "--json")) == {"address": ADDRESS}


def test_inbox_lists_the_messages_and_prints_one(aihawk: Command, fake: FakeApi) -> None:
    assert "No mail yet." in aihawk("inbox").stderr
    fake.messages = [message(1), message(2, fromName=None, subject="Your code is 1234")]
    lines = aihawk("inbox").stdout.splitlines()
    assert lines[0].split("\t")[0::2] == ["msg_1", "Northwind Robotics"] and lines[1].endswith("jobs@northwind.example.com\tYour code is 1234")
    assert aihawk("inbox", "msg_1").stdout.endswith("Thank you for applying.\n\nWe read every application.\n")
    assert "text" in printed(aihawk("inbox", "msg_1", "--json")) and len(printed(aihawk("inbox", "--json"))["messages"]) == 2


def test_buy_prints_the_payment_page_and_waits_for_it_only_when_told(aihawk: Command, fake: FakeApi, opened: list[str]) -> None:
    assert aihawk("buy").stdout.splitlines()[1] == "250 applications for $15" and fake.purchases == {}
    result = aihawk("buy", "250")
    assert result.stdout == "https://pay.example.com/pur_1\n" and result.stderr == "250 applications for $15. Pay here:\n" and opened == []
    assert printed(aihawk("buy", "100", "--json"))["checkoutUrl"] == "https://pay.example.com/pur_2"
    fake.looks = 2
    waited = aihawk("buy", "250", "--wait", person=True)
    assert waited.exit_code == 0 and waited.stderr.endswith("Paid. 275 applications left.\n") and opened == ["https://pay.example.com/pur_3"]
    assert printed(aihawk("buy", "100", "--wait", "--json"))["status"] == "paid" and aihawk("buy", "300").exit_code == 2


def test_while_packs_are_not_on_sale_buying_says_so_and_opens_nothing(aihawk: Command, fake: FakeApi, opened: list[str]) -> None:
    fake.packs_on_sale = False
    for args in (("buy",), ("buy", "250"), ("buy", "250", "--wait")):
        result = aihawk(*args, person=True)
        assert (result.exit_code, result.stdout, result.stderr) == (1, "", "Packs are not on sale yet.\n"), args
    assert json.loads(aihawk("buy", "250", "--json").stderr) == json.loads(aihawk("buy", "--json").stderr) and opened == []


def test_waiting_goes_on_when_the_connection_is_lost_for_a_moment(aihawk: Command, fake: FakeApi) -> None:
    fake.instead["GET /purchases/pur_1"] = [DOWN] * 4
    assert aihawk("buy", "100", "--wait").exit_code == 0


# A dry run.


def test_a_dry_run_reads_everything_and_changes_nothing(aihawk: Command, home: Path, fake: FakeApi, monkeypatch: pytest.MonkeyPatch) -> None:
    fake.add("lst_1", "needs_review")
    fake.add("lst_2", "needs_answers")
    monkeypatch.setenv("AIHAWK_DRY_RUN", "1")
    assert aihawk("jobs").exit_code == 0 and aihawk("review", "app_1").exit_code == 0
    for args in (
        ("apply", "lst_0"), ("apply", "lst_0", "--no-review", "--yes"), ("review", "app_1", "--set", "start=Later", "--send", "--form", "rev_app_1_1"),
        ("review", "app_1", "--reject", "--form", "rev_app_1_1"), ("answer", "app_2", "--set", "q1=yes", "--set", "q2=Now"), ("buy", "100"),
    ):  # fmt: skip
        result = aihawk(*args)
        assert result.exit_code == 0 and "This is a dry run: nothing was sent." in result.stderr, args
    assert [call[:2] for call in fake.calls if call[0] in ("POST", "DELETE")] == [] and Store(home / "data" / "jobs.db").requests() == []


# The ways in for a coding agent.


def test_connect_shows_the_command_and_runs_it_and_no_key_is_in_it(aihawk: Command, monkeypatch: pytest.MonkeyPatch) -> None:
    ran: list[list[str]] = []
    monkeypatch.setattr(cli.shutil, "which", lambda name: f"/usr/bin/{name}")
    monkeypatch.setattr(cli.subprocess, "run", lambda command, check: ran.append(command) or SimpleNamespace(returncode=0))
    line = "claude mcp add --transport http --scope user aihawk https://aihawk.app/mcp"
    assert line in (ROOT / "docs" / "connect.md").read_text(encoding="utf-8")
    result = aihawk("connect", "claude")
    # By its whole path: on Windows it may be a claude.cmd, which is not found by the name alone.
    assert result.stdout == f"{line}\n" and ran == [["/usr/bin/claude", *line.split()[1:]]]
    assert aihawk("connect", "claude", person=True, types="n\n").exit_code == 0 and len(ran) == 1
    everything = aihawk("connect").stdout
    assert line in everything and "codex mcp add aihawk --url https://aihawk.app/mcp" in everything and len(ran) == 1
    link = next(text for text in everything.splitlines() if text.startswith("cursor://"))
    given = parse_qs(urlsplit(link).query)
    assert json.loads(base64.b64decode(given["config"][0])) == {"url": "https://aihawk.app/mcp"} and "Bearer" not in everything


def test_connect_says_when_claude_refused(aihawk: Command, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(cli.shutil, "which", lambda name: f"/usr/bin/{name}")
    monkeypatch.setattr(cli.subprocess, "run", lambda command, check: SimpleNamespace(returncode=1))
    assert aihawk("connect", "claude").exit_code == 1


def test_connect_leaves_the_command_to_the_person_when_claude_cannot_be_started(aihawk: Command, monkeypatch: pytest.MonkeyPatch) -> None:
    def missing(command: list[str], check: bool) -> None:
        raise FileNotFoundError(command[0])

    monkeypatch.setattr(cli.shutil, "which", lambda name: f"/nowhere/{name}")
    monkeypatch.setattr(cli.subprocess, "run", missing)
    result = aihawk("connect", "claude")
    assert result.exit_code == 1 and result.stdout.startswith("claude mcp add") and result.stderr.endswith("AIHawk could not start Claude Code. Run the command above yourself.\n")


def test_web_prints_the_address_and_opens_it_for_a_person(aihawk: Command, opened: list[str]) -> None:
    assert aihawk("web").stdout == "https://aihawk.app\n" and opened == []
    aihawk("web", person=True)
    assert opened == ["https://aihawk.app"]


def test_link_says_in_words_and_by_its_code_why_it_ended(aihawk: Command, home: Path, fake: FakeApi, openai: FakeOpenAi) -> None:
    fake.instead["POST /link/start"] = [(404, "not_found", "There is nothing at this address.")]
    refused = aihawk("link")
    assert refused.exit_code == 1 and refused.stdout == "" and refused.stderr.endswith("open AIHawk, then Settings, Scores.\n") and "This is new. While this runs" in refused.stderr
    (home / "link").write_text("ahk_link_from_another_day", encoding="utf-8")
    unlinked = aihawk("link")
    assert unlinked.exit_code == 3 and unlinked.stderr == "This computer is not linked to the website any more. To link it again, run: aihawk link\n"
    assert not (home / "link").exists() and (home / "account").exists()


def test_link_sign_out_ends_the_sign_in_to_chatgpt_and_forgets_the_link(aihawk: Command, home: Path, openai: FakeOpenAi) -> None:
    openai.sign_in(ChatGpt(Config(home)))
    (home / "link").write_text("ahk_link_from_another_day", encoding="utf-8")
    result = aihawk("link", "--sign-out")
    assert result.exit_code == 0 and "Signed out of ChatGPT on this computer." in result.stderr and len(openai.revoked) == 1
    assert not (home / "link").exists() and not ChatGpt(Config(home)).signed_in() and (home / "account").exists()


def test_link_takes_the_plan_by_its_name_and_says_when_the_website_does_not_take_it(aihawk: Command, home: Path, fake: FakeApi, claude_code: FakeClaude) -> None:
    assert aihawk("link", "gemini").exit_code == 2
    fake.offered = {"chatgpt"}
    refused = aihawk("link", "claude")
    assert refused.exit_code == 1 and refused.stderr.endswith("This website does not take work from your Claude plan yet.\n")
    assert "uses your Claude plan" in refused.stderr and fake.plans == []


def test_a_command_is_not_counted(aihawk: Command, fake: FakeApi, tracked: list[dict[str, Any]]) -> None:
    aihawk("jobs")
    aihawk("apply", "lst_0")
    assert tracked == []


def test_an_address_of_the_api_that_is_not_safe_is_refused(aihawk: Command, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setenv("AIHAWK_API", "http://aihawk.example.com/api/v1")
    monkeypatch.setattr(cli.sys, "argv", ["aihawk", "account"])
    with pytest.raises(SystemExit, match="AIHAWK_API must be an https address"):
        cli.run()


def test_an_error_keeps_its_status_for_the_program_that_asks() -> None:
    assert ApiError(503, "unavailable", "Down").unanswered and not ApiError(409, "form_changed", "Changed").unanswered
