"""AIHawk in the terminal: sign in, get the jobs that fit, select them, read each filled form, and send it."""

from __future__ import annotations

import asyncio
import signal
import sys
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import ClassVar

from rich.text import Text
from textual import events, on, work
from textual.app import ComposeResult
from textual.binding import Binding
from textual.containers import Horizontal
from textual.theme import Theme
from textual.widgets import DataTable, Footer, Input, Static

from aihawk import before, errors
from aihawk.api import ApiError
from aihawk.config import DRY_RUN_ENV, dry_run
from aihawk.links import open_folder, open_link
from aihawk.review import ReviewScreen
from aihawk.scored import ScoredSession
from aihawk.screens import BROWN, RED, WIDE_ENOUGH, Confirm, Inbox, JobDetails, Rows, Said, SendBatch, SentList, Settings, clipped
from aihawk.session import as_request
from aihawk.shapes import Application, ApplyOutcome, Job
from aihawk.steps import NO_RESUME, Steps
from aihawk.store import SENT_MARKS, WAITING, Request, sent_word
from aihawk.wording import NO_ADDRESS, NO_MAIL, OLD_KEY, left_words

SIGN_IN = "Sign in to see the jobs and apply. Press k."
NO_JOBS = "No jobs found for this. Press e, then What you look for, to change it."
NOTHING_WAITS = "Nothing waits for you now."
NOT_REVIEWABLE = "not_reviewable"
# Seconds between two looks at the applications: while one is on its way, and when none is.
SOON, SELDOM = 5.0, 60.0
# The colour of an application's sign in the list: brown waits for the person, red failed, and what may have arrived is dim.
MARK_COLOURS = {
    "sending": "dim", "needs_review": f"bold {BROWN}", "needs_answers": f"bold {BROWN}", "sent": "bold", "not_confirmed": "dim",
    "submitted": "bold", "unconfirmed": "dim", "failed": RED,
}  # fmt: skip


def many(count: int, what: str) -> str:
    return f"{count:,} {what}{'' if count == 1 else 's'}"


class Pages(Rows):
    """The jobs' table, a page at a time. Only the side arrows turn pages: going down or up stays on the page, its last
    row and its first are where it ends."""

    BINDINGS: ClassVar = [Binding("right", "turn(1)", "Page", key_display="←→"), Binding("left", "turn(-1)", show=False)]

    def action_turn(self, step: int) -> None:
        self.app.turn(step)  # type: ignore[attr-defined]


# The website's colors at night: black and white, and brown is what waits for the person.
HAWK = Theme(
    name="hawk", primary="#3b2f25", secondary="#7f7368", accent=BROWN, warning=BROWN, error=RED, success="#f4f0ec",
    foreground="#f4f0ec", background="#14110e", surface="#1c1814", panel="#27211c",
)


class AIHawk(Steps):
    TITLE = "AIHawk"
    # The footer of 80 columns has room for the keys only; with the palette's key, it hid Quit.
    ENABLE_COMMAND_PALETTE = False
    CSS_PATH = "aihawk.tcss"
    BINDINGS: ClassVar = [
        # Space and Enter both select: the table's own Enter comes as RowSelected, below. i reads the job.
        Binding("space", "toggle", "Select"),
        Binding("i", "details", "Details"),
        Binding("a", "apply", "Apply"),
        # In the footer only while something waits for the person: it is the next step then.
        Binding("v", "review_next", "Review"),
        Binding("v", "review", show=False),
        Binding("s", "sent", "Sent"),
        Binding("b", "packs_shown", "Packs"),
        Binding("b", "packs", show=False),
        Binding("m", "inbox_shown", "Mail"),
        Binding("m", "inbox", show=False),
        Binding("o", "open_link", show=False),
        Binding("e", "settings", "Settings"),
        # In the footer only while nobody is signed in: it brings the question back.
        Binding("k", "sign_in", "Sign in"),
        # r is in the footer only while there is no resume, and a key that always shows is noise.
        Binding("r", "give_resume", "Resume"),
        Binding("r", "new_resume", show=False),
        Binding("q", "quit", "Quit"),
        # Textual's own Ctrl+C only says "press ctrl+q", and an input under it copies: at any prompt Ctrl+C now leaves.
        Binding("ctrl+c", "leave", show=False, priority=True),
    ]

    def __init__(self, workspace: Path, resume: Path | None = None) -> None:
        super().__init__()
        self.register_theme(HAWK)
        self.theme = HAWK.name
        self.session = ScoredSession(workspace)
        self.resume = resume
        self.suggestions = {}
        # The jobs selected, by id: they stay selected on whichever page they are.
        self.selected: set[str] = set()
        # The pages made so far, each its jobs' ids in the order shown; the page shown; and one asked for before it was ready.
        self.pages: list[list[str]] = []
        self.page = 0
        self.wanted: int | None = None
        # Whether the person is signed in and was asked what comes first: only then are there jobs to look at.
        self.ready = False
        # Whether an earlier version sent something from this computer, which can be read with nobody signed in.
        self.sent_here = bool(self.session.store.sent(earlier=True))
        # Whether the list gave way to the question of who the person is.
        self.asks_sign_in = False
        self.first_job_shown = False
        # Whether the applications were looked at in this run: what waited before it is said once.
        self.looked = False
        # Why the last page has no scores: said once, not at every page.
        self.no_scores = ""
        # What the columns were made for: the width, and whether there are scores to show.
        self.columns_for: tuple[int, bool] = (0, False)
        self.word_widths: list[int] = [20, 40, 20]

    def compose(self) -> ComposeResult:
        with Horizontal(id="top"):
            yield Static("AIHawk", id="heading", markup=False)
            yield Static("", id="count", markup=False)
        yield Pages(id="jobs", cursor_type="row", zebra_stripes=True)
        yield Static(SIGN_IN, id="needed", markup=False)
        # min_width=1: RichLog wraps at 78 columns by default, under its own scrollbar, so the last words were hidden.
        yield Said(id="log", wrap=True, min_width=1, markup=False)
        yield Footer()

    def on_mount(self) -> None:
        self.query_one(DataTable).focus()
        self.fit_columns(self.size.width)
        self.show_ready(True)
        self.session.telemetry.started()
        self.run_worker(asyncio.to_thread(before.tidy, self.session.config), group="tidy")
        if dry_run():
            self.say(f"This is a trial, because {DRY_RUN_ENV} is set: nothing is sent and nothing is bought.")
        if sys.platform != "win32":
            # Its window was closed. It ends as with Ctrl+C, and so does what it started.
            asyncio.get_running_loop().add_signal_handler(signal.SIGHUP, self.exit)
        self.talk(self.start)

    async def on_unmount(self) -> None:
        # Whether the person searched before closing, and where the start was: who leaves, and at which step.
        self.session.telemetry.closed()
        # What still waits for an answer ends first: a call on a closed client would be an error over the terminal.
        self.workers.cancel_all()
        await self.session.close()

    def check_action(self, action: str, parameters: tuple[object, ...]) -> bool | None:
        # 80 columns have room for one key more than the ones that are always there.
        waits, no_resume, wide = bool(self.session.waiting()), "resume" in self.session.missing(), self.size.width >= WIDE_ENOUGH
        if action == "sign_in":
            return self.asks_sign_in
        if action == "give_resume":
            return self.ready and no_resume
        if action == "review_next":
            return self.ready and waits
        if action == "packs_shown":
            return self.ready and (wide or not (waits or no_resume))
        if action == "inbox_shown":
            return self.ready and wide and self.has_inbox()
        if action in ("toggle", "details", "apply"):
            return bool(self.pages)
        if action == "sent":
            return self.ready or self.sent_here
        if action in ("settings", "review", "packs", "inbox", "new_resume"):
            return self.ready
        return True

    # What the person sees.

    def say(self, line: str, again: bool = False, replace: bool = False) -> None:
        """A line in the log. With `again`, it takes the place of the line before it when that was one too: a state that changes
        is one line, not a list. With `replace`, it ends such a state: it takes its place and stays."""
        if self.is_running:
            self.query_one(Said).say(line, again, replace)

    def failed(self, error: Exception, then: str = "") -> None:
        """Says what went wrong, in plain words, and `then`, the next step. A key the API no longer takes is forgotten, and the
        person signs in again."""
        if isinstance(error, ApiError) and error.code == "signed_out":
            if self.session.config.account_from_environment():
                self.say(OLD_KEY)
                self.leave_ready(OLD_KEY)
            else:
                self.say(error.message)
                self.session.forget_account()
                self.leave_ready()
        else:
            self.say(f"{errors.explained(error)}{then}")

    def leave_ready(self, why: str = SIGN_IN) -> None:
        """Nobody is signed in any more: nothing of theirs stays on the screen."""
        self.workers.cancel_group(self, "watch")
        self.workers.cancel_group(self, "jobs")
        self.pages, self.page, self.wanted = [], 0, None
        self.selected.clear()
        self.show_ready(False, why)
        self.refresh_jobs()

    def show_ready(self, ready: bool, why: str = SIGN_IN) -> None:
        """The list, or in its place the one thing to do while there is nobody to list jobs for."""
        self.query_one("#needed", Static).update(why)
        self.query_one("#needed").display = not ready
        self.query_one("#jobs").display = ready
        self.asks_sign_in = not ready
        if ready:
            self.query_one("#jobs").focus()
        else:
            self.ready = False
        self.show_heading()

    def show_heading(self) -> None:
        # A flow that ends while the app quits finds its screen gone: there is no heading left to write to.
        if not self.is_running:
            return
        self.refresh_bindings()
        session = self.session
        search = session.profile["search"] if session.profile else None
        words = [", ".join(search["titles"][:2]) or ("every job" if self.pages else ""), "; ".join(search["places"][:3])] if search else []
        self.query_one("#heading", Static).update(" · ".join(part for part in ("AIHawk", *words) if part))
        waits = len(session.waiting())
        parts = [
            f"Page {self.page + 1}" if self.pages else "", f"{len(self.selected)} selected" if self.selected else "",
            f"{waits} to review" if waits else "", self.using() if self.size.width >= WIDE_ENOUGH else "",
            (left_words(session.left()) if self.size.width >= WIDE_ENOUGH else f"{session.left():,} left") if session.account else "",
        ]
        self.query_one("#count", Static).update(" · ".join(part for part in parts if part))

    def on_resize(self, event: events.Resize) -> None:
        # The event's size: the app's own still says the old one here, and the columns were cut for the screen before.
        self.fit_columns(event.size.width)
        self.refresh_bindings()

    def shown(self) -> list[Job]:
        """The jobs of the page shown."""
        return [self.session.jobs[key] for key in self.pages[self.page]] if self.pages else []

    def fit_columns(self, width: int) -> None:
        """The columns for this width: all of them from WIDE_ENOUGH up, and below it no location, which the details show. The
        scores have one only when there are some."""
        scored = any(self.session.score_of(job) is not None for job in self.shown())
        if not width or (width, scored) == self.columns_for:
            return
        self.columns_for = (width, scored)
        current = self.current_id()
        table = self.query_one(DataTable)
        table.clear(columns=True)
        # A column's padding is 2, and the scrollbar takes 2.
        left = width - 2 - 4 - (7 if scored else 0) - 2
        if width >= WIDE_ENOUGH:
            left -= 6
            words = [("Company", left // 4), ("Role", left // 2), ("Location", left // 4)]
        else:
            left -= 4
            words = [("Company", left // 3), ("Role", left - left // 3)]
        self.word_widths = [size for _, size in words]
        for label, size in (("", 2), *([("Score", 5)] if scored else []), *words):
            table.add_column(label, key=label or "mark", width=size)
        self.refresh_jobs(current)

    def row(self, job: Job) -> tuple[Text | str, ...]:
        # One sign, or none: selected, or how the application stands. Why is in the applications, on s.
        value = self.session.score_of(job)
        scored = [f"{value:.1f}" if value is not None else "-"] if self.columns_for[1] else []
        # Text, because a string cell is read as markup, and a posting's words are a company's: "[/x] Engineer" would stop the screen.
        words = (job["company"], job["title"], ", ".join(job["locations"]))
        return (self.mark(job), *scored, *(clipped(word, width) for word, width in zip(words, self.word_widths, strict=False)))

    def mark(self, job: Job) -> Text:
        if job["listingId"] in self.selected:
            return Text("●", style="bold")
        status = self.session.status_of(job)
        return Text(SENT_MARKS.get(status, ""), style=MARK_COLOURS.get(status, "bold"))

    def refresh_jobs(self, current: str | None = None) -> None:
        """The page shown, as it was made: sorted once. Nothing moves, and the cursor stays on the job it was on."""
        table = self.query_one(DataTable)
        current = current or self.current_id()
        table.clear()
        jobs = self.shown()
        for job in jobs:
            table.add_row(*self.row(job), key=job["listingId"])
        self.show_heading()
        if jobs and not self.first_job_shown:
            # The moment there is something to look at, for how long a person waits to see their first job.
            self.first_job_shown = True
            self.session.telemetry.step("first_jobs")
        ids = [job["listingId"] for job in jobs]
        if current in ids:
            table.move_cursor(row=ids.index(current))

    def show_marks(self) -> None:
        for job in self.shown():
            self.query_one(DataTable).update_cell(job["listingId"], "mark", self.mark(job))
        self.show_heading()

    def current_id(self) -> str | None:
        table = self.query_one(DataTable)
        if not table.row_count:
            return None
        return table.coordinate_to_cell_key(table.cursor_coordinate).row_key.value

    def current(self) -> Job | None:
        return self.session.jobs.get(self.current_id() or "")

    # What AIHawk and the person say to each other: the start, and what a key opens.

    def talk(self, what: Callable[[], Awaitable[None]]) -> None:
        """One conversation at a time: a key pressed while one waits for an answer of the API must not break it off half way."""
        if any(worker.group == "talk" and not worker.is_finished for worker in self.workers):
            self.say("One moment…", again=True)
        else:
            self.run_worker(self._talk(what), group="talk")

    async def _talk(self, what: Callable[[], Awaitable[None]]) -> None:
        try:
            await what()
        except Exception as error:  # noqa: BLE001  The screen stays up and says what went wrong, instead of a traceback over it.
            # With the jobs there, the API's code may say why an application was refused, and applications are not counted.
            self.session.telemetry.step("error", error="ApiError" if self.ready and isinstance(error, ApiError) else errors.named(error))
            self.failed(error)
        self.show_heading()

    async def start(self) -> None:
        """Who the person is, what an application needs, and what they look for. Then the jobs."""
        session = self.session
        try:
            if not await self.ask_sign_in():
                self.show_ready(False)
                return
            self.say("Reading your account…", again=True)
            await session.refresh()
        except Exception as error:
            self.show_ready(False, f"{errors.explained(error)}\nPress k to try again.")
            raise
        self.ready = True
        self.show_ready(True)
        if self.resume and "resume" not in session.missing():
            # Given on the command line: it takes the place of the one the account has.
            await self.ask_resume()
        if not await self.get_ready() and "resume" in session.missing():
            self.say(NO_RESUME, again=True)
        self.show_heading()
        if self.never_searched():
            await self.ask_search()
        self.bring_pages()
        await self.finish_requests()
        self.watch()

    def action_sign_in(self) -> None:
        self.talk(self.start)

    # The jobs, a page at a time.

    def search_again(self) -> None:
        """The list made anew, for another search or another resume."""
        self.session.search_again()
        self.pages, self.page, self.wanted = [], 0, None
        self.selected.clear()
        self.refresh_jobs()
        self.bring_pages()

    @work(exclusive=True, group="jobs")
    async def bring_pages(self) -> None:
        """The page the person is on, and the one after it, so that it is there when they turn to it. A page is scored whole before
        it is shown, sorted once, and never moves under the reader."""
        session = self.session

        def missing() -> bool:
            # A plan has a limit, and is not spent on a page that the person may never turn to.
            ahead = 1 if session.on_plan() and self.wanted is None else 2
            return len(self.pages) < self.page + ahead

        try:
            while session.more_jobs() and missing():
                if self.waited_for():
                    self.say("Looking for jobs…", again=True)
                jobs, unknown = await session.next_page()
                if unknown and not self.pages:
                    self.say(f"AIHawk does not know {' or '.join(unknown)} as a place. Press e to write it another way.")
                if not jobs:
                    continue
                await self.score(jobs)
                jobs.sort(key=lambda job: -(session.score_of(job) or 0))
                self.pages.append([job["listingId"] for job in jobs])
                number = len(self.pages)
                if number == 1 or self.wanted == number - 1:
                    self.wanted = None
                    self.say(f"Page {number} ready." if number > 1 else f"{many(len(jobs), 'job')} on this page. Select with space, then press a.", again=True)
                    self.show_page(number - 1)
            if not self.pages:
                self.say(NO_JOBS, again=True)
            elif self.wanted is not None:
                self.wanted = None
                self.say("No more jobs for this search.")
        except Exception as error:  # noqa: BLE001  Said on the screen: the pages that came stay.
            self.wanted = None
            self.failed(error, " Press → to go on.")

    def waited_for(self) -> bool:
        """Whether the person is waiting for the page being made, and not reading another one."""
        return len(self.pages) <= self.page or self.wanted is not None

    async def score(self, jobs: list[Job]) -> None:
        """The page's jobs scored with the person's own AI, when they have one. Without, or when it does not answer, the jobs keep
        the order the search gave them."""
        session = self.session
        if not session.scoring():
            return
        if self.waited_for():
            self.say("Reading the jobs against your resume…", again=True)
        reasons: list[str] = []
        try:
            await session.score(jobs, reasons.append, lambda line: self.waited_for() and self.say(line, again=True))
        except ApiError:
            raise
        except Exception as error:  # noqa: BLE001  The jobs are here without their scores, and the line says why.
            reasons.append(f"These jobs have no scores. {errors.explained(error)}")
        why = " ".join(reasons)
        if why and why != self.no_scores:
            self.say(why)
        self.no_scores = why

    def show_page(self, number: int) -> None:
        self.page = number
        self.fit_columns(self.size.width)
        self.refresh_jobs()
        self.query_one(DataTable).move_cursor(row=0)

    def turn(self, step: int) -> None:
        """To the page before or after, on its first row. A page not ready yet opens once it is."""
        target = max(self.page + step, 0) if self.pages else 0
        if target < len(self.pages):
            if target != self.page:
                self.show_page(target)
        elif not self.session.more_jobs():
            self.say("No more jobs for this search." if self.pages else NO_JOBS, again=True)
            return
        else:
            self.wanted = target
            self.say("Looking for more jobs…", again=True)
        if self.ready and not any(worker.group == "jobs" and worker.is_running for worker in self.workers):
            self.bring_pages()

    # The keys.

    def action_toggle(self) -> None:
        job = self.current()
        if job is None:
            return
        self.selected ^= {job["listingId"]}
        table = self.query_one(DataTable)
        table.update_cell(job["listingId"], "mark", self.mark(job))
        self.show_heading()
        # Down a row, and no further: on the page's last row, selecting is not turning the page.
        table.move_cursor(row=min(table.cursor_row + 1, table.row_count - 1))

    @on(DataTable.RowSelected)
    def row_chosen(self) -> None:
        self.action_toggle()

    def action_details(self) -> None:
        """The job under the cursor, as its posting says it."""
        if job := self.current():
            self.push_screen(JobDetails(job, self.session.description, self.session.fit_of(job)))

    def action_open_link(self) -> None:
        job = self.current()
        if job and not open_link(job["url"]):
            self.say(job["url"])

    def action_sent(self) -> None:
        self.talk(self.show_sent)

    async def show_sent(self) -> None:
        """Every application, wherever it was started, and the ones an earlier version sent from this computer."""
        session = self.session
        items = sorted(session.applications.values() if self.ready else (), key=lambda item: item["sentAt"] or item["createdAt"], reverse=True)
        items.sort(key=lambda item: item["status"] not in WAITING)
        everything = [*items, *session.store.sent(earlier=True)]
        if not everything:
            self.say("No applications yet. Select jobs with space, then press a.")
            return
        chosen = await self.push_screen_wait(SentList(everything, session.answers))
        if chosen:
            await self.review_forms(chosen)

    def has_inbox(self) -> bool:
        profile = self.session.profile
        return bool(profile and profile["mail"]["address"])

    def action_inbox(self) -> None:
        profile = self.session.profile
        address = profile["mail"]["address"] if profile else None
        if address:
            self.push_screen(Inbox(address, self.session.api))
        else:
            self.say(NO_MAIL)

    def action_packs(self) -> None:
        self.talk(self.packs)

    async def packs(self) -> None:
        await self.ask_pack()

    def action_new_resume(self) -> None:
        self.talk(self.new_resume)

    async def new_resume(self) -> None:
        if not await self.ask_resume():
            self.say(NO_RESUME if "resume" in self.session.missing() else "Your resume was not changed.", again=True)
            return
        if self.session.scoring():
            # The scores there are were given against the resume before.
            self.session.forget_scores()
            self.search_again()
        await self.get_ready()

    # The same keys in the footer, where they show only when they are of use.
    action_packs_shown = action_packs
    action_inbox_shown = action_inbox
    action_give_resume = action_new_resume

    # The settings.

    def setting_rows(self) -> list[tuple[str, str, str]]:
        session = self.session
        assert session.profile is not None and session.account is not None
        search, details, resume = session.profile["search"], session.profile["details"], session.profile["resume"]
        rows = [
            ("search", "What you look for", " · ".join(part for part in (", ".join(search["titles"]) or "every job", "; ".join(search["places"])) if part)),
            ("resume", "Resume", resume["fileName"] if resume else "none yet"),
            ("details", "Your details", " ".join(part for part in (details["firstName"], details["lastName"]) if part) or "none yet"),
            ("mail", "Your mail", session.profile["mail"]["address"] or NO_ADDRESS),
            ("packs", "Applications", left_words(session.left())),
            ("scores", "Scores", self.scores_row()),
            ("account", "Signed in as", session.account["email"]),
            ("folder", "Your files", str(session.config.workspace)),
        ]
        if before.browser_profile(session.config):
            rows.append(("browser", "Old browser", "an earlier version signed in to your mail there: delete it"))
        return rows

    def using(self) -> str:
        """Which plan gives the scores, for the heading."""
        worker = self.session.worker()
        return f"Using {worker.name} plan" if worker else ""

    def scores_row(self) -> str:
        session = self.session
        worker = session.worker()
        if worker is session.plan:
            return f"Using ChatGPT plan, {session.chatgpt.email()}"
        if worker is not None:
            return "Using Claude plan, through Claude Code here"
        return "off: use your ChatGPT or Claude plan (new)"

    def action_settings(self) -> None:
        self.talk(self.settings)

    async def settings(self) -> None:
        while (choice := await self.push_screen_wait(Settings(self.setting_rows()))) is not None:
            if await self.change(choice):
                break
        self.show_heading()

    async def change(self, choice: str) -> bool:
        """One setting changed; whether the settings close with it, because the list behind them changes."""
        session = self.session
        if choice == "search" and await self.ask_search():
            self.search_again()
            return True
        if choice == "resume":
            await self.new_resume()
            return True
        if choice == "mail":
            self.action_inbox()
            return True
        if choice == "details":
            await self.ask_details()
        elif choice == "packs":
            await self.ask_pack()
        elif choice == "scores" and await self.ask_scores():
            self.search_again()
            return True
        elif choice == "account" and await self.ask_sign_out():
            self.leave_ready()
            return True
        elif choice == "folder" and not open_folder(session.config.workspace):
            self.say(str(session.config.workspace))
        elif choice == "browser" and await self.push_screen_wait(
            Confirm("Delete the browser AIHawk used before?", "It holds the sign-in to your mail and to job sites. Nothing uses it any more. Enter deletes it · Esc keeps it")
        ):
            await asyncio.to_thread(before.forget_browser, session.config)
            self.say("The old browser is deleted, with its sign-ins.")
        return False

    # Applying.

    def action_apply(self) -> None:
        self.talk(self.apply_selected)

    def can_send(self, job: Job) -> bool:
        """Whether an application can start for the job: not when there is one, unless that one failed."""
        status = self.session.status_of(job)
        if status and status != "failed":
            self.say(f"{job['company']}: {job['title']}: {sent_word(status)} already, skipped.")
            return False
        return True

    async def apply_selected(self) -> None:
        """The person's yes to a list of jobs: each form is filled in for them to read, or, when they chose so here, sent."""
        session = self.session
        current = self.current()
        chosen = [session.jobs[key] for page in self.pages for key in page if key in self.selected] or ([current] if current else [])
        jobs = [job for job in chosen if self.can_send(job)]
        if not jobs:
            return
        # Read now: a pack may have been bought, or a resume given, on the website.
        await session.refresh()
        if not await self.get_ready():
            self.say("An application needs that first. Press a when you have it.")
            return
        if not session.left() and not await self.ask_pack():
            return
        if len(jobs) > session.left():
            self.say(f"You have {left_words(session.left())}, so these are the first of the {len(jobs)} jobs you selected. Press b for more.")
            jobs = jobs[: session.left()]
        choice = await self.push_screen_wait(SendBatch(jobs, session.left()))
        if choice is None:
            self.say("Nothing was sent.")
            return
        await self.send(session.ask([as_request(job) for job in jobs], review=choice == "review"))

    async def finish_requests(self) -> None:
        """What an earlier run asked for and never heard about: AIHawk was closed, or the connection was lost, in the middle."""
        requests = self.session.store.requests()
        if requests:
            await self.send(requests, unheard=True)

    async def send(self, requests: list[Request], unheard: bool = False) -> None:
        """The applications of these requests started, and what came of each said."""
        session = self.session
        outcomes: list[tuple[ApplyOutcome, dict[str, str], bool]] = []
        for request in requests:
            while True:
                if unheard and not await self.push_screen_wait(self._unheard(request)):
                    session.store.end_request(request)
                    break
                self.say(f"Starting {many(len(request.jobs), 'application')}…", again=True)
                try:
                    results = await session.finish(request)
                except ApiError as error:
                    if not error.unanswered:
                        for other in requests:
                            # The rest would be refused for the same reason: none of them is asked by itself later.
                            session.store.end_request(other)
                        if outcomes:
                            await self.tell(outcomes)
                        raise
                    unheard = True
                    continue
                outcomes += zip(results, request.jobs, [request.review] * len(results), strict=False)
                break
        if outcomes:
            await self.tell(outcomes)

    @staticmethod
    def _unheard(request: Request) -> Confirm:
        names = ", ".join(job["company"] or job.get("jobUrl", "") for job in request.jobs[:3]) + (" and others" if len(request.jobs) > 3 else "")
        words = f"AIHawk did not hear back about {many(len(request.jobs), 'application')}: {names}"
        return Confirm(words, "Enter asks again: a job that was started already is not started twice · Esc leaves it, and s shows what was started")

    async def tell(self, outcomes: list[tuple[ApplyOutcome, dict[str, str], bool]]) -> None:
        """What came of the jobs asked for. The ones whose form cannot be shown first are asked about once more: they go only with
        a yes of their own."""
        started = [review for outcome, _, review in outcomes if outcome["ok"]]
        self.selected -= {job.get("listingId", "") for outcome, job, _ in outcomes if outcome["ok"]}
        for outcome, job, _ in outcomes:
            if not outcome["ok"] and outcome["code"] != NOT_REVIEWABLE:
                self.say(f"{job['company'] or job.get('jobUrl')}: {outcome['message']}")
        if started:
            words = "AIHawk tells you when a form is ready to read" if any(started) else "They are sent as soon as the forms are filled in"
            self.say(f"{many(len(started), 'application')} started. {words}. You can close AIHawk meanwhile.", replace=True)
        unseen = [job for outcome, job, _ in outcomes if not outcome["ok"] and outcome["code"] == NOT_REVIEWABLE]
        self.show_marks()
        self.watch()
        if unseen:
            names = "\n".join(f"{job['company']}: {job['title']}" for job in unseen)
            whose = "This company's form" if len(unseen) == 1 else "These companies' forms"
            question = f"{whose} cannot be shown before it is sent. Send without review?" if len(unseen) == 1 else f"{whose} cannot be shown before they are sent. Send without review?"
            if await self.push_screen_wait(Confirm(question, f"{names}\n\nEnter sends in your name, with your resume and your details · Esc leaves out")):
                await self.send(self.session.ask(unseen, review=False))

    # The applications on their way, and the ones that wait for the person.

    @work(exclusive=True, group="watch")
    async def watch(self) -> None:
        """Looks at the applications for as long as AIHawk is open: they go on at AIHawk's side, also while it is closed, and may
        have been started on the website or by an agent."""
        stood: dict[str, str] | None = None
        while True:
            try:
                changed = await self.session.refresh_applications()
                for _, item in changed:
                    self.tell_change(item)
                if not self.looked and (waits := len(self.session.waiting())):
                    self.say(f"{many(waits, 'application')} {'waits' if waits == 1 else 'wait'} for you. Press v.")
                stand = {key: item["status"] for key, item in self.session.applications.items()}
                # Nothing is drawn again, and what is left is not asked for, while nothing moved.
                if stand != stood:
                    self.show_marks()
                    await self.session.refresh()
                    self.show_heading()
                self.looked, stood = True, stand
            except ApiError as error:
                # Said once it matters: a look that fails is made again, and the list stands as it was.
                if error.code == "signed_out":
                    self.failed(error)
                    return
            await asyncio.sleep(SOON if any(item["status"] == "sending" for item in self.session.applications.values()) else SELDOM)

    def tell_change(self, item: Application) -> None:
        """One line for an application that moved, in words the person can act on."""
        company = clipped(item["company"] or "One application", 40).plain
        if item["status"] == "needs_review":
            self.say(f"{company}: the form is filled in. Press v to read it.")
        elif item["status"] == "needs_answers":
            self.say(f"{company}: the company asks {many(item['questionCount'], 'more question')}. Press v to answer.")
        elif item["status"] == "failed":
            self.say(f"{company}: not sent. {item['failure']['message'] if item['failure'] else ''}".rstrip())
        elif item["status"] != "sending":
            self.say(f"{company}: {sent_word(item['status'])}.")

    def action_review(self) -> None:
        self.talk(self.review_forms)

    action_review_next = action_review

    async def review_forms(self, first: str = "") -> None:
        """The forms that wait, one after the other, until the person leaves or none is left."""
        session = self.session
        seen: set[str] = set()
        application_id = first
        while True:
            waiting = [item["applicationId"] for item in session.waiting() if item["applicationId"] not in seen]
            application_id = application_id or next(iter(waiting), "")
            if not application_id:
                self.say("That was the last one." if seen else NOTHING_WAITS)
                break
            seen.add(application_id)
            company = clipped((session.applications.get(application_id) or {}).get("company") or "The application", 40).plain
            decided = await self.push_screen_wait(ReviewScreen(session, application_id))
            if decided == "sent":
                self.say(f"{company}: on its way.")
            elif decided == "rejected":
                self.say(f"{company}: dropped, nothing was sent.")
            if decided in ("sent", "rejected", "gone"):
                self.watch()
            if decided == "later":
                break
            application_id = ""
        self.show_marks()

    # Leaving.

    def action_leave(self) -> None:
        """Ctrl+C: copies what is selected on the screen and stays, as everywhere else; with nothing selected it leaves."""
        focused = self.focused
        if isinstance(focused, Input) and not focused.password and focused.selected_text:
            focused.action_copy()
            return
        selected = self.screen.get_selected_text()
        if selected:
            self.copy_to_clipboard(selected)
            self.screen.clear_selection()
            self.notify("Copied.", timeout=2)
            return
        self.exit()
