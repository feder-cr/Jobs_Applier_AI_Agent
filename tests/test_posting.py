"""One posting has one key, whichever of its links it is met under."""

from __future__ import annotations

import pytest

from aihawk.posting import posting_key


@pytest.mark.parametrize(
    ("one", "other"),
    [
        ("https://jobs.example.com/12", "http://www.jobs.example.com/12/apply?utm_source=board"),
        ("https://acme.wd5.myworkdayjobs.com/en-US/External/job/Berlin/Engineer_R-7", "https://acme.wd5.myworkdayjobs.com/Careers/job/Munich/Other-Title_R-7"),
    ],
)
def test_two_links_of_one_posting_have_one_key(one: str, other: str) -> None:
    assert posting_key(one) == posting_key(other)


def test_two_postings_have_two_keys() -> None:
    assert posting_key("https://jobs.example.com/12") != posting_key("https://jobs.example.com/13")
    assert posting_key("https://example.com/careers?job=12") != posting_key("https://example.com/careers?job=13")
