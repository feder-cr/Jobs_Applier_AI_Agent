"""What an earlier version left on the computer: it fills in the first forms, and stays as it is but for the downloads."""

from __future__ import annotations

import sqlite3
from pathlib import Path

import pytest

from aihawk import before
from aihawk.config import Config, load_config
from aihawk.store import Store

# As the version before wrote it, for an invented person. Reading a resume filled in the search.
OLD_SETTINGS = """
goals: Senior Python work.
max_age_days: 60
model: some/model
filters:
  include: [Python Engineer, Python Developer]
  exclude: [intern]
  locations: [Berlin, Berlino, Germany, Germania]
  countries: [de]
  cities: [Berlin, Berlino, Potsdam]
  plan:
    nodes:
      - {id: role, weight: 1.5, forms: [{text: Python Engineer, weight: 1.0}, {text: Python Developer, weight: 0.9}, {text: Backend Engineer, weight: 0.8}, {text: Coder, weight: 0.1}]}
      - {id: senior, weight: 0.5, forms: [{text: Senior, weight: 1.0}]}
    arcs: []
"""


@pytest.fixture
def config(tmp_path: Path) -> Config:
    (tmp_path / "aihawk.yaml").write_text(OLD_SETTINGS, encoding="utf-8")
    (tmp_path / "cv.md").write_text("# Ada", encoding="utf-8")
    cvs = tmp_path / "data" / "cvs"
    cvs.mkdir(parents=True)
    (cvs / "original-cv.pdf").write_bytes(b"%PDF-1.4")
    (cvs / "cv-name.txt").write_text("Ada-Example.pdf", encoding="utf-8")
    connection = sqlite3.connect(tmp_path / "data" / "jobs.db")
    connection.executescript((Path(__file__).parent / "stores" / "v6.sql").read_text(encoding="utf-8"))
    connection.close()
    return load_config(tmp_path)


def test_the_old_answers_are_the_details_as_far_as_they_go(config: Config) -> None:
    store = Store(config.store_file)
    assert before.details(config, store) == {
        "phone": "+49 30 23125 123", "city": "Berlin", "linkedin": "https://linkedin.com/in/ada-example", "postalCode": "10115", "country": "DE",
    }  # fmt: skip
    store.close()


def test_the_old_plan_is_the_first_search_the_role_in_its_first_wordings_and_the_place_said_once(config: Config) -> None:
    assert before.search(config) == {
        "titles": ["Python Engineer", "Python Developer", "Backend Engineer"], "places": ["Berlin", "Germany"], "exclude": ["intern"], "postedWithinDays": 30,
    }  # fmt: skip


def test_places_the_person_typed_themselves_are_all_kept(config: Config) -> None:
    (config.workspace / "aihawk.yaml").write_text("filters: {include: [Analyst], locations: [Lyon, Remote, Geneva]}", encoding="utf-8")
    assert before.search(config) == {"titles": ["Analyst"], "places": ["Lyon", "Remote", "Geneva"]}


@pytest.mark.parametrize("text", ["filters: [python]", "filters: {plan: {nodes: 3}, locations: Rome}", "max_age_days: sixty", ""])
def test_settings_nobody_can_read_fill_in_nothing_and_stop_nothing(tmp_path: Path, text: str) -> None:
    (tmp_path / "aihawk.yaml").write_text(text, encoding="utf-8")
    assert before.search(load_config(tmp_path)) == {}


def test_the_old_resume_is_found_with_the_name_the_person_gave_it(config: Config, tmp_path: Path) -> None:
    kept = before.resume(config)
    assert kept and kept.name == "original-cv.pdf" and before.resume_name(config) == "Ada-Example.pdf"
    assert before.was_here(config)
    assert not before.was_here(Config(tmp_path / "another"))


def test_the_downloads_go_and_all_that_is_the_persons_stays(config: Config) -> None:
    for name in ("library", "index", "browser"):
        (config.data_dir / name).mkdir()
        (config.data_dir / name / "part.parquet").write_bytes(b"x")
    profile = config.workspace / "browser-profile"
    profile.mkdir()
    (config.data_dir / "secret.key").write_bytes(b"x")
    (config.workspace / "key").write_text("sk-orca-invented", encoding="utf-8")
    before.tidy(config)
    before.tidy(config)
    left = {path.relative_to(config.workspace).as_posix() for path in config.workspace.rglob("*") if path.is_file()}
    assert left == {"aihawk.yaml", "cv.md", "key", "data/cvs/original-cv.pdf", "data/cvs/cv-name.txt", "data/jobs.db", "data/secret.key"}
    # The browser's folder holds the sign-in to their mail: only they decide that it goes.
    assert before.browser_profile(config) == profile
    before.forget_browser(config)
    assert before.browser_profile(config) is None
