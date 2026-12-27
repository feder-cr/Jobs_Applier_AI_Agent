"""What AIHawk remembers on this computer, in one SQLite file: the jobs that were tried, the scores, and what was asked of the API
and not yet answered. The applications themselves are the API's; the rows here are a copy, so that a job is never sent twice."""

from __future__ import annotations

import csv
import json
import os
import sqlite3
import uuid
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path

from aihawk.posting import posting_key
from aihawk.shapes import Application

# The table of the version that opened a browser, column by column: that version still opens this file, if it is ever put back.
SCHEMA = """
CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    company TEXT NOT NULL,
    title TEXT NOT NULL,
    location TEXT NOT NULL,
    url TEXT NOT NULL,
    apply_url TEXT NOT NULL,
    description TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'new',
    score REAL,
    lexical REAL NOT NULL DEFAULT 0,
    note TEXT,
    sent_at TEXT,
    final_url TEXT,
    verdict TEXT,
    verdict_evidence TEXT,
    page_text TEXT,
    screenshot TEXT,
    first_seen TEXT NOT NULL,
    updated TEXT NOT NULL,
    cost REAL,
    reason TEXT,
    key TEXT
);
CREATE TABLE IF NOT EXISTS answers (name TEXT PRIMARY KEY, value TEXT NOT NULL, source TEXT NOT NULL, updated TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS state (name TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS requests (id TEXT PRIMARY KEY, review INTEGER NOT NULL, jobs TEXT NOT NULL, made_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS scores (listing_id TEXT PRIMARY KEY, score REAL NOT NULL);
"""
# Columns the table did not always have.
LATER_COLUMNS = {"cost": "REAL", "reason": "TEXT", "key": "TEXT", "application_id": "TEXT", "api_status": "TEXT"}
# 7: the applications go through the API. Every row has the key of its posting, whichever version wrote it.
VERSION = 7

# What an earlier version calls a job that is never sent again, and one that was tried and may be.
SUBMITTED = ("submitted", "unconfirmed")
NOT_SENT = ("refused", "blocked", "failed")
# What the API's statuses are for an earlier version: one on its way is never to be sent again either.
BEFORE = {"sent": "submitted", "failed": "failed"}
# The statuses of an application that is still going somewhere: being prepared or sent, or waiting for the person.
WAITING = ("needs_review", "needs_answers")
OPEN = ("sending", *WAITING)
# The sign each tried job has in the lists, and what its status says in plain words.
SENT_MARKS = {
    "sending": "…", "needs_review": "!", "needs_answers": "!", "sent": "✓", "not_confirmed": "?",
    "submitted": "✓", "unconfirmed": "?", "refused": "✗", "blocked": "✗", "failed": "✗",
}  # fmt: skip
SENT_WORDS = {
    "sending": "on its way",
    "needs_review": "ready to review",
    "needs_answers": "needs your answers",
    "sent": "sent",
    "not_confirmed": "sent, not confirmed",
    "submitted": "sent and confirmed",
    "unconfirmed": "sent, not confirmed",
    "refused": "refused by the form",
    "blocked": "not sent",
    "failed": "not sent",
}
# A spreadsheet runs a cell that starts like a formula; such a cell is written as text.
FORMULA_START = ("=", "+", "-", "@", "\t", "\r")
COLUMNS = ("When", "Company", "Role", "Status", "What the page said", "Posting", "Final address", "Screenshot", "What was filled", "Page text")


@dataclass(frozen=True)
class Sent:
    """A job that was tried: what it was, when, how it went, and what the page said when an earlier version kept that."""

    company: str
    title: str
    location: str
    url: str
    status: str
    when: str
    note: str = ""
    evidence: str = ""
    final_url: str = ""
    screenshot: str = ""
    page_text: str = ""


@dataclass(frozen=True)
class Request:
    """Jobs the person asked to apply to, kept before the API is asked: the same id asked again is the same applications."""

    id: str
    review: bool
    # Each with the listingId or the jobUrl the API takes, and the title and the company the person reads.
    jobs: list[dict[str, str]]


def _now() -> str:
    return datetime.now(UTC).isoformat(timespec="seconds")


def sent_word(status: str) -> str:
    """A status in plain words; one this version does not know is said as it comes."""
    return SENT_WORDS.get(status, status.replace("_", " "))


def inert(cell: str) -> str:
    return "'" + cell if cell.startswith(FORMULA_START) else cell


def write_applied(path: Path, sent: list[Sent]) -> None:
    """applied.csv, written whole beside itself and renamed over the old one, so it is never half written."""
    temp = path.with_name(path.name + ".tmp")
    with temp.open("w", newline="", encoding="utf-8-sig") as out:
        writer = csv.writer(out)
        writer.writerow(COLUMNS)
        for item in sent:
            cells = (item.when, item.company, item.title, sent_word(item.status), item.evidence or item.note, item.url, item.final_url, item.screenshot, item.note, item.page_text)
            writer.writerow(inert(cell) for cell in cells)
    os.replace(temp, path)


class Store:
    def __init__(self, path: Path) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        self._db = sqlite3.connect(path)
        self._db.row_factory = sqlite3.Row
        self._db.executescript(SCHEMA)
        if self._version() < VERSION:
            self._upgrade()

    def _version(self) -> int:
        return self._db.execute("PRAGMA user_version").fetchone()[0]

    def _upgrade(self) -> None:
        with self._db:
            # Another run may have started the same upgrade: this one waits for it, and looks again.
            self._db.execute("BEGIN IMMEDIATE")
            if self._version() >= VERSION:
                return
            columns = {row["name"] for row in self._db.execute("PRAGMA table_info(jobs)")}
            for name, kind in LATER_COLUMNS.items():
                if name not in columns:
                    self._db.execute(f"ALTER TABLE jobs ADD COLUMN {name} {kind}")
            rows = self._db.execute("SELECT rowid, url FROM jobs").fetchall()
            self._db.executemany("UPDATE jobs SET key = ? WHERE rowid = ?", [(posting_key(row["url"]), row["rowid"]) for row in rows])
            self._db.execute("CREATE INDEX IF NOT EXISTS jobs_key ON jobs (key)")
            self._db.execute(f"PRAGMA user_version = {VERSION}")

    def close(self) -> None:
        self._db.close()

    # The jobs tried.

    def sent_before(self, urls: list[str]) -> set[str]:
        """Of these links, the ones whose posting an earlier version sent, under whichever link: the API does not know of them."""
        marks = ",".join("?" * len(SUBMITTED))
        rows = self._db.execute(f"SELECT key FROM jobs WHERE application_id IS NULL AND status IN ({marks})", SUBMITTED)
        keys = {row["key"] for row in rows}
        return {url for url in urls if posting_key(url) in keys}

    def keep(self, applications: list[Application]) -> list[tuple[str, Application]]:
        """The applications as the API tells them, kept beside the jobs of an earlier version; the ones whose status changed since
        they were last kept, each with the status it had."""
        changed = []
        with self._db:
            for item in applications:
                was = self._db.execute("SELECT api_status FROM jobs WHERE application_id = ?", (item["applicationId"],)).fetchone()
                if was and was["api_status"] == item["status"]:
                    continue
                if was:
                    changed.append((was["api_status"], item))
                self._write(item)
        return changed

    def _write(self, item: Application) -> None:
        url, failure = item["url"] or "", item["failure"]
        status = BEFORE.get(item["status"], "unconfirmed")
        key = posting_key(url) if url else None
        self._db.execute(
            "INSERT INTO jobs (id, company, title, location, url, apply_url, description, first_seen, updated, application_id, key)"
            " VALUES (?, ?, ?, '', ?, ?, '', ?, ?, ?, ?) ON CONFLICT(id) DO NOTHING",
            (f"application:{item['applicationId']}", item["company"] or "", item["title"] or "", url, url, item["createdAt"], _now(), item["applicationId"], key),
        )
        self._db.execute(
            "UPDATE jobs SET api_status = ?, status = ?, sent_at = ?, note = ?, reason = ?, updated = ? WHERE application_id = ?",
            (item["status"], status, item["sentAt"], failure["message"] if failure else "", failure["reason"] if failure else "", item["updatedAt"], item["applicationId"]),
        )
        if key and status in SUBMITTED:
            # The same posting as an earlier version listed it: were that version put back, it would offer to send it again.
            self._db.execute("DELETE FROM jobs WHERE key = ? AND application_id IS NULL AND status NOT IN (?, ?)", (key, *SUBMITTED))

    def sent(self, earlier: bool = False) -> list[Sent]:
        """Every job tried, the newest first; with `earlier`, only those an earlier version tried, which the API does not know of."""
        tried = (*SUBMITTED, *NOT_SENT)
        rows = self._db.execute(
            f"SELECT * FROM jobs WHERE status IN ({','.join('?' * len(tried))}) {'AND application_id IS NULL' if earlier else ''} ORDER BY COALESCE(sent_at, updated) DESC", tried)
        return [
            Sent(row["company"], row["title"], row["location"], row["url"], row["api_status"] or row["status"], row["sent_at"] or row["updated"],
                 row["note"] or "", row["verdict_evidence"] or "", row["final_url"] or "", row["screenshot"] or "", row["page_text"] or "")
            for row in rows
        ]

    # What was asked of the API and not yet answered.

    def add_request(self, jobs: list[dict[str, str]], review: bool) -> Request:
        request = Request(str(uuid.uuid4()), review, jobs)
        with self._db:
            self._db.execute("INSERT INTO requests VALUES (?, ?, ?, ?)", (request.id, int(review), json.dumps(jobs), _now()))
        return request

    def requests(self) -> list[Request]:
        """The oldest first. One that is still here was asked and its answer never came: AIHawk was closed, or the connection was lost."""
        return [Request(row["id"], bool(row["review"]), json.loads(row["jobs"])) for row in self._db.execute("SELECT * FROM requests ORDER BY rowid")]

    def end_request(self, request: Request) -> None:
        with self._db:
            self._db.execute("DELETE FROM requests WHERE id = ?", (request.id,))

    # The scores of the jobs, so that a job read once is not paid for again.

    def scores(self) -> dict[str, float]:
        return {row["listing_id"]: row["score"] for row in self._db.execute("SELECT * FROM scores")}

    def add_scores(self, scores: dict[str, float]) -> None:
        with self._db:
            self._db.executemany("INSERT OR REPLACE INTO scores VALUES (?, ?)", scores.items())

    def forget_scores(self) -> None:
        """Another resume, or another search: every job is read again."""
        with self._db:
            self._db.execute("DELETE FROM scores")

    # What an earlier version knew of the person, and AIHawk's own state.

    def answers(self) -> dict[str, str]:
        """The answers an earlier version kept. The password it made for the job sites is not one: it is sealed, and stays so."""
        return {row["name"]: row["value"] for row in self._db.execute("SELECT name, value FROM answers ORDER BY rowid") if not row["value"].startswith("sealed:")}

    def state(self, name: str) -> str:
        """One value of AIHawk's own state; empty when it was never set."""
        row = self._db.execute("SELECT value FROM state WHERE name = ?", (name,)).fetchone()
        return row["value"] if row else ""

    def set_state(self, name: str, value: str) -> None:
        """One value of AIHawk's own state; an empty value removes it."""
        with self._db:
            if value:
                self._db.execute("INSERT OR REPLACE INTO state (name, value) VALUES (?, ?)", (name, value))
            else:
                self._db.execute("DELETE FROM state WHERE name = ?", (name,))
