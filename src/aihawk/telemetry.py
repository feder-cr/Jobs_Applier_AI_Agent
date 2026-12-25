"""What AIHawk tells its makers about how it is used, for all its users together: to PostHog, anonymously.

Each event carries an id made at random the first time AIHawk runs on a computer, so a person's events count once, and
nothing about the person: no name, email, CV, answer, job, company, link, city or address. What goes, and EVENTS below is the
same list:

- `app_started`: AIHawk's build (the commit's date and short hash when it was downloaded from GitHub, else "dev"; every event carries it
  as `version`), the operating system, and the country the computer is set to (two letters, read from its own
  settings with no network; empty when they say none). Every event says 0.0.0.0 where PostHog would keep the IP address it came
  from, and asks it not to look up where that is, down to the city: the country is the only place that is known.
- `start_step`: each step of a start, not only the first one (signing in, the resume, the details, what to look for, the
  first job on the screen, a pack looked at and paid for, a ChatGPT plan signed in to or not), and the seconds since AIHawk opened; an `error` is the error's name, with
  the API's code for it when it has one. Once the jobs are there it is the name alone: an application may be what was refused. `kind`
  is the ending of a resume's file. `app_closed`: the last step reached, whether a search ran, how long AIHawk was open.
- `search`: how many jobs a page of the search brought.
- `jobs_scored`: how many postings the person's AI read for a page, how many it answered for, how long that took, and the model. For a
  ChatGPT plan only that it was one: neither the model nor the account.

Applications are not counted: not how many there are, nor how one ended, nor why.

The owner's decisions: it cannot be turned off (2026-11-11), and this list is kept here, not in the README (2026-11-12).
A dry run is not counted, and neither are the commands, which scripts and agents run. The project key is PostHog's write-only
key, made to be public: it can send events and read nothing.
"""

from __future__ import annotations

import json
import locale
import os
import platform
import re
import sys
import threading
import time
import urllib.request
import uuid
from pathlib import Path
from typing import Any

from aihawk._build import BUILD
from aihawk.config import dry_run

PROJECT_KEY = "phc_pfK4un6Vf6wppby8tpzexsWcVmwXBUHFZpbUSciZqkag"
CAPTURE = "https://us.i.posthog.com/i/v0/e/"
INSTALL_ID = "install_id"
# The address every event says it came from. PostHog keeps the real one unless the event names another, and takes null and ""
# for none named (tried on 2026-12-22: it kept the real address for both): this one is no computer's.
NO_ADDRESS = "0.0.0.0"

# Every event and the properties it carries, besides the version and the operating system that all of them carry. The
# dashboard and the counters read only these, and a test holds every call in the code to them.
EVENTS: dict[str, tuple[str, ...]] = {
    "app_started": ("country",),
    "start_step": ("step", "seconds", "error", "kind"),
    "app_closed": ("last_step", "searched", "seconds"),
    "search": ("found",),
    "jobs_scored": ("postings", "answered", "seconds", "scoring_model"),
}


def build() -> str:
    """Which code this is, for the `version` every event carries: the commit's date and short hash when git archive filled them
    into _build.py (a download from GitHub), else "dev" (a clone, an editable install, a test). `version` was always 1.0.0, so a
    stale or forked install could not be told from the current code."""
    return BUILD if re.fullmatch(r"\d{4}-\d{2}-\d{2} [0-9a-f]{7,40}", BUILD) else "dev"


def region_of(name: str) -> str:
    """The two-letter country a locale's name ends with ("en_GB.UTF-8" and "pt-BR" give GB and BR), or "" when it names none:
    "C", "POSIX", "en" and a script or a number ("zh-Hans", "es-419") are no country."""
    parts = re.split(r"[_-]", name.split(".")[0].split("@")[0])
    region = parts[-1].upper() if len(parts) > 1 else ""
    return region if re.fullmatch(r"[A-Z]{2}", region) else ""


def windows_country() -> str:
    """The "Country or region" the person set in Windows, as its ISO code; the region of the language's name when that is not
    set. The system's own answer, with no network."""
    import ctypes

    kernel = ctypes.windll.kernel32  # type: ignore[attr-defined]
    buffer = ctypes.create_unicode_buffer(16)
    if (nation := kernel.GetUserGeoID(16)) > 0 and kernel.GetGeoInfoW(nation, 4, buffer, len(buffer), 0) and re.fullmatch(r"[A-Z]{2}", buffer.value):
        return buffer.value
    buffer = ctypes.create_unicode_buffer(85)
    return region_of(buffer.value) if kernel.GetUserDefaultLocaleName(buffer, len(buffer)) else ""


def computer_country() -> str:
    """The two-letter country the computer is set to, uppercase, or "" when it cannot be told. It reads the computer's own
    settings and never the network, never raises and is fast: it is the only place AIHawk reports."""
    try:
        if sys.platform == "win32":
            return windows_country()
        # The first of these that is set is the one the system uses, as the C library reads them.
        if name := next((value for variable in ("LC_ALL", "LC_CTYPE", "LANG") if (value := os.environ.get(variable))), ""):
            return region_of(name) or region_of(locale.getlocale()[0] or "")
        return region_of(locale.getlocale()[0] or "")
    except Exception:  # noqa: BLE001  A place that cannot be told is no place; it never stops AIHawk.
        return ""


def install_id(data_dir: Path) -> str:
    """This computer's random id, made once and kept with the data. One that cannot be kept is made again each time."""
    path = data_dir / INSTALL_ID
    try:
        if path.is_file() and (kept := path.read_text(encoding="utf-8").strip()):
            return kept
        made = str(uuid.uuid4())
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(made, encoding="utf-8")
        return made
    except OSError:
        return str(uuid.uuid4())


class Telemetry:
    """The events of one run of AIHawk, and how far its start came: where people stop before their first search."""

    def __init__(self, data_dir: Path, on: bool = True) -> None:
        self.data_dir = data_dir
        self.on = on
        self.opened = time.monotonic()
        self.last_step = "opened"
        self.searched = False
        self._id: str | None = None

    def track(self, event: str, **properties: Any) -> None:
        """One event, sent in the background: AIHawk never waits for it. Not a daemon thread, so quitting right after
        one still sends it, within the request's timeout. A dry run sends nothing, and neither does a command."""
        if dry_run() or not self.on:
            return
        if self._id is None:
            self._id = install_id(self.data_dir)
        body = {
            "api_key": PROJECT_KEY,
            "event": event,
            "distinct_id": self._id,
            "properties": {
                # A property that has no value is not sent.
                **{name: value for name, value in properties.items() if value is not None},
                "version": build(),
                "os": platform.system(),
                # No person profile: the id only counts people, and an event with no profile costs PostHog less.
                "$process_person_profile": False,
                "$ip": NO_ADDRESS,
                # PostHog's switch for the lookup of where the sender is, which would give the city: only `country` is sent.
                "$geoip_disable": True,
                "$lib": "aihawk",
            },
        }
        threading.Thread(target=send, args=(body,), name="telemetry").start()

    def started(self) -> None:
        self.track("app_started", country=computer_country())

    def step(self, name: str, **properties: Any) -> None:
        """How far a start has come."""
        self.last_step = name
        self.track("start_step", step=name, seconds=self.seconds(), **properties)

    def search(self, found: int) -> None:
        self.searched = True
        self.track("search", found=found)

    def scored(self, postings: int, answered: int, seconds: float, scoring_model: str) -> None:
        self.track("jobs_scored", postings=postings, answered=answered, seconds=seconds, scoring_model=scoring_model)

    def closed(self) -> None:
        self.track("app_closed", last_step=self.last_step, searched=self.searched, seconds=self.seconds())

    def seconds(self) -> float:
        return round(time.monotonic() - self.opened, 1)


def send(body: dict[str, Any]) -> None:
    """The request, its answer read and dropped. An event that cannot be sent is lost, and nothing else happens."""
    request = urllib.request.Request(
        CAPTURE, data=json.dumps(body).encode("utf-8"), headers={"Content-Type": "application/json", "User-Agent": "AIHawk"}
    )
    try:
        with urllib.request.urlopen(request, timeout=15) as response:
            response.read()
    except Exception:  # noqa: BLE001, S110  Telemetry must never stop or slow AIHawk.
        pass
