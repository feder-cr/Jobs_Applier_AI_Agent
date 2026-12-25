"""The documentation is true where a program can tell: its links, its commands and its prices."""

from __future__ import annotations

import re
import shlex
from pathlib import Path
from urllib.parse import unquote

import click
import pytest

from aihawk import cli

ROOT = Path(__file__).resolve().parents[1]
# What an install or a build brought is not ours.
OTHERS = {"node_modules", ".next", ".pytest_cache", "site-packages"}
PAGES = [path for path in sorted(ROOT.rglob("*.md")) if not OTHERS & set(path.relative_to(ROOT).parts)]
# The README names its pictures by their address on GitHub, so that they also show where it is copied to.
HERE = re.compile(r"https://(?:raw\.githubusercontent\.com/feder-cr/Jobs_Applier_AI_Agent|github\.com/feder-cr/Jobs_Applier_AI_Agent/blob)/main/")
LINK = re.compile(r"\]\(([^)\s]+)\)|(?:src|srcset|href)=\"([^\"]+)\"")


def prose(page: Path) -> str:
    return re.sub(r"^```.*?^```", "", page.read_text(encoding="utf-8"), flags=re.MULTILINE | re.DOTALL)


def links(page: Path) -> set[str]:
    return {one or other for one, other in LINK.findall(prose(page))}


def anchors(page: Path) -> set[str]:
    """The headings, as GitHub names them in an address."""
    headings = re.findall(r"^#+ +(.+?) *$", prose(page), flags=re.MULTILINE)
    return {re.sub(r"[^\w\- ]", "", heading.lower()).replace(" ", "-") for heading in headings}


@pytest.mark.parametrize("page", PAGES, ids=lambda page: page.relative_to(ROOT).as_posix())
def test_every_link_leads_somewhere(page: Path) -> None:
    broken = []
    for link in links(page):
        local, count = HERE.subn("", link)
        if not count and "://" in link:
            continue
        name, _, anchor = unquote(local).partition("#")
        target = ((ROOT if count else page.parent) / name).resolve() if name else page
        if not target.exists() or (anchor and anchor not in anchors(target)):
            broken.append(link)
    assert not broken


def test_every_picture_is_shown_somewhere() -> None:
    shown = {link.rsplit("/", 1)[-1] for page in PAGES for link in links(page)}
    assert {path.name for path in (ROOT / "assets").iterdir()} <= shown


@pytest.mark.parametrize("page", ["README.md", "docs/cli.md"])
def test_every_command_in_an_example_can_be_written_that_way(page: str) -> None:
    lines = re.findall(r"^aihawk (.+)$", (ROOT / page).read_text(encoding="utf-8"), flags=re.MULTILINE)
    assert lines
    for line in lines:
        name, *args = [word for word in shlex.split(line, comments=True) if word != "..."]
        cli.main.commands[name].make_context(name, args, parent=click.Context(cli.main))


def test_the_readme_has_the_prices_of_the_website() -> None:
    contract, offer = ((ROOT / "web" / "src" / path).read_text(encoding="utf-8") for path in ("contract/schema.ts", "server/offer.ts"))
    sizes = [int(size) for size in re.findall(r"\d+", re.search(r"PACK_SIZES = \[(.+?)\]", contract)[1])]
    free, cents = (int(re.search(rf"{name}\b\D+(\d+)", offer)[1]) for name in ("FREE_APPLICATIONS", "PRICE_CENTS"))
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    first, second, third = (f"{size:,}" for size in sizes)
    for words in (f"**$0** for {free} applications", f"**${cents / 100:.2f}** for each", f"packs of {first}, {second} or {third}"):
        assert words in readme
