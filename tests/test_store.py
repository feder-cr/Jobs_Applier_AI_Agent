"""What AIHawk remembers: the jobs an earlier version sent, the applications of the API beside them, and what was asked and never answered."""

from __future__ import annotations

import csv
import sqlite3
import time
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime
from pathlib import Path

import pytest

from aihawk.posting import posting_key
from aihawk.store import COLUMNS, SCHEMA, SUBMITTED, VERSION, Sent, Store, sent_word, write_applied
from aihawk.wording import when_short
from fake_api import FakeApi

WORKDAY = "https://acme.wd5.myworkdayjobs.com"
# How the version before this one read and wrote the table, word for word: a store from here must still open there.
BEFORE_ADD = (
    "INSERT INTO jobs (id, key, company, title, location, url, apply_url, description, lexical, first_seen, updated) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
)
BEFORE_KNOWN = "SELECT 1 FROM jobs WHERE id = ? OR (key = ? AND url LIKE 'http%')"
BEFORE_WORDS = ("submitted", "unconfirmed", "refused", "blocked", "failed")
BEFORE_READ = ("id", "company", "title", "location", "url", "apply_url", "description", "lexical", "status", "score", "note", "sent_at", "updated", "final_url", "verdict",
               "verdict_evidence", "page_text", "screenshot", "cost", "reason")  # fmt: skip


@pytest.fixture
def old(tmp_path: Path) -> Path:
    """A store the version before this one wrote."""
    path = tmp_path / "jobs.db"
    connection = sqlite3.connect(path)
    connection.executescript((Path(__file__).parent / "stores" / "v6.sql").read_text(encoding="utf-8"))
    connection.close()
    return path


def application(status: str = "sent", url: str = "https://jobs.example.com/0", number: int = 1) -> dict:
    fake = FakeApi()
    fake.jobs[0]["url"] = url
    for _ in range(number - 1):
        fake.add()
    return fake.add("lst_0", status)


def test_a_store_of_the_version_before_opens_with_all_it_had(old: Path) -> None:
    store = Store(old)
    assert [(item.company, sent_word(item.status)) for item in store.sent()] == [
        ("Umbrella", "not sent"), ("Initech", "refused by the form"), ("Globex", "not sent"), ("Northwind", "sent, not confirmed"), ("Acme", "sent and confirmed"),
    ]  # fmt: skip
    assert store.answers()["phone"] == "+49 30 23125 123"
    assert store.requests() == [] and store.scores() == {}
    store.close()


def test_two_runs_that_open_an_old_store_at_once_both_get_it(old: Path) -> None:
    other = sqlite3.connect(old, isolation_level=None)
    other.executescript(SCHEMA)
    other.execute("BEGIN IMMEDIATE")
    with ThreadPoolExecutor() as threads:
        mine = threads.submit(lambda: Store(old).close())
        # It has seen the old version by now, and waits to write.
        time.sleep(0.3)
        for name in ("application_id", "api_status"):
            other.execute(f"ALTER TABLE jobs ADD COLUMN {name} TEXT")
        other.execute(f"PRAGMA user_version = {VERSION}")
        other.execute("COMMIT")
        mine.result()
    other.close()


def test_a_job_an_earlier_version_sent_is_known_under_its_other_links_and_one_it_only_tried_is_not(old: Path) -> None:
    store = Store(old)
    again = f"{WORKDAY}/en-US/Careers/job/Munich/Another-Title_R-7?source=board"
    urls = [again, "https://jobs.example.com/northwind/12/", "https://jobs.example.com/globex/3", "https://jobs.example.com/new"]
    assert store.sent_before(urls) == {again, "https://jobs.example.com/northwind/12/"}
    store.close()


def test_a_sealed_answer_is_no_answer(old: Path) -> None:
    store = Store(old)
    assert "account_password" not in store.answers()
    store.close()
    # It stays in the file, for the version that can open it.
    assert sqlite3.connect(old).execute("SELECT value FROM answers WHERE name = 'account_password'").fetchone() == ("sealed:invented",)


def test_the_applications_are_kept_once_and_only_a_change_of_one_that_was_known_is_news(tmp_path: Path) -> None:
    store = Store(tmp_path / "jobs.db")
    item = application("sending")
    # One that was started elsewhere is no news of its own: the person knows, they started it.
    assert store.keep([item]) == []
    assert store.keep([item]) == []
    item = {**item, "status": "sent", "sentAt": "2026-12-23T11:00:00.000Z"}
    assert store.keep([item]) == [("sending", item)]
    assert [(sent.company, sent.status) for sent in store.sent()] == [("Northwind Robotics", "sent")]
    assert store.sent(earlier=True) == []
    store.close()


def test_a_store_from_here_still_opens_in_the_version_before(old: Path) -> None:
    store = Store(old)
    # Sent here under another link of a job that version had only tried, and one still on its way.
    store.keep([application("sent", "https://jobs.example.com/globex/3?utm_source=x"), {**application("needs_review", "https://jobs.example.com/fresh", 2)}])
    store.add_request([{"listingId": "lst_1"}], True)
    store.add_scores({"lst_1": 4.0})
    store.close()

    before = sqlite3.connect(old)
    # It runs its own steps only on a store with a lower number than its last one, 6.
    assert before.execute("PRAGMA user_version").fetchone()[0] == VERSION > 6
    rows = before.execute(f"SELECT {', '.join(BEFORE_READ)} FROM jobs").fetchall()
    assert all(row[0] and row[1] and row[4] for row in rows)
    # Every status is one it has a word for, or one of its own for a job not tried, and both of these are never to be sent again.
    statuses = dict(before.execute("SELECT url, status FROM jobs"))
    assert set(statuses.values()) <= {*BEFORE_WORDS, "new", "scored"}
    assert statuses["https://jobs.example.com/globex/3?utm_source=x"] in SUBMITTED and statuses["https://jobs.example.com/fresh"] in SUBMITTED
    # The row of the try that failed gave way to the one that was sent: it would have been offered there again.
    assert "https://jobs.example.com/globex/3" not in statuses
    known = [bool(before.execute(BEFORE_KNOWN, (url, posting_key(url))).fetchone()) for url in ("https://jobs.example.com/globex/3", "https://jobs.example.com/fresh")]
    assert known == [True, True]
    new = "https://jobs.example.com/new"
    before.execute(BEFORE_ADD, (new, posting_key(new), "New", "Engineer", "", new, new, "", 0.5, "now", "now"))
    # What it forgets when a search is made anew is the jobs nobody tried.
    before.execute(f"DELETE FROM jobs WHERE status NOT IN ({','.join('?' * 5)})", BEFORE_WORDS)
    before.commit()
    assert before.execute("SELECT count(*) FROM jobs").fetchone()[0] == 6
    before.close()
    # And back here once more, with what was asked still asked.
    store = Store(old)
    assert len(store.requests()) == 1 and store.scores() == {"lst_1": 4.0}
    store.close()


def test_a_store_from_before_it_had_every_column_opens(tmp_path: Path) -> None:
    path = tmp_path / "jobs.db"
    connection = sqlite3.connect(path)
    connection.executescript((Path(__file__).parent / "stores" / "v6.sql").read_text(encoding="utf-8"))
    connection.executescript("DROP INDEX jobs_key; ALTER TABLE jobs DROP COLUMN key; ALTER TABLE jobs DROP COLUMN reason; ALTER TABLE jobs DROP COLUMN cost; PRAGMA user_version = 2;")
    connection.close()
    store = Store(path)
    assert store.sent_before([f"{WORKDAY}/en-US/External/job/Berlin/Backend-Engineer_R-7"])
    store.close()


def test_what_was_asked_is_there_until_it_is_answered(tmp_path: Path) -> None:
    store = Store(tmp_path / "jobs.db")
    first = store.add_request([{"listingId": "lst_1", "title": "Engineer", "company": "Acme"}], True)
    second = store.add_request([{"jobUrl": "https://jobs.example.com/2", "title": "", "company": ""}], False)
    store.close()
    store = Store(tmp_path / "jobs.db")
    assert store.requests() == [first, second] and first.id != second.id
    store.end_request(first)
    assert store.requests() == [second]
    store.close()


def test_applied_csv_has_the_columns_and_a_page_cannot_make_a_formula_of_a_cell(tmp_path: Path) -> None:
    path = tmp_path / "applied.csv"
    write_applied(path, [Sent('=HYPERLINK("http://x")', "+1 Engineer", "L", "https://u", "submitted", "2026-11-04T08:00:00", "filled", "@cmd evidence", "https://u/thanks", "/shots/h.png", "page text\nline two")])
    with path.open(newline="", encoding="utf-8-sig") as file:
        rows = list(csv.reader(file))
    assert rows[0] == list(COLUMNS)
    assert rows[1] == [
        "2026-11-04T08:00:00", "'=HYPERLINK(\"http://x\")", "'+1 Engineer", "sent and confirmed", "'@cmd evidence", "https://u", "https://u/thanks", "/shots/h.png", "filled",
        "page text\nline two",
    ]  # fmt: skip
    assert not path.with_name("applied.csv.tmp").exists()


def test_a_status_this_version_does_not_know_is_said_as_it_comes() -> None:
    assert sent_word("waiting_for_sun") == "waiting for sun"


def test_a_time_the_store_wrote_in_utc_is_shown_on_the_persons_own_clock() -> None:
    moment = datetime.fromisoformat("2026-11-05T10:00:00+00:00").astimezone()
    assert when_short("2026-11-05T10:00:00+00:00") == moment.strftime("%Y-%m-%d %H:%M")
    assert when_short("2026-11-05T10:00:00") == "2026-11-05 10:00"
