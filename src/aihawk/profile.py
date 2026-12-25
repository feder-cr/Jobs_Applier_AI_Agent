"""The person's details and what they look for, as lines of a form: what each asks, what it holds now, and what the API is told."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from aihawk.countries import country_code, country_name
from aihawk.shapes import Details, Search

YES, NO = "yes", "no"
# What stands between several values of a line. A place has commas of its own, as in Austin, TX.
BETWEEN = {"titles": ",", "places": ";", "exclude": ","}


@dataclass(frozen=True)
class Line:
    """One line of a form: the name the API has for it, what the person reads, and what it holds."""

    name: str
    label: str
    value: str = ""
    # What an empty line shows, faintly.
    hint: str = ""
    # Answered with yes or no, not typed.
    yes_no: bool = False
    # May stay empty, which its hint says when it has nothing else to say.
    optional: bool = False


def details_lines(details: Details, known: dict[str, str] | None = None) -> list[Line]:
    """The details as they are on the account; `known` fills in what it does not have."""
    now = {name: value or (known or {}).get(name, "") for name, value in details.items() if name != "workAuthorizations"}
    country = str(now["country"])
    allowed = next((item for item in details["workAuthorizations"] if item["country"] == country), None)
    return [
        Line("firstName", "First name", now["firstName"]),
        Line("lastName", "Last name", now["lastName"]),
        Line("email", "Email", now["email"], "you@example.com"),
        Line("phone", "Phone", now["phone"], "with the country's code, like +1 312 555 0142"),
        Line("country", "Country you live in", country_name(country) if country else "", "like Germany or DE"),
        Line("postalCode", "Postal code", now["postalCode"]),
        Line("city", "City", now["city"], optional=True),
        Line("state", "State or region", now["state"], optional=True),
        Line("authorized", "May you work there?", _yes_no(allowed and allowed["authorized"]), yes_no=True),
        Line("needsSponsorship", "Need a visa sponsor?", _yes_no(allowed and allowed["needsSponsorship"]), yes_no=True),
        Line("linkedin", "LinkedIn", now["linkedin"], optional=True),
        Line("github", "GitHub", now["github"], optional=True),
        Line("website", "Website", now["website"], optional=True),
    ]


def read_details(values: dict[str, str], details: Details) -> tuple[dict[str, Any], dict[str, str]]:
    """What to tell the API, and what is wrong with a line, by its name. Only the lines given are told: `aihawk profile` changes
    one at a time."""
    told: dict[str, Any] = {name: value.strip() for name, value in values.items() if name not in ("authorized", "needsSponsorship")}
    problems = {}
    if "country" in told and not (code := country_code(told["country"])):
        problems["country"] = "Type a country, like Germany, or its two letters."
    elif "country" in told:
        told["country"] = code
    for name in ("city", "state", "linkedin", "github", "website"):
        if name in told:
            told[name] = told[name] or None
    for name in ("linkedin", "github", "website"):
        if told.get(name) and "://" not in told[name]:
            told[name] = f"https://{told[name]}"
    rights = {name: values[name].strip().lower() for name in ("authorized", "needsSponsorship") if values.get(name, "").strip()}
    problems.update({name: "Answer yes or no." for name, value in rights.items() if value not in (YES, NO)})
    if rights and not problems:
        country = told.get("country") or details["country"]
        before = next((item for item in details["workAuthorizations"] if item["country"] == country), None)
        if before is None and len(rights) < 2:
            missing = next(name for name in ("authorized", "needsSponsorship") if name not in rights)
            problems[missing] = "Companies ask for both answers."
        else:
            now = {**(before or {}), "country": country, **{name: value == YES for name, value in rights.items()}}
            told["workAuthorizations"] = [now, *(item for item in details["workAuthorizations"] if item["country"] != country)]
    return told, problems


def search_lines(search: Search, known: dict[str, Any] | None = None) -> list[Line]:
    """What the account looks for, with what is `known` of it in its place."""
    now = {**search, **{name: value for name, value in (known or {}).items() if value}}
    return [
        Line("titles", "Job titles", ", ".join(now["titles"]), "separated by commas"),
        Line("places", "Where", "; ".join(now["places"]), "like Austin, TX; Berlin. Empty is everywhere", optional=True),
        Line("remote", "Remote jobs too?", _yes_no(now["remote"]), yes_no=True),
        Line("exclude", "Leave out", ", ".join(now["exclude"]), "words in job titles, like senior", optional=True),
        Line("postedWithinDays", "Posted within (days)", str(now["postedWithinDays"]), "1 to 30"),
    ]


def read_search(values: dict[str, str]) -> tuple[dict[str, Any], dict[str, str]]:
    """What to tell the API, and what is wrong with a line, by its name."""
    told: dict[str, Any] = {}
    problems = {}
    for name, sign in BETWEEN.items():
        if name in values:
            told[name] = list(dict.fromkeys(word.strip() for word in values[name].split(sign) if word.strip()))
    if "titles" in told and not told["titles"]:
        problems["titles"] = "Type at least one job title."
    for name, most in (("titles", 8), ("places", 8), ("exclude", 20)):
        if len(told.get(name, [])) > most:
            problems[name] = f"Up to {most}."
    if "remote" in values:
        told["remote"] = values["remote"].strip().lower() != NO
    if "postedWithinDays" in values:
        days = values["postedWithinDays"].strip()
        if days.isdigit() and 1 <= int(days) <= 30:
            told["postedWithinDays"] = int(days)
        else:
            problems["postedWithinDays"] = "Type a whole number of days, from 1 to 30."
    return told, problems


def empty_lines(lines: list[Line], values: dict[str, str]) -> dict[str, str]:
    """The lines of a form that may not stay empty and are."""
    return {line.name: "Needed." for line in lines if not line.optional and not values[line.name].strip()}


def by_line(fields: object, lines: list[Line]) -> tuple[dict[str, str], str]:
    """The problems the API found, by line, and the ones about no line of this form. It names each by a path, such as
    `details.postalCode` or `workAuthorizations.0.country`."""
    names = {line.name for line in lines}
    problems: dict[str, str] = {}
    others = []
    for path, text in fields.items() if isinstance(fields, dict) else ():
        name = next((part for part in str(path).split(".") if part in names), "")
        if name:
            problems[name] = str(text)
        else:
            others.append(str(text))
    return problems, " ".join(others)


def _yes_no(value: bool | None) -> str:
    return "" if value is None else YES if value else NO
