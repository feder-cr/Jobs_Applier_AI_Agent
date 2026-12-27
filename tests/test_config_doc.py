"""The settings, and the page that lists them: exactly the keys the config reads, no more, no fewer."""

from __future__ import annotations

import re
import stat
import sys
from dataclasses import fields
from pathlib import Path

import pytest

from aihawk.config import Config, ConfigError, load_config

ROOT = Path(__file__).resolve().parents[1]


def documented(heading: str) -> set[str]:
    """The names in the first column of the table under a heading."""
    text = (ROOT / "docs" / "configuration.md").read_text(encoding="utf-8")
    return set(re.findall(r"^\| `([^`]+)` \|", text.split(f"## {heading}\n")[1].split("\n## ")[0], flags=re.MULTILINE))


def test_every_key_the_config_reads_is_documented_and_no_other() -> None:
    assert documented("aihawk.yaml") == {field.name for field in fields(Config) if field.name != "workspace"}


def test_every_variable_of_the_environment_is_documented_and_no_other() -> None:
    source = "".join(path.read_text(encoding="utf-8") for path in (ROOT / "src" / "aihawk").glob("*.py"))
    assert documented("Environment variables") == set(re.findall(r'"(AIHAWK_[A-Z_]+)"', source)) | {"NO_COLOR"}


@pytest.mark.parametrize("text", ["a: [", "- a"])
def test_settings_that_cannot_be_used_are_refused(tmp_path: Path, text: str) -> None:
    (tmp_path / "aihawk.yaml").write_text(text, encoding="utf-8")
    with pytest.raises(ConfigError):
        load_config(tmp_path)


def test_the_settings_of_an_earlier_version_load_and_are_left_as_they_are(tmp_path: Path) -> None:
    text = "# my notes\ngoals: Senior work.\nmax_age_days: 30\nfilters: {include: [python]}\ndatabase: https://example.com/manifest.json\n"
    (tmp_path / "aihawk.yaml").write_text(text, encoding="utf-8")
    assert load_config(tmp_path) == Config(tmp_path)
    assert (tmp_path / "aihawk.yaml").read_text(encoding="utf-8") == text


def test_a_key_is_kept_for_its_owner_alone_also_over_a_file_others_could_read(tmp_path: Path) -> None:
    config = Config(tmp_path)
    config.account_file.write_text("old", encoding="utf-8")
    config.account_file.chmod(0o644)
    config.save_account(" ahk_new \n")
    assert config.account_key() == "ahk_new"
    if sys.platform != "win32":
        assert stat.S_IMODE(config.account_file.stat().st_mode) == 0o600


def test_a_key_saved_with_a_byte_order_mark_is_read(tmp_path: Path) -> None:
    # Windows editors write one at the start of a text file: it is not part of what the file says.
    (tmp_path / "account").write_bytes(b"\xef\xbb\xbfahk_typed\n")
    assert Config(tmp_path).account_key() == "ahk_typed"


def test_the_plan_chosen_here_is_kept_and_anything_else_is_none(tmp_path: Path) -> None:
    config = Config(tmp_path / "new")
    assert config.chosen_plan() == ""
    config.choose_plan("claude")
    assert config.chosen_plan() == "claude"
    config.plan_file.write_text("gemini", encoding="utf-8")
    assert config.chosen_plan() == ""
