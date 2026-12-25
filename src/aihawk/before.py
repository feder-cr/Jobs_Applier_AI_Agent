"""What an earlier version of AIHawk left on this computer. It read the resume with a model, searched jobs it downloaded and
filled the forms in a browser. What it knew of the person fills in the first forms here, so nobody types it twice. Its files stay
as they are, but for the two folders of downloads."""

from __future__ import annotations

import shutil
from pathlib import Path
from typing import Any

from aihawk.config import Config, read_settings
from aihawk.countries import country_code
from aihawk.store import Store

# Its answers, by the name it kept each under, and the detail each one is now.
DETAILS = {
    "first_name": "firstName", "last_name": "lastName", "surname": "lastName", "phone": "phone", "postal_code": "postalCode", "postcode": "postalCode",
    "zip": "postalCode", "zip_code": "postalCode", "state": "state", "linkedin": "linkedin", "github": "github", "website": "website",
}  # fmt: skip


def was_here(config: Config) -> bool:
    """Whether an earlier version read a resume here: its person knows AIHawk as a program that sends nothing to anyone."""
    return (config.workspace / "cv.md").is_file() or resume(config) is not None


def resume(config: Config) -> Path | None:
    """The file the person gave it."""
    return next(iter(sorted((config.data_dir / "cvs").glob("original-cv.*"))), None)


def resume_name(config: Config) -> str:
    """What the person called that file: it was kept under a name of its own."""
    name = config.data_dir / "cvs" / "cv-name.txt"
    kept = resume(config)
    return (name.read_text(encoding="utf-8").strip() if name.is_file() else "") or (kept.name if kept else "")


def details(config: Config, store: Store) -> dict[str, str]:
    """The person's details, as far as it knew them."""
    answers = store.answers()
    found = {DETAILS[name]: value for name, value in answers.items() if name in DETAILS}
    if place := answers.get("city") or answers.get("location"):
        found.setdefault("city", place.split(",")[0].strip())
    countries = _filters(config).get("countries")
    code = country_code(answers.get("country", "")) or (country_code(str(countries[0])) if isinstance(countries, list) and len(countries) == 1 else "")
    return {**found, **({"country": code} if code else {})}


def search(config: Config) -> dict[str, Any]:
    """What the person was looking for: the first wordings of the role, the places, the words left out and the days."""
    filters = _filters(config)
    places, cities = _words(filters.get("locations")), _words(filters.get("cities"))
    if filters.get("countries"):
        # Read from the resume: every town within a commute, then the country in two languages. The first of each says it all.
        places = [*cities[:1], *[place for place in places if place not in cities][:1]]
    found: dict[str, Any] = {"titles": _role(filters)[:3], "places": places[:8], "exclude": _words(filters.get("exclude"))[:20]}
    days = read_settings(config.workspace).get("max_age_days")
    if isinstance(days, int) and days > 0:
        found["postedWithinDays"] = min(days, 30)
    return {name: value for name, value in found.items() if value}


def _filters(config: Config) -> dict[str, Any]:
    filters = read_settings(config.workspace).get("filters")
    return filters if isinstance(filters, dict) else {}


def _role(filters: dict[str, Any]) -> list[str]:
    """The wordings of the plan's first node, which is the role; the words alone when there is no plan, or one written by hand
    that cannot be read."""
    try:
        return [str(form["text"]) for form in filters["plan"]["nodes"][0]["forms"]]
    except (KeyError, IndexError, TypeError):
        return _words(filters.get("include"))


def _words(value: object) -> list[str]:
    return [item for item in value if isinstance(item, str) and item.strip()] if isinstance(value, list) else []


def tidy(config: Config) -> None:
    """The jobs it downloaded, up to 2.6 GB, and its browser's log: nothing reads them any more."""
    for name in ("library", "index", "browser"):
        shutil.rmtree(config.data_dir / name, ignore_errors=True)


def browser_profile(config: Config) -> Path | None:
    """Its browser's folder, where the person may still be signed in to their mail. Only they decide that it goes."""
    folder = config.workspace / "browser-profile"
    return folder if folder.is_dir() else None


def forget_browser(config: Config) -> None:
    """Deletes that folder, once the person said so."""
    shutil.rmtree(config.workspace / "browser-profile", ignore_errors=True)
