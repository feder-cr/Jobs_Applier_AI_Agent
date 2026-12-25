"""The screens AIHawk opens over its list: a question, a form, the jobs to apply to, what was sent, a job's details, a message,
the settings. Each is self-contained and reports back by what it dismisses with."""

from __future__ import annotations

import asyncio
from collections.abc import Awaitable, Callable
from typing import Any, ClassVar

from rich.text import Text
from textual import events, on, work
from textual.app import ComposeResult
from textual.binding import Binding
from textual.containers import Horizontal, Vertical, VerticalScroll
from textual.screen import ModalScreen
from textual.widgets import DataTable, Footer, Input, RichLog, Static

from aihawk import errors
from aihawk.forms import DRAFTS
from aihawk.links import open_link
from aihawk.profile import NO, YES, Line
from aihawk.shapes import Answer, Application, Job, MessageDetail
from aihawk.store import SENT_MARKS, WAITING, Sent, sent_word
from aihawk.wording import day, story, when_short

# The two colors that say something, as the website has them at night: brown waits for the person, and red failed.
BROWN, RED = "#d8a777", "#f0907a"

# Below this width there is no room for the location beside the company and the role.
WIDE_ENOUGH = 100


class Said(RichLog):
    """The log, written again when its width changes: a line wrapped for a wider log was cut, one for a narrower one left
    the rest of the line empty."""

    def __init__(self, **options: Any) -> None:
        super().__init__(**options)
        self.said: list[str] = []
        self.counting = False
        self.wrapped_for = 0

    def say(self, line: str, again: bool = False, replace: bool = False) -> None:
        """A line at the bottom. With `again`, a count that changes: it takes the place of the count before it, and the
        log keeps one line for it, not one per step. With `replace`, a line that ends a count: it takes the place of the
        count, and stays."""
        if (again or replace) and self.counting and self.said:
            self.said[-1] = line
            self.clear()
            for kept in self.said:
                self.write(kept)
        else:
            self.said.append(line)
            self.write(line)
        self.counting = again

    def on_resize(self, event: events.Resize) -> None:
        width = self.scrollable_content_region.width
        if self.wrapped_for and width != self.wrapped_for:
            self.clear()
            for line in self.said:
                self.write(line)
        self.wrapped_for = width


class Rows(DataTable):
    """A table read row by row: Home and End take the cursor to the first and the last row. DataTable's own Home and End
    only scroll the view, and left the cursor behind, out of sight, where the next arrow brought the view back."""

    BINDINGS: ClassVar = [Binding("home", "scroll_top", show=False), Binding("end", "scroll_bottom", show=False)]


class TextPrompt(ModalScreen[str | None]):
    """One question, one line of answer. Enter answers, Escape skips."""

    BINDINGS: ClassVar = [Binding("escape", "skip", "Skip"), Binding("ctrl+o", "open_link", show=False)]

    def __init__(
        self, question: str, *, placeholder: str = "", password: bool = False, hint: str = "Enter · Esc goes back", value: str | None = None,
        check: Callable[[str], str | None] | None = None, problem: str = "", link: str = "",
    ) -> None:
        super().__init__()
        # With a value to change, Enter on an empty line clears it, and only Esc leaves it as it is.
        self.value = value
        self.question = question
        self.placeholder = placeholder
        self.password = password
        self.hint = hint
        # What is wrong with an answer, in a few words, or None when it will do: said in this dialog, which stays open, because
        # the log it would otherwise go to is behind it.
        self.check = check
        # Something already wrong when the question opens, such as the key that was refused and is asked for again.
        self.problem = problem
        # An address Ctrl+O opens in the person's browser, for a question whose answer is got there.
        self.link = link

    def compose(self) -> ComposeResult:
        with Vertical(id="dialog"):
            yield Static(self.question, id="question", markup=False)
            yield Input(value=self.value or "", placeholder=self.placeholder, password=self.password, id="answer")
            yield Static("", id="problem", markup=False)
            yield Static(self.hint, classes="hint", markup=False)

    def on_mount(self) -> None:
        if self.problem:
            self.query_one("#problem", Static).update(self.problem)
        self.query_one("#problem").display = bool(self.problem)

    @on(Input.Changed)
    def edited(self, event: Input.Changed) -> None:
        # Not at the change that puts in what the question opens with: its problem is about just that.
        if event.value != (self.value or ""):
            self.query_one("#problem").display = False

    @on(Input.Submitted)
    def answered(self, event: Input.Submitted) -> None:
        answer = event.value.strip()
        if self.check and (problem := self.check(answer)):
            self.query_one("#problem", Static).update(problem)
            self.query_one("#problem").display = True
            return
        self.dismiss(answer if self.value is not None else answer or None)

    def action_skip(self) -> None:
        self.dismiss(None)

    def action_open_link(self) -> None:
        if self.link:
            open_link(self.link)


class CodePrompt(TextPrompt):
    """The code that was emailed. Ctrl+R asks for a new one: AGAIN, which is no code."""

    AGAIN = "again"
    BINDINGS: ClassVar = [Binding("ctrl+r", "again", show=False)]

    def action_again(self) -> None:
        self.dismiss(self.AGAIN)


class Choice(ModalScreen[str | None]):
    """A question with a few answers to pick from: the arrows move, Enter picks, Escape picks none (None)."""

    # The arrows and the page keys are the table's: the page keys turn the words above it, which in a small window are more than fit.
    BINDINGS: ClassVar = [
        Binding("escape", "skip", "Later"), Binding("pagedown", "read(1)", show=False, priority=True), Binding("pageup", "read(-1)", show=False, priority=True),
    ]  # fmt: skip

    def __init__(self, question: str, body: str, options: list[tuple[str, str]], hint: str, footnote: str = "") -> None:
        super().__init__()
        self.question = question
        self.body = body
        # Each answer's key, which dismisses the screen, and the words the person reads.
        self.options = options
        self.hint = hint
        # A line under the answers that is always shown, such as an address for a computer where no browser opens.
        self.footnote = footnote

    def compose(self) -> ComposeResult:
        with VerticalScroll(id="dialog"):
            yield Static(self.question, id="question", markup=False)
            yield Static(self.body, markup=False)
            with Vertical(classes="always"):
                yield Rows(id="choices", cursor_type="row", show_header=False)
                if self.footnote:
                    yield Static(self.footnote, classes="hint", markup=False)
                yield Static(self.hint, classes="hint", markup=False)

    def on_mount(self) -> None:
        table = self.query_one(DataTable)
        table.add_column("Answer", key="answer", width=max(20, *(len(label) for _, label in self.options)))
        for key, label in self.options:
            table.add_row(Text(label), key=key)
        table.focus()

    @on(DataTable.RowSelected)
    def chosen(self, event: DataTable.RowSelected) -> None:
        event.stop()
        self.dismiss(event.row_key.value)

    def action_read(self, down: int) -> None:
        self.query_one("#dialog").scroll_relative(y=3 * down, animate=False)

    def action_skip(self) -> None:
        self.dismiss(None)


class YesNo(Static, can_focus=True):
    """Yes, no, or nothing said yet. Space and the side arrows change it, and so do y and n."""

    BINDINGS: ClassVar = [
        Binding("space,left,right", "turn", show=False),
        Binding("y", "say('yes')", show=False),
        Binding("n", "say('no')", show=False),
        Binding("enter", "screen.next", show=False),
    ]

    def __init__(self, value: str, **options: Any) -> None:
        super().__init__(**options)
        self.value = value

    def render(self) -> Text:
        return Text({YES: "‹ Yes ›", NO: "‹ No ›"}.get(self.value, "‹ yes or no? ›"))

    def action_turn(self) -> None:
        self.action_say(NO if self.value == YES else YES)

    def action_say(self, value: str) -> None:
        self.value = value
        self.refresh()


class Form(ModalScreen[bool]):
    """A few lines to fill in, all in view. `save` is given what they hold and answers with what is wrong, by line, or with nothing
    once it is saved: the form stays open until then. True when it was saved, False when it was left for later."""

    BINDINGS: ClassVar = [
        Binding("escape", "leave", "Later"),
        Binding("ctrl+s", "save", "Save"),
        Binding("down", "next(False)", show=False),
        Binding("up", "app.focus_previous", show=False),
    ]

    def __init__(self, title: str, lines: list[Line], save: Callable[[dict[str, str]], Awaitable[tuple[dict[str, str], str]]], intro: str = "") -> None:
        super().__init__()
        self.title_text = title
        self.intro = intro
        self.lines = lines
        self.save = save

    def compose(self) -> ComposeResult:
        with Vertical(id="wide"):
            yield Static(self.title_text, id="question", markup=False)
            if self.intro:
                yield Static(self.intro, classes="hint", markup=False)
            with VerticalScroll(id="lines", can_focus=False):
                for line in self.lines:
                    with Horizontal(classes="line"):
                        yield Static(line.label, classes="label", markup=False)
                        yield YesNo(line.value, id=line.name) if line.yes_no else Input(line.value, placeholder=line.hint or ("may stay empty" if line.optional else ""), id=line.name, compact=True, select_on_focus=False)
                    yield Static("", id=f"{line.name}-problem", classes="problem", markup=False)
            yield Static("", id="problem", classes="problem", markup=False)
            yield Static("Enter or ↓ next line · Ctrl+S saves · Esc later", classes="hint")

    def on_mount(self) -> None:
        self.show({}, "")
        # The first line that is still empty is what the person has to do here.
        first = next((line for line in self.lines if not line.value and not line.optional), self.lines[0])
        self.query_one(f"#{first.name}").focus()

    def show(self, problems: dict[str, str], other: str) -> None:
        for line in self.lines:
            self._say(f"#{line.name}-problem", problems.get(line.name, ""))
        self._say("#problem", other)
        if name := next((line.name for line in self.lines if line.name in problems), ""):
            self.query_one(f"#{name}").focus()

    def _say(self, where: str, text: str) -> None:
        said = self.query_one(where, Static)
        said.update(text)
        said.display = bool(text)

    @on(Input.Submitted)
    def submitted(self) -> None:
        self.action_next()

    def action_next(self, save: bool = True) -> None:
        """To the next line; after the last one, Enter saves."""
        if self.focused is not None and self.focused.id == self.lines[-1].name:
            if save:
                self.action_save()
        else:
            self.app.action_focus_next()

    @work(exclusive=True)
    async def action_save(self) -> None:
        self._say("#problem", "Saving…")
        values = {line.name: self.query_one(f"#{line.name}").value for line in self.lines}  # type: ignore[attr-defined]
        try:
            problems, other = await self.save(values)
        except Exception as error:  # noqa: BLE001  Said here: what the person typed must not be lost with the form.
            problems, other = {}, errors.explained(error)
        if not self.is_attached:
            # Left in the middle of it.
            return
        if problems or other:
            self.show(problems, other)
        else:
            self.dismiss(True)

    def action_leave(self) -> None:
        self.dismiss(False)


class Waiting(ModalScreen[bool]):
    """Something the person does in their browser. AIHawk looks every few seconds whether it is done; Escape stops looking."""

    BINDINGS: ClassVar = [Binding("escape", "leave", "Later"), Binding("ctrl+o", "open_link", "Open again"), Binding("ctrl+y", "copy", "Copy the address")]
    # Seconds between two looks, and how many of them before it looks four times less often.
    EVERY = 3.0
    MANY = 60

    def __init__(self, text: str, link: str, done: Callable[[], Awaitable[bool]]) -> None:
        super().__init__()
        self.text = text
        self.link = link
        self.done = done

    def compose(self) -> ComposeResult:
        with Vertical(id="dialog"):
            yield Static(self.text, id="question", markup=False)
            # Shown whole and as a link: on a computer with no browser this is how the person gets there.
            yield Static(Text(self.link, style=f"link {self.link}"), id="address")
            yield Static("", id="problem", classes="problem", markup=False)
            yield Static("Waiting for it here…", classes="hint")
            yield Footer()

    def on_mount(self) -> None:
        open_link(self.link)
        self.look()

    @work(exclusive=True)
    async def look(self) -> None:
        looks = 0
        # Taken once: the person may leave in the middle of a look, and the screen is gone when it ends.
        problem = self.query_one("#problem", Static)
        while True:
            await asyncio.sleep(self.EVERY if looks < self.MANY else self.EVERY * 4)
            looks += 1
            try:
                if await self.done():
                    self.dismiss(True)
                    return
                problem.update("")
            except Exception as error:  # noqa: BLE001  A look that fails is not the end: the next one may not.
                problem.update(errors.explained(error))

    def action_leave(self) -> None:
        self.dismiss(False)

    def action_open_link(self) -> None:
        open_link(self.link)

    def action_copy(self) -> None:
        self.app.copy_to_clipboard(self.link)
        self.notify("Copied.", timeout=2)


class SendBatch(ModalScreen[str | None]):
    """The one question before anything starts: these jobs, now. Enter goes on, with a review of each form ("review") or, once the
    person has turned that off, without ("send"); Escape cancels."""

    BINDINGS: ClassVar = [Binding("enter", "go", "Go on"), Binding("v", "turn", "Review on or off"), Binding("escape", "leave", "Cancel")]

    def __init__(self, jobs: list[Job], left: int, review: bool = True) -> None:
        super().__init__()
        self.jobs = jobs
        self.left = left
        self.review = review

    def compose(self) -> ComposeResult:
        lines = [f"{index}. {job['company']}: {job['title']}" for index, job in enumerate(self.jobs, 1)]
        with VerticalScroll(id="dialog"):
            yield Static("", id="question", markup=False)
            yield Static(f"Uses {len(self.jobs)} of your {self.left:,} application{'' if self.left == 1 else 's'}. One that is not sent is given back.", classes="hint", markup=False)
            yield Static("\n".join(lines), id="batch", markup=False)
            with Vertical(classes="always"):
                yield Static("", id="how", markup=False)
                yield Footer()

    def on_mount(self) -> None:
        self.show()

    def show(self) -> None:
        many = f"{len(self.jobs)} application{'' if len(self.jobs) == 1 else 's'}"
        self.query_one("#question", Static).update(f"Prepare {many}?" if self.review else f"Send {many} without review?")
        self.query_one("#how", Static).update(
            f"Review: on. Each company's form is filled in, and you read it before it is sent. {DRAFTS}" if self.review
            else "Review: off. Each company's form is filled in with your resume and your details, and sent in your name without showing it to you first."
        )

    def action_turn(self) -> None:
        self.review = not self.review
        self.show()

    def action_go(self) -> None:
        self.dismiss("review" if self.review else "send")

    def action_leave(self) -> None:
        self.dismiss(None)


def clipped(text: str, width: int) -> Text:
    """A cell's text that fits its column, with an ellipsis where it is cut: the table would cut it mid-word without one."""
    cell = Text(" ".join(text.split()), no_wrap=True)
    cell.truncate(max(width, 1), overflow="ellipsis")
    return cell


def status_words(item: Application | Sent) -> str:
    """How it went, with the sign the list gives it: ✓ sent, ? sent but not confirmed, ✗ not sent, ! waits for the person, … on
    its way."""
    status = item.status if isinstance(item, Sent) else item["status"]
    return f"{SENT_MARKS.get(status, '')} {sent_word(status)}".strip()


# The sent list's status column: the longest of the words that fit, the rest is in the details.
STATUS_WIDTH = 22


class SentList(ModalScreen[str | None]):
    """Every application, the ones that wait for the person first, then the newest. Enter opens one: a waiting one dismisses the
    list with its id, and any other is shown in full."""

    BINDINGS: ClassVar = [Binding("escape,q,s", "close", "Back")]

    def __init__(self, items: list[Application | Sent], read: Callable[[str], Awaitable[list[Answer]]]) -> None:
        super().__init__()
        self.items = items
        # The answers that were sent with one of the API's applications.
        self.read = read

    def compose(self) -> ComposeResult:
        with Vertical(id="wide"):
            yield Static("Applications", id="question", markup=False)
            yield Rows(id="sent", cursor_type="row")
            yield Static("Enter opens one · Esc goes back", classes="hint")

    def on_mount(self) -> None:
        table = self.query_one(DataTable)
        # What is left beside the time and the status, inside this screen's 95% and its padding, goes to the words.
        wide = self.app.size.width >= WIDE_ENOUGH
        left = int(self.app.size.width * 0.95) - 8 - 2 * (4 if wide else 3) - 16 - STATUS_WIDTH
        words = [("Company", left * 2 // 5), ("Role", left - left * 2 // 5)] if wide else [("Company", left)]
        widths = (16, *(width for _, width in words), STATUS_WIDTH)
        for (label, width) in zip(("When", *(label for label, _ in words), "Status"), widths, strict=True):
            table.add_column(label, key=label, width=width)
        for index, item in enumerate(self.items):
            when, company, title = (item.when, item.company, item.title) if isinstance(item, Sent) else (item["sentAt"] or item["createdAt"], item["company"] or "", item["title"] or "")
            cells = (when_short(when), company, *([title] if wide else []), status_words(item))
            table.add_row(*(clipped(cell, width) for cell, width in zip(cells, widths, strict=True)), key=str(index))
        table.focus()

    @on(DataTable.RowSelected)
    def chosen(self, event: DataTable.RowSelected) -> None:
        # Stopped here: the same event would reach the app and open the main list's job as well.
        event.stop()
        item = self.items[int(event.row_key.value or 0)]
        if not isinstance(item, Sent) and item["status"] in WAITING:
            self.dismiss(item["applicationId"])
        else:
            self.app.push_screen(SentDetails(item, self.read))

    def action_close(self) -> None:
        self.dismiss(None)


class SentDetails(ModalScreen[None]):
    BINDINGS: ClassVar = [Binding("escape,enter,q", "close", "Back"), Binding("o", "open_link", "Open the posting")]

    def __init__(self, item: Application | Sent, read: Callable[[str], Awaitable[list[Answer]]]) -> None:
        super().__init__()
        self.item = item
        self.read = read
        self.url = item.url if isinstance(item, Sent) else item["url"] or ""

    def compose(self) -> ComposeResult:
        item = self.item
        title, company = (item.title, item.company) if isinstance(item, Sent) else (item["title"] or "", item["company"] or "")
        with Vertical(id="dialog"):
            yield Static(Text(title), id="question")
            yield Static(Text(company), classes="hint")
            with VerticalScroll(id="summary"):
                yield Static(Text("\n".join(story(item))))
                yield Static("", id="answers")
            yield Footer()

    def on_mount(self) -> None:
        if not isinstance(self.item, Sent) and self.item["status"] in ("sent", "not_confirmed"):
            self.show_answers(self.item["applicationId"])

    @work(exclusive=True)
    async def show_answers(self, application_id: str) -> None:
        """What the form was sent with, in the company's own questions."""
        said = self.query_one("#answers", Static)
        try:
            answers = await self.read(application_id)
        except Exception as error:  # noqa: BLE001  The rest of the screen stands without them.
            said.update(Text(f"\n{errors.explained(error)}"))
            return
        told = Text()
        for answer in answers:
            told.append(f"\n\n{answer['label']}\n", style="bold").append(answer["value"] or "-")
        said.update(told)

    def action_close(self) -> None:
        self.dismiss(None)

    def action_open_link(self) -> None:
        open_link(self.url)


class Reader(ModalScreen[None]):
    """A text to read: a title, a line under it, and the text, which the arrows and Page Down scroll."""

    BINDINGS: ClassVar = [Binding("escape,q", "close", "Back", key_display="esc")]

    def __init__(self, title: str, under: str, text: str) -> None:
        super().__init__()
        self.title_text = title
        self.under = under
        self.text = text

    def compose(self) -> ComposeResult:
        with Vertical(id="reader"):
            # Text, because a string is read as markup, and these words are other people's: "[/x] Engineer" would stop the screen.
            yield Static(Text(self.title_text), id="question")
            yield Static(Text(self.under), classes="hint")
            with VerticalScroll(id="text"):
                yield Static(Text(self.text), id="words")
            yield Footer()

    def on_mount(self) -> None:
        self.query_one("#text").focus()

    def action_close(self) -> None:
        self.dismiss(None)


class JobDetails(Reader):
    """The job as its posting says it: the role, the company, where, the pay when it says it, and the posting's text. Above it, how
    well it fits the person, when their AI said so."""

    BINDINGS: ClassVar = [
        Binding("space,enter", "select", "Select", key_display="space"),
        Binding("i", "close", show=False),
        Binding("o", "open_link", "Open the posting"),
    ]
    NO_TEXT = "This posting has no description. You can still apply to it."

    def __init__(self, job: Job, read: Callable[[str], Awaitable[str]], fit: str = "") -> None:
        facts = (job["company"], ", ".join(job["locations"]), job["workplace"], job["employment"], job["salary"], f"posted {day(job['postedAt'])}" if job["postedAt"] else "")
        super().__init__(job["title"], " · ".join(fact for fact in facts if fact), "Reading the posting…")
        self.job = job
        self.read = read
        self.fit = fit

    def on_mount(self) -> None:
        super().on_mount()
        self.show_text()

    @work(exclusive=True)
    async def show_text(self) -> None:
        words = self.query_one("#words", Static)
        try:
            text = await self.read(self.job["listingId"]) or self.NO_TEXT
        except Exception as error:  # noqa: BLE001  Said where the text would be.
            text = errors.explained(error)
        words.update(Text(f"{self.fit}\n\n{text}" if self.fit else text))

    def action_select(self) -> None:
        self.dismiss(None)
        self.app.action_toggle()  # type: ignore[attr-defined]

    def action_open_link(self) -> None:
        open_link(self.job["url"])


class Inbox(ModalScreen[None]):
    """The mail that came to the person's AIHawk address, the newest first. Enter reads one."""

    BINDINGS: ClassVar = [Binding("escape,q,m", "close", "Back"), Binding("r", "look", "Look again")]

    def __init__(self, address: str, api: Any) -> None:
        super().__init__()
        self.address = address
        self.api = api

    def compose(self) -> ComposeResult:
        with Vertical(id="wide"):
            yield Static(self.address, id="question", markup=False)
            yield Rows(id="sent", cursor_type="row")
            yield Static("Looking for mail…", id="problem", markup=False, classes="hint")
            yield Static("Enter reads one · r looks again · Esc goes back", classes="hint")

    def on_mount(self) -> None:
        table = self.query_one(DataTable)
        left = int(self.app.size.width * 0.95) - 8 - 2 * 3 - 16
        self.widths = (16, left // 3, left - left // 3)
        for label, width in zip(("When", "From", "Subject"), self.widths, strict=True):
            table.add_column(label, key=label, width=width)
        table.focus()
        self.action_look()

    @work(exclusive=True)
    async def action_look(self) -> None:
        said, table = self.query_one("#problem", Static), self.query_one(DataTable)
        try:
            messages = (await self.api.inbox())["messages"]
        except Exception as error:  # noqa: BLE001  Said on the screen.
            said.update(errors.explained(error))
            return
        table.clear()
        for item in messages:
            cells = (when_short(item["receivedAt"]), item["fromName"] or item["from"], item["subject"] or item["preview"] or "")
            table.add_row(*(clipped(cell, width) for cell, width in zip(cells, self.widths, strict=True)), key=item["messageId"])
        said.update("" if messages else "No mail yet. What companies write to this address shows here.")

    @on(DataTable.RowSelected)
    def chosen(self, event: DataTable.RowSelected) -> None:
        event.stop()
        self.open(str(event.row_key.value))

    @work(exclusive=True)
    async def open(self, message_id: str) -> None:
        said = self.query_one("#problem", Static)
        try:
            message: MessageDetail = await self.api.message(message_id)
        except Exception as error:  # noqa: BLE001  Said on the screen.
            said.update(errors.explained(error))
            return
        sender = f"{message['fromName']} <{message['from']}>" if message["fromName"] else message["from"]
        self.app.push_screen(Reader(message["subject"] or "No subject", f"{sender} · {when_short(message['receivedAt'])}", message["text"]))

    def action_close(self) -> None:
        self.dismiss(None)


class Settings(ModalScreen[str | None]):
    """Everything that can be changed, one row each. Enter changes the row, Esc goes back."""

    BINDINGS: ClassVar = [Binding("escape,q,e", "close", "Back")]

    def __init__(self, rows: list[tuple[str, str, str]], title: str = "Settings") -> None:
        super().__init__()
        self.rows = rows
        self.title_text = title

    def compose(self) -> ComposeResult:
        with Vertical(id="wide"):
            yield Static(self.title_text, id="question", markup=False)
            yield Rows(id="settings", cursor_type="row", show_header=False)
            yield Static("Enter changes it · Esc goes back", classes="hint")

    def on_mount(self) -> None:
        table = self.query_one(DataTable)
        room = max(20, int(self.app.size.width * 0.95) - 8 - 4 - 22)
        table.add_column("What", key="what", width=22)
        table.add_column("Now", key="now", width=room)
        for key, label, now in self.rows:
            table.add_row(Text(label), Text(now), key=key)
        table.focus()

    @on(DataTable.RowSelected)
    def chosen(self, event: DataTable.RowSelected) -> None:
        event.stop()
        self.dismiss(event.row_key.value)

    def action_close(self) -> None:
        self.dismiss(None)


class Confirm(ModalScreen[bool]):
    """A question with no answer to type: Enter says yes, Escape says no. With a link, Ctrl+O opens it. The hint's last paragraph,
    which says what the keys do, is always shown. In a small window the rest scrolls above it."""

    BINDINGS: ClassVar = [
        Binding("enter", "answer(True)", "Yes", priority=True), Binding("escape", "answer(False)", "No"), Binding("ctrl+o", "open_link", show=False),
    ]  # fmt: skip

    def __init__(self, question: str, hint: str, link: str = "") -> None:
        super().__init__()
        self.question = question
        self.hint = hint
        # An address Ctrl+O opens in the person's browser, for a question whose answer is got there.
        self.link = link

    def compose(self) -> ComposeResult:
        *body, keys = self.hint.rsplit("\n\n", 1)
        with VerticalScroll(id="dialog"):
            yield Static(self.question, id="question", markup=False)
            if body:
                yield Static(body[0], classes="hint", markup=False)
            yield Static(keys, classes="hint always", markup=False)

    def action_answer(self, yes: bool) -> None:
        self.dismiss(yes)

    def action_open_link(self) -> None:
        if self.link:
            open_link(self.link)
