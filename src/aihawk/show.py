"""What the commands print, for a person to read. A program reads --json."""

from __future__ import annotations

import shutil
import sys

import click

from aihawk.forms import DRAFTS, Sheet, words
from aihawk.profile import details_lines, search_lines
from aihawk.shapes import Account, ApplicationDetail, ApplicationPage, Job, JobDetail, MessagePage, Profile
from aihawk.store import sent_word
from aihawk.wording import NO_ADDRESS, day, left_words, story, when_short


def table(rows: list[tuple[str, ...]], heads: tuple[str, ...]) -> None:
    """Rows in columns, as wide as the terminal at most. To a file or another program they go whole, with a tab between the cells
    and no heads."""
    rows = [tuple(" ".join(cell.split()) for cell in row) for row in rows]
    if not sys.stdout.isatty():
        for row in rows:
            click.echo("\t".join(row))
        return
    widths = [max(len(row[column]) for row in [heads, *rows]) for column in range(len(heads))]
    # The widest columns give way; the first is the id, which is typed again and is never cut.
    over = sum(widths) + 2 * (len(widths) - 1) - shutil.get_terminal_size().columns
    while over > 0 and max(widths[1:]) > 8:
        widths[1 + widths[1:].index(max(widths[1:]))] -= 1
        over -= 1
    for row in [heads, *rows]:
        cells = [cell if len(cell) <= width else cell[: width - 1] + "…" for cell, width in zip(row, widths, strict=True)]
        line = "  ".join(cell.ljust(width) for cell, width in zip(cells, widths, strict=True)).rstrip()
        click.echo(click.style(line, dim=True) if row is heads else line)


def lines(pairs: list[tuple[str, str]]) -> None:
    """Names, and beside each what it holds."""
    width = max(len(name) for name, _ in pairs)
    for name, value in pairs:
        click.echo(f"{click.style(name.ljust(width), dim=True)}  {value}")


def account(item: Account) -> None:
    left = item["applicationsLeft"]
    lines([
        ("Signed in as", item["email"]),
        ("Applications", f"{left_words(left['total'])}: {left['free']:,} free, {left['paid']:,} from packs"),
        ("Ready to apply", "yes" if not item["ready"]["missing"] else f"not yet, still needed: {', '.join(item['ready']['missing'])}"),
    ])  # fmt: skip


def profile(item: Profile) -> None:
    """Each line with the name --set takes."""
    lines([(line.name, line.value) for line in [*details_lines(item["details"]), *search_lines(item["search"])]])
    click.echo()
    resume = item["resume"]
    lines([("resume", resume["fileName"] if resume else "none yet"), ("mail", item["mail"]["address"] or NO_ADDRESS)])


def jobs(items: list[Job], sent_before: set[str]) -> None:
    rows = [
        (
            job["listingId"], job["title"], job["company"], ", ".join(job["locations"]), day(job["postedAt"]),
            sent_word(job["application"]["status"]) if job["application"] else sent_word("submitted") if job["url"] in sent_before else "",
        )
        for job in items
    ]  # fmt: skip
    table(rows, ("ID", "Title", "Company", "Where", "Posted", "Application"))


def job(item: JobDetail) -> None:
    click.secho(item["title"], bold=True)
    facts = (item["company"], ", ".join(item["locations"]), item["workplace"], item["employment"], item["salary"], f"posted {day(item['postedAt'])}" if item["postedAt"] else "")
    click.echo(" · ".join(fact for fact in facts if fact))
    click.echo(item["url"])
    if item["application"]:
        click.echo(f"Application {item['application']['applicationId']}: {sent_word(item['application']['status'])}")
    click.echo(f"\n{item['description'] or 'This posting has no description.'}")


def applications(page: ApplicationPage) -> None:
    rows = [
        (item["applicationId"], sent_word(item["status"]), item["company"] or "", item["title"] or "", when_short(item["sentAt"] or item["createdAt"]))
        for item in page["applications"]
    ]
    table(rows, ("ID", "Status", "Company", "Title", "When"))


def application(item: ApplicationDetail) -> None:
    click.secho(f"{item['title'] or 'Application'} · {item['company'] or item['url']}", bold=True)
    click.echo("\n".join(story(item)))
    for question in item["questions"]:
        click.echo(f"\n{question['label']}  {click.style(question['questionId'], dim=True)}")
        if question["choices"]:
            click.echo(f"  One of: {', '.join(choice['label'] for choice in question['choices'])}")
    for answer in item["answers"]:
        click.echo(f"\n{click.style(answer['label'], dim=True)}\n{answer['value'] or '-'}")


def form(sheet: Sheet) -> None:
    """The whole form, as it would be sent now: each field with the id --set takes."""
    click.secho(f"{sheet.title} · {sheet.company}", bold=True)
    if with_it := sheet.sent_with_it:
        resume = f"{with_it['resumeFileName']}{' (made for this job)' if with_it['tailored'] else ''}"
        click.echo("Goes with it: " + " · ".join(part for part in (with_it["name"], with_it["email"], with_it["phone"], with_it["place"], resume) if part))
    section = None
    waiting = sheet.open_fields()
    for item in sheet.fields:
        if item["section"] != section:
            section = item["section"]
            click.secho(f"\n{section}", bold=True)
        value = sheet.words(item) or ("needs an answer" if item in waiting else "empty")
        click.echo(f"{'*' if item['required'] else ' '} {item['label'].strip(' *')}  {click.style(item['fieldId'], dim=True)}")
        click.echo("    " + value.replace("\n", "\n    ") + ("  (changed)" if item["fieldId"] in sheet.edits else ""))
        if item in waiting and item["options"]:
            click.echo(f"    One of: {', '.join(option['label'] for option in item['options'])}")
        if item["draft"] and item["fieldId"] not in sheet.edits:
            click.echo(f"    Your AI suggests: {words(item, item['draft']['value'])}  ({item['draft']['basis']})")
        for link in item["links"]:
            click.echo(f"    {link['label']}  {link['url']}")
    click.echo(f"\n{DRAFTS}")
    if sheet.review_id:
        click.echo(f"Form {sheet.review_id}, waits until {day(sheet.expires_at)}")


def messages(page: MessagePage) -> None:
    rows = [(item["messageId"], when_short(item["receivedAt"]), item["fromName"] or item["from"], item["subject"] or item["preview"] or "") for item in page["messages"]]
    table(rows, ("ID", "When", "From", "Subject"))
