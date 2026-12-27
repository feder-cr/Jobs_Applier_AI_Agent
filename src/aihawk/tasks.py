"""The three things the person's own AI is asked to do, from this program's own copy of the website's tasks.json: what the AI is told,
and what its answer looks like. The website names one of them and sends its data. It never sends a prompt, a command or an address."""

from __future__ import annotations

import json
from functools import cache
from importlib.resources import files
from typing import Any

from aihawk.api import clean

MOST_JOBS = 10
LONGEST_RESUME = 60_000
LONGEST_DESCRIPTION = 6_000
# Of a whole task, in characters: more than any true one has.
LONGEST = 400_000
LONGEST_REASON = 400
# What the data of each kind is made of. All else is left out.
PARTS = {
    "score_jobs": {"resume": str, "jobs": list},
    "tailor_resume": {"resume": dict, "job": dict},
    "draft_answers": {"resume": str, "details": list, "job": dict, "questions": list},
}


class NotOurs(Exception):
    """A task this program does not know, or data that is not of its kind."""


@cache
def _file() -> dict[str, Any]:
    return json.loads(files("aihawk").joinpath("tasks.json").read_text(encoding="utf-8"))


def version() -> int:
    return _file()["version"]


def instructions(kind: str) -> str:
    return "\n".join(_file()["tasks"][kind]["instructions"])


def schema(kind: str) -> dict[str, Any]:
    return _file()["tasks"][kind]["output"]


def read_input(kind: Any, given: Any) -> dict[str, Any]:
    """The data of a task, when it is one of the three and what it says it is."""
    if not isinstance(kind, str) or kind not in PARTS or not isinstance(given, dict):
        raise NotOurs("unknown task")
    data = {name: given.get(name) for name in PARTS[kind]}
    if any(not isinstance(data[name], shape) for name, shape in PARTS[kind].items()):
        raise NotOurs("data of another shape")
    jobs = data.get("jobs", [data.get("job")])
    if not 1 <= len(jobs) <= MOST_JOBS or not all(isinstance(job, dict) for job in jobs):
        raise NotOurs("too many jobs, or none")
    if kind == "score_jobs" and not all(isinstance(job.get("listingId"), str) for job in jobs):
        raise NotOurs("a job without its id")
    if kind == "draft_answers" and not all(isinstance(asked, dict) and isinstance(asked.get("fieldId"), str) for asked in data["questions"]):
        raise NotOurs("a question without its id")
    too_long = [len(data["resume"]) > LONGEST_RESUME, *(len(str(job.get("description") or "")) > LONGEST_DESCRIPTION for job in jobs)]
    if any(too_long) or len(json.dumps(data, ensure_ascii=False)) > LONGEST:
        raise NotOurs("more than a task has")
    return data


def read_output(kind: str, data: dict[str, Any], output: Any) -> dict[str, Any]:
    """The AI's answer, when it has the shape of its kind, with only what was asked about. Raises ValueError otherwise. Whether the words
    of a resume or a quote are true is for the website to check, which has what they are held against."""
    if not _holds(schema(kind), output):
        raise ValueError("an answer of another shape")
    if kind == "score_jobs":
        asked = {job["listingId"] for job in data["jobs"]}
        scores = {score["listingId"]: score for score in output["scores"] if score["listingId"] in asked}
        return {"scores": [{**score, "reason": " ".join(clean(score["reason"]).split())[:LONGEST_REASON]} for score in scores.values()]}
    if kind == "draft_answers":
        options = {question["fieldId"]: _values(question) for question in data["questions"]}
        return {"answers": [answer for answer in output["answers"] if answer["fieldId"] in options and _allowed(answer["value"], options[answer["fieldId"]])]}
    return output


def _values(question: dict[str, Any]) -> list[Any]:
    options = question.get("options")
    return [option.get("value") for option in options if isinstance(option, dict)] if isinstance(options, list) else []


def _allowed(values: list[str], options: list[Any]) -> bool:
    return not options or all(value in options for value in values)


def _holds(shape: dict[str, Any], value: Any) -> bool:
    """Whether a value is of this shape, for the few words of JSON Schema that tasks.json uses."""
    if "enum" in shape and value not in shape["enum"]:
        return False
    if shape["type"] == "object":
        fields = shape["properties"]
        return isinstance(value, dict) and value.keys() == fields.keys() and all(_holds(fields[name], value[name]) for name in fields)
    if shape["type"] == "array":
        return isinstance(value, list) and all(_holds(shape["items"], item) for item in value)
    if shape["type"] == "integer":
        return isinstance(value, int) and not isinstance(value, bool)
    return isinstance(value, str)
