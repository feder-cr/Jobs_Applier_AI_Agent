"""The person's details and search as lines of a form, and what the API is told when a line changes."""

from __future__ import annotations

import pytest

from aihawk.countries import NAMES, country_code, country_name
from aihawk.profile import by_line, details_lines, empty_lines, read_details, read_search, search_lines
from fake_api import DETAILS, NO_DETAILS, NO_SEARCH, SEARCH


def values(lines: list) -> dict[str, str]:
    return {line.name: line.value for line in lines}


def test_the_form_shows_what_the_account_has_and_fills_in_only_what_it_does_not() -> None:
    shown = values(details_lines(DETAILS, {"phone": "+49 30 23125 123", "linkedin": "https://linkedin.com/in/jane"}))
    assert shown["phone"] == "+13125550142" and shown["linkedin"] == "https://linkedin.com/in/jane"
    assert (shown["country"], shown["authorized"], shown["needsSponsorship"]) == ("United States", "yes", "no")


def test_a_right_to_work_is_never_guessed_from_a_country() -> None:
    shown = values(details_lines(NO_DETAILS, {"country": "DE"}))
    assert (shown["country"], shown["authorized"], shown["needsSponsorship"]) == ("Germany", "", "")
    assert values(details_lines(NO_DETAILS))["country"] == ""


def test_a_form_left_as_it_was_tells_the_api_the_same_details() -> None:
    told, problems = read_details(values(details_lines(DETAILS)), DETAILS)
    assert problems == {} and told == {**DETAILS}


def test_one_line_changed_alone_tells_only_that_line() -> None:
    assert read_details({"phone": " +1 312 555 0199 "}, DETAILS) == ({"phone": "+1 312 555 0199"}, {})
    assert read_details({"linkedin": "linkedin.com/in/jane"}, DETAILS)[0] == {"linkedin": "https://linkedin.com/in/jane"}
    assert read_details({"city": ""}, DETAILS)[0] == {"city": None}


def test_the_right_to_work_is_of_the_country_of_the_form_and_the_other_countries_stay() -> None:
    told, _ = read_details({"country": "Germany", "authorized": "yes", "needsSponsorship": "no"}, DETAILS)
    assert told["country"] == "DE"
    assert told["workAuthorizations"] == [{"country": "DE", "authorized": True, "needsSponsorship": False}, *DETAILS["workAuthorizations"]]
    # One of the two alone is enough where the other is known, and not where it is not.
    assert read_details({"needsSponsorship": "yes"}, DETAILS)[0]["workAuthorizations"] == [{"country": "US", "authorized": True, "needsSponsorship": True}]
    assert read_details({"authorized": "yes"}, NO_DETAILS)[1] == {"needsSponsorship": "Companies ask for both answers."}


def test_what_cannot_be_read_is_said_by_its_line() -> None:
    assert read_details({"country": "Atlantis"}, DETAILS)[1] == {"country": "Type a country, like Germany, or its two letters."}
    assert read_details({"authorized": "maybe"}, DETAILS)[1] == {"authorized": "Answer yes or no."}
    assert empty_lines(details_lines(NO_DETAILS), {**values(details_lines(DETAILS)), "phone": " ", "city": ""}) == {"phone": "Needed."}


def test_what_an_earlier_version_looked_for_takes_its_place_line_by_line() -> None:
    assert values(search_lines(SEARCH))["places"] == "Berlin"
    lines = values(search_lines({**NO_SEARCH, "titles": ["Read From The Resume"], "postedWithinDays": 7}, {"titles": ["Python Engineer"], "places": ["Milan", "Italy"], "exclude": []}))
    assert (lines["titles"], lines["places"], lines["postedWithinDays"]) == ("Python Engineer", "Milan; Italy", "7")


def test_a_search_is_read_as_it_is_typed() -> None:
    told, problems = read_search({"titles": "Data Engineer, , Analyst,Data Engineer", "places": "", "remote": "no", "exclude": "senior", "postedWithinDays": "7"})
    assert problems == {}
    assert told == {"titles": ["Data Engineer", "Analyst"], "places": [], "remote": False, "exclude": ["senior"], "postedWithinDays": 7}


def test_a_place_with_a_comma_in_it_is_one_place_and_a_form_left_as_it_was_keeps_it() -> None:
    assert read_search({"places": "Austin, TX; Berlin;"})[0] == {"places": ["Austin, TX", "Berlin"]}
    kept = {**SEARCH, "places": ["Austin, TX", "Berlin, Germany"], "exclude": ["senior", "lead"]}
    assert read_search(values(search_lines(kept))) == (kept, {})


@pytest.mark.parametrize(
    ("line", "typed", "problem"),
    [
        ("titles", " , ", "Type at least one job title."), ("titles", ",".join("abcdefghi"), "Up to 8."), ("postedWithinDays", "sixty", "Type a whole number of days, from 1 to 30."),
        ("postedWithinDays", "31", "Type a whole number of days, from 1 to 30."),
    ],
)  # fmt: skip
def test_a_search_that_cannot_run_is_said_by_its_line(line: str, typed: str, problem: str) -> None:
    assert read_search({line: typed})[1] == {line: problem}


def test_the_apis_problems_land_on_their_lines_and_the_rest_is_said_apart() -> None:
    lines = details_lines(DETAILS)
    fields = {"details.postalCode": "Not a postal code.", "details.workAuthorizations.0.country": "Not a country.", "details.shoeSize": "Too large."}
    assert by_line(fields, lines) == ({"postalCode": "Not a postal code.", "country": "Not a country."}, "Too large.")
    assert by_line(None, lines) == ({}, "")


def test_a_country_is_known_by_its_name_its_letters_and_the_names_people_use() -> None:
    assert [country_code(text) for text in ("Germany", " germany ", "de", "DE", "USA", "UK", "Atlantis", "")] == ["DE", "DE", "DE", "DE", "US", "GB", "", ""]
    assert country_name("DE") == "Germany"
    assert all(country_code(country_name(code)) == code for code in NAMES)
