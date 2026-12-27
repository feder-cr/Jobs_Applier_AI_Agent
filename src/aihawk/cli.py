"""aihawk: alone, or with your resume, it opens the app. The commands do the same things one at a time, for scripts and for coding
agents; docs/cli.md says what each prints."""

from __future__ import annotations

import asyncio
import base64
import contextlib
import functools
import io
import json
import os
import shlex
import shutil
import signal
import subprocess
import sys
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import Any
from urllib.parse import quote

import click

from aihawk import __version__
from aihawk.config import COMMAND_ENV, ConfigError, default_home, typed

# How a command ended, for the script that ran it. 2, a wrong use of the command, is click's own.
FAILED, SIGNED_OUT, NONE_LEFT = 1, 3, 4
# Seconds between two looks at something the person does in their browser.
EVERY = 3.0


class Commands(click.Group):
    """The commands, and `aihawk my-resume.pdf`: what is not the name of a command is a resume."""

    def resolve_command(self, ctx: click.Context, args: list[str]) -> tuple[str | None, click.Command | None, list[str]]:
        if args and self.get_command(ctx, args[0]) is None and not args[0].startswith("-"):
            if not Path(args[0]).is_file():
                ctx.fail(f"There is no command and no file called '{args[0]}'.")
            return "open", open_app, args
        return super().resolve_command(ctx, args)


@click.group(cls=Commands, invoke_without_command=True, context_settings={"help_option_names": ["-h", "--help"]})
@click.version_option(__version__)
@click.pass_context
def main(ctx: click.Context) -> None:
    """Find the jobs that fit you, and apply from your terminal.

    Alone, or with your resume (aihawk Jane-Doe.pdf), it opens the app."""
    if os.environ.get("NO_COLOR"):
        ctx.color = False
    if ctx.invoked_subcommand is None:
        ctx.invoke(open_app, resume=None)


@click.command(hidden=True)
@click.argument("resume", required=False, type=click.Path(exists=True, dir_okay=False, path_type=Path))
def open_app(resume: Path | None = None) -> None:
    # Imported here: the interface takes a moment to load, and a command should not wait for it.
    from aihawk.tui import AIHawk

    AIHawk(default_home().resolve(), resume.resolve() if resume else None).run()


# What every command does.


def note(line: str) -> None:
    """A line for the person, apart from what the command was asked for."""
    click.echo(typed(line), err=True)


def attended() -> bool:
    """Whether a person is at the terminal, to be asked something."""
    return sys.stdin.isatty() and sys.stderr.isatty()


def ask(how: Callable[..., Any], question: str, **options: Any) -> Any:
    """A question to the person, which Ctrl+C ends. While a command runs, asyncio takes Ctrl+C to stop its own work, and a question that
    waits for the keyboard would not hear of it."""
    before = signal.signal(signal.SIGINT, signal.default_int_handler)
    try:
        return how(question, err=True, **options)
    finally:
        signal.signal(signal.SIGINT, before)


def out(value: Any) -> None:
    click.echo(json.dumps(value, ensure_ascii=False, indent=2))


def fail(message: str, code: int = FAILED, name: str = "failed", **extra: Any) -> None:
    """The end of a command that did not do what was asked: why, on stderr, and as JSON too for a program that reads that."""
    as_json = click.get_current_context().params.get("as_json")
    click.echo(json.dumps({"code": name, "message": typed(message), **extra}, ensure_ascii=False) if as_json else typed(message), err=True)
    raise SystemExit(code)


def command(name: str = "", account: bool = True) -> Callable[[Callable[..., Awaitable[None]]], click.Command]:
    """A command, given the session of this computer. With `account`, it needs someone signed in."""

    def made(work: Callable[..., Awaitable[None]]) -> click.Command:
        @functools.wraps(work)
        def run(**given: Any) -> None:
            asyncio.run(_run(work, given, account))

        return main.command(name or work.__name__)(run)

    return made


async def _run(work: Callable[..., Awaitable[None]], given: dict[str, Any], account: bool) -> None:
    from aihawk import before
    from aihawk.api import ApiError
    from aihawk.resume import ResumeError
    from aihawk.session import Session
    from aihawk.wording import CHANGED, CHANGED_BODY, OLD_KEY, STAYS, TOLD

    session = Session(default_home().resolve(), counted=False)
    try:
        if account:
            if not session.signed_in():
                fail("You are not signed in. Run: aihawk login", SIGNED_OUT, "signed_out")
            if before.was_here(session.config) and not session.store.state(TOLD):
                # A key put in the environment by someone who knew AIHawk as a program that sent nothing to anyone.
                note(f"{CHANGED}. {CHANGED_BODY} {STAYS}\n")
                session.store.set_state(TOLD, "yes")
        await work(session, **given)
    except ApiError as error:
        if error.code == "dry_run":
            note(error.message)
            return
        if error.code == "signed_out" and session.config.account_from_environment():
            fail(OLD_KEY, SIGNED_OUT, error.code)
        code = {"signed_out": SIGNED_OUT, "no_applications_left": NONE_LEFT}.get(error.code, FAILED)
        hint = {"signed_out": " Run: aihawk login", "no_applications_left": " Run: aihawk buy"}.get(error.code, "")
        fail(f"{error.message}{hint}", code, error.code, **error.extra)
    except ResumeError as error:
        fail(str(error))
    finally:
        await session.close()


as_json = click.option("--json", "as_json", is_flag=True, help="Print JSON, for a program to read.")
limit = click.option("--limit", type=click.IntRange(1, 100), default=50, show_default=True, help="How many at most.")
cursor = click.option("--cursor", help="Go on from here: the nextCursor of the last answer.")


async def until(done: Callable[[], Awaitable[bool]]) -> None:
    """Waits for something the person does in their browser. Ctrl+C stops waiting, and nothing else."""
    from aihawk.api import ApiError

    while True:
        await asyncio.sleep(EVERY)
        try:
            if await done():
                return
        except ApiError as error:
            if not error.unanswered:
                raise


def show_link(url: str) -> None:
    """The address on stdout, whole, and the person's browser on it when there is someone to see it."""
    from aihawk.links import open_link

    click.echo(url)
    if attended():
        open_link(url)


def pairs(given: tuple[str, ...]) -> list[tuple[str, str]]:
    """NAME=VALUE options, in the order given."""
    found = [text.partition("=") for text in given]
    if wrong := next((name for name, sign, _ in found if not sign or not name.strip()), None):
        raise click.UsageError(f"Write it as NAME=VALUE, not '{wrong}'.")
    return [(name.strip(), value) for name, _, value in found]


# The account.


@command(account=False)
@click.option("--email", help="Where the code is sent.")
@click.option("--code", help="The code that came, for a sign-in started with --email.")
async def login(session: Any, email: str | None, code: str | None) -> None:
    """Sign in, or make an account, with a code sent to your email."""
    from aihawk import before
    from aihawk.api import ApiError
    from aihawk.wording import CHANGED, CHANGED_BODY, KEPT, STAYS, TOLD, price_words, with_tries

    if session.config.account_from_environment():
        fail("AIHAWK_KEY is set, and it is used before any sign-in made here. Unset it first.")
    if not code:
        offer = await session.api.offer()
        known = before.was_here(session.config) and not session.store.state(TOLD)
        note(f"{CHANGED}. {CHANGED_BODY} {STAYS}" if known else KEPT)
        note(f"{price_words(offer)}\nBy signing in you accept the terms: {offer['termsUrl']}\nPrivacy: {offer['privacyUrl']}")
        if not email and not attended():
            raise click.UsageError("Give --email; then run it again with --code and the code that came.")
        started = await session.api.start_sign_in(email or ask(click.prompt, "Your email"))
        # Kept, so that the code can be given to another run of the command: a coding agent has no prompt to type it in.
        session.store.set_state("sign_in", started["signInId"])
        note(f"A code was sent to {started['sentTo']}.")
        if not attended():
            note("Now run: aihawk login --code CODE")
            return
    sign_in_id = session.store.state("sign_in")
    if not sign_in_id:
        raise click.UsageError("Start with --email: a code is for the sign-in it was sent for.")
    while True:
        try:
            await session.sign_in({"signInId": sign_in_id, "sentTo": "", "expiresInSeconds": 0}, code or ask(click.prompt, "The code"))
            break
        except ApiError as error:
            if code or error.code != "wrong_code":
                fail(with_tries(error), name=error.code, **error.extra)
            note(with_tries(error))
    session.store.set_state("sign_in", "")
    session.store.set_state(TOLD, "yes")
    note(f"Signed in as {(await session.api.account())['email']}.")


@command()
async def logout(session: Any) -> None:
    """Sign this computer out."""
    if session.config.account_from_environment():
        fail("The key comes from the AIHAWK_KEY variable: remove it there to sign out.")
    heard = await session.sign_out()
    note("Signed out." if heard else "Signed out here. AIHawk could not be reached, so also remove this computer on the website, under your account.")


@command("account")
@as_json
async def account_(session: Any, as_json: bool) -> None:
    """Who is signed in, and how many applications are left."""
    from aihawk import show

    item = await session.api.account()
    out(item) if as_json else show.account(item)


@command()
@click.argument("file", required=False)
@as_json
async def resume(session: Any, file: str | None, as_json: bool) -> None:
    """Send your resume, a PDF of up to 4 MB, or see which one your account has."""
    from aihawk.resume import resume_file

    if file:
        uploaded = await session.put_resume(resume_file(file))
        out(uploaded) if as_json else note(f"Your resume is in your account: {uploaded['resume']['fileName']}.")
        return
    kept = (await session.api.profile())["resume"]
    if as_json:
        out(kept)
    elif kept:
        click.echo(f"{kept['fileName']}  {kept['bytes'] // 1024 + 1:,} KB")
    else:
        note("No resume yet. Run: aihawk resume FILE")


@command()
@click.option("--set", "given", multiple=True, metavar="NAME=VALUE", help="Change a line, by the name shown. Several titles have a comma between them, several places a semicolon.")
@as_json
async def profile(session: Any, given: tuple[str, ...], as_json: bool) -> None:
    """Your details and what you look for."""
    from aihawk import show
    from aihawk.profile import by_line, details_lines, read_details, read_search, search_lines

    item = await session.api.profile()
    if given:
        lines = [*(about := details_lines(item["details"])), *search_lines(item["search"])]
        values = dict(pairs(given))
        if unknown := [name for name in values if name not in {line.name for line in lines}]:
            raise click.UsageError(f"There is no line called {unknown[0]}. They are: {', '.join(line.name for line in lines)}.")
        names = {line.name for line in about}
        details, wrong = read_details({name: value for name, value in values.items() if name in names}, item["details"])
        search, also_wrong = read_search({name: value for name, value in values.items() if name not in names})
        if problems := {**wrong, **also_wrong}:
            fail("\n".join(f"{name}: {text}" for name, text in problems.items()), name="invalid_details", fields=problems)
        try:
            item = await session.api.update_profile(details=details or None, search=search or None)
        except Exception as error:
            by_name, _ = by_line(getattr(error, "extra", {}).get("fields"), lines)
            for name, text in by_name.items() if not as_json else ():
                note(f"{name}: {text}")
            raise
    out(item) if as_json else show.profile(item)


# The jobs.


@command()
@click.argument("titles", nargs=-1, metavar="[TITLE]...")
@click.option("--where", "places", multiple=True, metavar="PLACE", help="A city, region or country. Can be given more than once.")
@click.option("--remote", is_flag=True, default=None, help="Remote jobs too.")
@click.option("--days", type=click.IntRange(1, 30), help="Posted within this many days.")
@click.option("--exclude", multiple=True, metavar="WORD", help="Leave out titles with this word. Can be given more than once.")
@limit
@cursor
@as_json
async def jobs(
    session: Any, titles: tuple[str, ...], places: tuple[str, ...], remote: bool | None, days: int | None, exclude: tuple[str, ...], limit: int, cursor: str | None, as_json: bool
) -> None:
    """Look for jobs. With nothing given, the search of your profile."""
    from aihawk import show

    page = await session.api.jobs(list(titles), list(places), remote=remote, days=days, exclude=list(exclude), limit=limit, cursor=cursor)
    for place in page["unknownPlaces"]:
        note(f"AIHawk does not know {place} as a place. Write it another way.")
    if as_json:
        out(page)
        return
    show.jobs(page["jobs"], session.store.sent_before([job["url"] for job in page["jobs"]]))
    if not page["jobs"]:
        note("No jobs found for this.")
    elif page["nextCursor"]:
        note(f"More: the same command with --cursor {page['nextCursor']}")


@command()
@click.argument("listing_id", metavar="ID")
@as_json
async def job(session: Any, listing_id: str, as_json: bool) -> None:
    """One job, as its posting says it."""
    from aihawk import show

    item = await session.api.job(listing_id)
    out(item) if as_json else show.job(item)


# The applications.


@command()
@click.argument("ids", nargs=-1, required=True, metavar="ID...")
@click.option("--no-review", is_flag=True, help="Send each form as soon as it is filled in, without showing it to you.")
@click.option("--yes", is_flag=True, help="With --no-review: yes to this list of jobs, without being asked.")
@as_json
async def apply(session: Any, ids: tuple[str, ...], no_review: bool, yes: bool, as_json: bool) -> None:
    """Apply to jobs, by their ids or the addresses of their postings. Each company's form is filled in and waits for you to read it."""
    from aihawk.api import ApiError

    if no_review and not yes and not attended():
        raise click.UsageError("Without review, applications are sent in your name as soon as the forms are filled in. Add --yes if that is what the person wants.")
    asked, results = await _look_up(session, ids)
    if no_review and asked and not yes:
        for item in asked:
            note(f"{item['company']}: {item['title']}" if item["title"] else item["jobUrl"])
        if not ask(click.confirm, f"Send {len(asked)} application{'' if len(asked) == 1 else 's'} in your name, without reading the forms first?"):
            note("Nothing was sent.")
            return
    requests = session.ask(asked, review=not no_review)
    for number, request in enumerate(requests):
        try:
            results += await session.finish(request)
        except ApiError as error:
            if not error.unanswered:
                # The rest would be refused for the same reason: none of them is asked later by itself.
                for other in requests:
                    session.store.end_request(other)
            else:
                error.message += " Run the same command again: no job is applied to twice."
            if number == 0:
                raise
            # Each job given has a result, the ones that were not asked for any more too.
            rest = [job for other in requests[number:] for job in other.jobs]
            results += [{"listingId": job.get("listingId"), "jobUrl": job.get("jobUrl"), "ok": False, "code": error.code, "message": error.message} for job in rest]
            break
    left = session.left_after
    if left is None:
        with contextlib.suppress(ApiError):
            left = (await session.api.account())["applicationsLeft"]
    _say_results(results, left, as_json)


async def _look_up(session: Any, ids: tuple[str, ...]) -> tuple[list[dict[str, str]], list[Any]]:
    """The jobs to apply to, with what they are called, and an outcome for each that cannot be: one that is gone, and one that an
    earlier version sent, which the API does not know of. Under this link or another one, it is not sent again."""
    from aihawk.api import ApiError
    from aihawk.session import as_request

    asked, results = [], []
    for given in dict.fromkeys(ids):
        try:
            found = None if "://" in given else await session.api.job(given)
        except ApiError as error:
            if error.status != 404:
                raise
            results.append({"listingId": given, "jobUrl": None, "ok": False, "code": error.code, "message": error.message})
            continue
        if session.store.sent_before([url := found["url"] if found else given]):
            about = {"listingId": found["listingId"] if found else None, "jobUrl": None if found else url}
            results.append({**about, "ok": False, "code": "already_applied", "message": "An earlier version of AIHawk sent this one from this computer."})
        else:
            asked.append(as_request(found) if found else {"jobUrl": given, "title": "", "company": ""})
    return asked, results


def _say_results(results: list[Any], left: Any, as_json: bool) -> None:
    from aihawk.store import sent_word
    from aihawk.wording import left_words

    if as_json:
        out({"results": results, "applicationsLeft": left})
    for outcome in results if not as_json else ():
        if outcome["ok"]:
            item = outcome["application"]
            click.echo(f"{item['applicationId']}  {item['company'] or item['url']}: {item['title'] or ''}  {sent_word(item['status'])}")
        else:
            name = outcome["listingId"] or outcome["jobUrl"]
            hint = f" To send it without review: aihawk apply {name} --no-review" if outcome["code"] == "not_reviewable" else ""
            note(f"{name}: {outcome['message']}{hint}")
    started = [outcome for outcome in results if outcome["ok"]]
    if any(outcome["application"]["review"] for outcome in started):
        note("When a form is filled in, read it and send it with: aihawk review APPLICATION_ID")
    if not started:
        raise SystemExit(NONE_LEFT if any(outcome["code"] == "no_applications_left" for outcome in results) else FAILED)
    if not as_json:
        note(left_words(left["total"]))


@command()
@click.argument("application_id", required=False, metavar="[ID]")
@click.option("--status", type=click.Choice(["sending", "needs_review", "needs_answers", "sent", "not_confirmed", "failed"]), help="Only these.")
@limit
@cursor
@as_json
async def applications(session: Any, application_id: str | None, status: str | None, limit: int, cursor: str | None, as_json: bool) -> None:
    """Your applications, the newest first, or one of them with its questions and answers."""
    from aihawk import show

    if application_id:
        item = await session.api.application(application_id)
        out(item) if as_json else show.application(item)
        return
    page = await session.api.applications(status, cursor, limit)
    if as_json:
        out(page)
        return
    show.applications(page)
    if not page["applications"]:
        note("No applications yet. Run: aihawk jobs, then: aihawk apply ID")
    elif page["counts"]["waiting"]:
        waits = page["counts"]["waiting"]
        note(f"{waits} {'waits' if waits == 1 else 'wait'} for you. Run: aihawk review ID, or for questions: aihawk answer ID")
    if page["nextCursor"]:
        note(f"More: the same command with --cursor {page['nextCursor']}")


@command()
@click.argument("application_id", metavar="ID")
@click.option("--set", "given", multiple=True, metavar="FIELD=VALUE", help="Change a field, by its id or its label. Given twice for one field, both values. An empty value leaves it out.")
@click.option("--send", is_flag=True, help="Send the application, once you have read it.")
@click.option("--reject", is_flag=True, help="Do not apply. Nothing is sent, and it uses none of your applications.")
@click.option("--form", "form_id", metavar="REVIEW_ID", help="With --send or --reject: the form that was read, by the id printed with it.")
@as_json
async def review(session: Any, application_id: str, given: tuple[str, ...], send: bool, reject: bool, form_id: str | None, as_json: bool) -> None:
    """Read a company's form as it is filled in, change it, and send it or not."""
    from aihawk import show
    from aihawk.api import ApiError
    from aihawk.forms import from_review

    if send and reject:
        raise click.UsageError("Give --send or --reject, not both.")
    if (send or reject) and not form_id and (as_json or not attended()):
        raise click.UsageError("Add --form REVIEW_ID, the id printed with the form: only the form that was read is sent.")
    read = await session.api.review(application_id)
    sheet = from_review(read)
    if form_id and form_id != sheet.review_id:
        fail("The company's form is another one now. Read it again: nothing was sent.", name="form_changed", reviewId=sheet.review_id)
    if given:
        _change(sheet, given)
        await session.api.save_review(application_id, sheet.review_id, sheet.as_edits())
    if not send and not reject:
        out({**read, "edits": sheet.as_edits()}) if as_json else show.form(sheet)
        return
    if not form_id:
        show.form(sheet)
        if not ask(click.confirm, f"Send this application to {sheet.company}?" if send else f"Not apply to {sheet.company}?"):
            note("Nothing was sent.")
            return
    if reject:
        item = await session.reject(application_id, sheet.review_id)
        out(item) if as_json else note("Dropped. Nothing was sent.")
        return
    if waiting := sheet.open_fields():
        problems = [{"fieldId": field["fieldId"], "message": "This one needs an answer."} for field in waiting]
        fail(f"Nothing was sent. These need an answer: {', '.join(field['label'].strip(' *') for field in waiting)}", name="fix_answers", problems=problems)
    try:
        item = await session.approve(application_id, sheet.review_id, sheet.as_edits())
    except ApiError as error:
        labels = {field["fieldId"]: field["label"] for field in sheet.fields}
        for problem in error.extra.get("problems") or () if not as_json else ():
            note(f"{labels.get(problem['fieldId'], problem['fieldId'])}: {problem['message']}")
        raise
    out(item) if as_json else note(f"On its way to {sheet.company}.")


def _change(sheet: Any, given: tuple[str, ...]) -> None:
    """The fields named by --set, changed in the form."""
    from aihawk.forms import NotAnAnswer, find_field, parse

    values: dict[str, list[str]] = {}
    try:
        for name, value in pairs(given):
            values.setdefault(find_field(sheet, name)["fieldId"], []).append(value)
        for field_id, texts in values.items():
            item = find_field(sheet, field_id)
            if item["fileName"] and item["removable"] and not any(texts):
                sheet.edits[field_id] = None
            elif not item["editable"]:
                fail(f"{item['label']} cannot be changed here.")
            else:
                sheet.set(item, parse(item, texts))
    except NotAnAnswer as error:
        fail(str(error), name="invalid_answer")


@command()
@click.argument("application_id", metavar="ID")
@click.option("--set", "given", multiple=True, metavar="QUESTION=VALUE", help="An answer, by the question's id or its words. Given twice for one question, both values.")
@as_json
async def answer(session: Any, application_id: str, given: tuple[str, ...], as_json: bool) -> None:
    """See what a company still asks, and answer it. The application goes on once every question has its answer."""
    from aihawk import show
    from aihawk.forms import NotAnAnswer, from_questions, options, parse

    item = await session.api.application(application_id)
    if item["status"] != "needs_answers":
        fail("This application asks nothing." + (f" Read its form with: aihawk review {application_id}" if item["status"] == "needs_review" else ""), name="not_waiting")
    sheet = from_questions(item)
    _change(sheet, given)
    if not given and (as_json or not attended()):
        out(item) if as_json else show.application(item)
        return
    for question in sheet.open_fields() if attended() else ():
        choices = f" ({', '.join(option['label'] for option in options(question))})" if options(question) else ""
        while question in sheet.open_fields():
            try:
                sheet.set(question, parse(question, [ask(click.prompt, f"{question['label']}{choices}")]))
            except NotAnAnswer as error:
                note(str(error))
    if waiting := sheet.open_fields():
        fail(f"Nothing was sent. These need an answer too: {', '.join(field['label'] for field in waiting)}", name="invalid_answer")
    done = await session.answer(application_id, sheet.as_edits())
    out(done) if as_json else note(f"Answered. The application to {sheet.company or 'the company'} goes on.")


# The mail.


@command()
@as_json
async def mail(session: Any, as_json: bool) -> None:
    """The address companies write to you at. Read what came with aihawk inbox."""
    from aihawk.wording import NO_MAIL

    item = (await session.api.profile())["mail"]
    if as_json:
        out(item)
    elif item["address"]:
        click.echo(item["address"])
    else:
        note(NO_MAIL)


@command()
@click.argument("message_id", required=False, metavar="[ID]")
@limit
@cursor
@as_json
async def inbox(session: Any, message_id: str | None, limit: int, cursor: str | None, as_json: bool) -> None:
    """The mail that came to your AIHawk address, or one message."""
    from aihawk import show

    if message_id:
        item = await session.api.message(message_id)
        out(item) if as_json else click.echo(f"{item['subject'] or 'No subject'}\n{item['fromName'] or ''} <{item['from']}>\n\n{item['text']}")
        return
    page = await session.api.inbox(cursor, limit)
    if as_json:
        out(page)
        return
    show.messages(page)
    if not page["messages"]:
        note("No mail yet.")


# The packs.


@command()
@click.argument("applications", required=False, type=click.Choice(["100", "250", "1000"]))
@click.option("--wait", is_flag=True, help="Wait until it is paid.")
@as_json
async def buy(session: Any, applications: str | None, wait: bool, as_json: bool) -> None:
    """Buy a pack of applications: prints the address of the payment page. Without a number, what the packs cost."""
    from aihawk.wording import NOT_ON_SALE, left_words, pack_words

    if not applications:
        account = await session.api.account()
        if not account["packsOnSale"]:
            fail(NOT_ON_SALE, name="not_on_sale")
        out(account["packs"]) if as_json else click.echo("\n".join(pack_words(pack) for pack in account["packs"]))
        return
    started = await session.api.buy(int(applications))
    note(f"{pack_words(started)}. Pay here:")
    if as_json and not wait:
        out(started)
        return
    note(started["checkoutUrl"]) if as_json else show_link(started["checkoutUrl"])
    if wait:

        async def paid() -> bool:
            return (await session.api.purchase(started["purchaseId"]))["status"] == "paid"

        await until(paid)
        if as_json:
            out(await session.api.purchase(started["purchaseId"]))
        note(f"Paid. {left_words((await session.api.account())['applicationsLeft']['total'])}.")


# Other ways in.


@main.command()
@click.argument("agent", required=False, type=click.Choice(["claude", "codex", "cursor"]))
def connect(agent: str | None) -> None:
    """Let your coding agent look for jobs and prepare applications. It signs in by itself, in your browser."""
    from aihawk.api import site_url

    address = f"{site_url()}/mcp"
    claude = ["claude", "mcp", "add", "--transport", "http", "--scope", "user", "aihawk", address]
    if agent in (None, "claude"):
        note("Claude Code:")
        click.echo(shlex.join(claude))
        # Its whole path: on Windows it may be a claude.cmd, which is not found by the name alone.
        path = shutil.which("claude") if agent else None
        if path and (not attended() or ask(click.confirm, "Run it now?", default=True)):
            try:
                refused = subprocess.run([path, *claude[1:]], check=False).returncode
            except OSError:
                fail("AIHawk could not start Claude Code. Run the command above yourself.")
            if refused:
                raise SystemExit(FAILED)
        note("Then type /mcp in Claude Code to sign in.")
    if agent in (None, "codex"):
        note("Codex:")
        click.echo(f"codex mcp add aihawk --url {address}\ncodex mcp login aihawk")
    if agent in (None, "cursor"):
        server = {"url": address}
        config = quote(base64.b64encode(json.dumps(server).encode()).decode(), safe="")
        note("Cursor: open this address, or put the lines after it in ~/.cursor/mcp.json:")
        click.echo(f"cursor://anysphere.cursor-deeplink/mcp/install?name=aihawk&config={config}")
        click.echo(json.dumps({"mcpServers": {"aihawk": server}}, indent=2))


@command(account=False)
@click.argument("plan", required=False, type=click.Choice(["chatgpt", "claude"]))
@click.option("--sign-out", "over", is_flag=True, help="Sign out of ChatGPT on this computer, and forget its link to the website.")
async def link(session: Any, plan: str | None, over: bool) -> None:
    """Use your ChatGPT plan or your Claude plan on AIHawk's website (new).

    The website's scores, resumes and suggested answers are then made on this computer, for as long as this runs. PLAN is chatgpt or
    claude; without it, the one used here before, or else chatgpt. Claude is the Claude Code you installed and signed in to."""
    from aihawk.linked import Stopped, forget, run

    if over:
        await forget(session.config, note)
        return
    running = asyncio.current_task()
    assert running is not None
    with contextlib.suppress(NotImplementedError):
        # Told to end by the system, or when its window is closed, it ends as with Ctrl+C. Windows has no such signals.
        for told in (signal.SIGTERM, signal.SIGHUP) if sys.platform != "win32" else ():
            asyncio.get_running_loop().add_signal_handler(told, running.cancel)
    try:
        await run(session.config, note, show_link, lambda question: not attended() or ask(click.confirm, question, default=True), plan or "")
    except Stopped as error:
        fail(error.message, SIGNED_OUT if error.signed_out else FAILED)


@main.command()
def web() -> None:
    """Open AIHawk's website, which has the same account."""
    from aihawk.api import site_url

    show_link(site_url())


def run() -> None:
    # A Windows console's code page cannot print every company's name.
    for stream in (sys.stdout, sys.stderr):
        if isinstance(stream, io.TextIOWrapper):
            stream.reconfigure(encoding="utf-8", errors="replace")
    try:
        main(prog_name=os.environ.get(COMMAND_ENV) or "aihawk")
    except ConfigError as error:
        raise SystemExit(f"aihawk: {error}") from error
