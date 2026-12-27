"""The review: the company's form as it stands filled in, before anything is submitted. What needs an answer comes first, each
field is changed where it stands, and nothing is sent until the person says so here."""

from __future__ import annotations

import asyncio
from collections.abc import Awaitable, Callable
from typing import ClassVar

from rich.text import Text
from textual import on, work
from textual.app import ComposeResult
from textual.binding import Binding
from textual.containers import Horizontal, Vertical, VerticalScroll
from textual.geometry import Region
from textual.message import Message
from textual.screen import ModalScreen
from textual.strip import Strip
from textual.widget import Widget
from textual.widgets import Footer, Input, OptionList, SelectionList, Static, TextArea
from textual.widgets.option_list import Option

from aihawk import errors
from aihawk.api import ApiError
from aihawk.forms import DRAFTS, LONG, NotAnAnswer, Sheet, empty, options, parse, several, words
from aihawk.links import open_link
from aihawk.screens import BROWN, Choice, Confirm
from aihawk.session import Session
from aihawk.shapes import ReviewField, Value
from aihawk.wording import day

NEEDED = "Needs your answer first"
# The choice that empties a field that may stay empty.
NOTHING = "(leave empty)"


class Done(Message):
    """An editor is finished: with the value the person gave, or, given up, with none to take."""

    def __init__(self, value: Value | None = None, taken: bool = True) -> None:
        super().__init__()
        self.value = value
        self.taken = taken


class Line(Input):
    """A field written on one line."""

    BINDINGS: ClassVar = [Binding("escape", "give_up", "Leave as it was")]

    def __init__(self, item: ReviewField, now: Value | None) -> None:
        super().__init__("" if empty(now) else words(item, now), placeholder="2026-12-31" if item["kind"] == "date" else "", compact=True)
        self.item = item

    @on(Input.Submitted)
    def take(self, event: Input.Submitted) -> None:
        event.stop()
        try:
            self.post_message(Done(parse(self.item, [event.value])))
        except NotAnAnswer as error:
            self.notify(str(error), severity="warning")

    def action_give_up(self) -> None:
        self.post_message(Done(taken=False))


class Lines(TextArea):
    """A field written on several lines, such as a letter."""

    BINDINGS: ClassVar = [Binding("ctrl+s", "take", "Keep it", priority=True), Binding("escape", "give_up", "Leave as it was", priority=True)]

    def __init__(self, item: ReviewField, now: Value | None) -> None:
        super().__init__("" if empty(now) else str(now), soft_wrap=True, compact=True)
        self.item = item

    def render_lines(self, crop: Region) -> list[Strip]:
        # Textual may paint the screen once more after this is taken away. A text area has no styles by then, and would end the app.
        return super().render_lines(crop) if self.is_attached else [Strip.blank(crop.width)] * crop.height

    def action_take(self) -> None:
        self.post_message(Done(parse(self.item, [self.text])))

    def action_give_up(self) -> None:
        self.post_message(Done(taken=False))


class Pick(Vertical):
    """A field picked from a list. Typing narrows the list, the arrows move in it, Enter picks."""

    BINDINGS: ClassVar = [
        Binding("down", "move('down')", show=False, priority=True),
        Binding("up", "move('up')", show=False, priority=True),
        Binding("escape", "give_up", "Leave as it was", priority=True),
    ]

    def __init__(self, item: ReviewField, now: Value | None) -> None:
        super().__init__()
        self.item = item
        self.now = now
        self.choices = [(option["label"], option["value"]) for option in options(item)]
        if not item["required"]:
            self.choices.append((NOTHING, ""))

    def compose(self) -> ComposeResult:
        yield Input(placeholder="Type to narrow the list, Enter picks", compact=True)
        yield OptionList(compact=True)

    def on_mount(self) -> None:
        self.narrow("")
        # On what the field says now, so that Enter alone changes nothing.
        now = {True: "yes", False: "no"}.get(self.now, str(self.now)) if isinstance(self.now, bool) else self.now
        shown = [value for _, value in self.choices]
        if now in shown:
            self.query_one(OptionList).highlighted = shown.index(now)
        self.query_one(Input).focus()

    def narrow(self, text: str) -> None:
        listed = self.query_one(OptionList)
        listed.clear_options()
        listed.add_options([Option(Text(label), id=str(number)) for number, (label, _) in enumerate(self.choices) if text.casefold() in label.casefold()])
        listed.highlighted = 0 if listed.option_count else None

    @on(Input.Changed)
    def typed(self, event: Input.Changed) -> None:
        event.stop()
        if event.value or self.query_one(OptionList).option_count != len(self.choices):
            self.narrow(event.value)

    def action_move(self, way: str) -> None:
        listed = self.query_one(OptionList)
        listed.action_cursor_down() if way == "down" else listed.action_cursor_up()

    @on(Input.Submitted)
    @on(OptionList.OptionSelected)
    def take(self, event: Input.Submitted | OptionList.OptionSelected) -> None:
        event.stop()
        listed = self.query_one(OptionList)
        if listed.highlighted is None:
            return
        _, value = self.choices[int(listed.get_option_at_index(listed.highlighted).id or 0)]
        self.post_message(Done(parse(self.item, [value])))

    def action_give_up(self) -> None:
        self.post_message(Done(taken=False))


class PickSeveral(SelectionList[str]):
    """A field that holds several choices. Space ticks one, Enter keeps them."""

    BINDINGS: ClassVar = [Binding("enter", "take", "Keep these", priority=True), Binding("escape", "give_up", "Leave as it was", priority=True)]

    def __init__(self, item: ReviewField, now: Value | None) -> None:
        ticked = now if isinstance(now, list) else []
        super().__init__(*((Text(option["label"]), option["value"], option["value"] in ticked) for option in options(item)), compact=True)

    def on_mount(self) -> None:
        # The cursor is on the first choice from the start, so that space ticks what the person sees marked.
        self.highlighted = 0

    def action_take(self) -> None:
        self.post_message(Done(list(self.selected)))

    def action_give_up(self) -> None:
        self.post_message(Done(taken=False))


def editor(item: ReviewField, now: Value | None) -> Widget:
    """What the field is changed with, in its place."""
    if options(item):
        return PickSeveral(item, now) if several(item) else Pick(item, now)
    return Lines(item, now) if item["kind"] in LONG or "\n" in str(now or "") else Line(item, now)


class Field(Vertical, can_focus=True):
    """One line of the form. Enter changes it where it stands."""

    BINDINGS: ClassVar = [
        Binding("enter", "edit", "Change"),
        Binding("u", "use_draft", "Use the suggestion"),
        Binding("o", "open_link", "Open the link"),
        Binding("delete,backspace", "leave_out", "Leave out", key_display="del"),
        Binding("down", "move(1)", show=False),
        Binding("up", "move(-1)", show=False),
    ]

    class Changed(Message):
        """The person changed a field, already set in the sheet."""

    def __init__(self, sheet: Sheet, item: ReviewField) -> None:
        super().__init__()
        self.sheet = sheet
        self.item = item
        # What the API said is wrong with it.
        self.problem = ""

    def compose(self) -> ComposeResult:
        with Horizontal(classes="field"):
            yield Static(self.label(), classes="label")
            yield Static(classes="value")
        yield Static(classes="problem")
        yield Static(classes="under")

    def on_mount(self) -> None:
        self.show()

    def label(self) -> Text:
        return Text(self.item["label"].strip()).append(" *" if self.item["required"] and "*" not in self.item["label"] else "", style="dim")

    def show(self) -> None:
        item, sheet = self.item, self.sheet
        shown = sheet.words(item)
        waits = item in sheet.open_fields()
        changed = item["fieldId"] in sheet.edits
        value = Text(shown or ("needs your answer" if waits else "empty"), style="" if shown else f"bold {BROWN}" if waits else "dim italic")
        self.query_one(".value", Static).update(Text("● ", style="bold").append_text(value) if changed else value)
        under = Text()
        if item["draft"] and not changed:
            under.append(f"Your AI suggests: {words(item, item['draft']['value'])}").append(f"  ({item['draft']['basis']}) · u uses it", style="dim")
        for link in item["links"]:
            # What the person agrees to, with where it leads: the words are the company's.
            under.append("\n" if under else "").append(link["label"] or "Link").append(f"  {link['url']}", style=f"dim link {link['url']}")
        for name, text in ((".problem", Text(self.problem)), (".under", under)):
            said = self.query_one(name, Static)
            said.update(text)
            said.display = bool(text)

    def check_action(self, action: str, parameters: tuple[object, ...]) -> bool | None:
        item = self.item
        if action == "edit":
            return item["editable"]
        if action == "use_draft":
            return item["draft"] is not None and item["editable"]
        if action == "open_link":
            return bool(item["links"])
        return action != "leave_out" or item["removable"]

    def change(self, value: Value | None) -> None:
        self.sheet.set(self.item, value)
        self.changed()

    def changed(self) -> None:
        self.problem = ""
        self.show()
        self.post_message(self.Changed())

    def action_move(self, step: int) -> None:
        # Not out of a line being written: the arrows an editor has no use for end here.
        if not self.query(".editor"):
            self.screen.focus_next(Field) if step > 0 else self.screen.focus_previous(Field)

    def action_edit(self) -> None:
        if not self.query(".editor"):
            box = editor(self.item, self.sheet.value(self.item))
            box.add_class("editor")
            self.mount(box)
            box.focus()

    @on(Done)
    async def edited(self, event: Done) -> None:
        event.stop()
        await self.query(".editor").remove()
        self.focus()
        if event.taken:
            self.change(event.value)

    def action_use_draft(self) -> None:
        if self.item["draft"]:
            self.change(self.item["draft"]["value"])

    def action_open_link(self) -> None:
        links = self.item["links"]
        if len(links) == 1:
            open_link(links[0]["url"])
            return
        choices = [(link["url"], f"{link['label']}  {link['url']}") for link in links]
        self.app.push_screen(Choice("Which link?", "", choices, "Enter opens it · Esc goes back"), lambda url: open_link(url) if url else None)

    def action_leave_out(self) -> None:
        self.sheet.leave_out(self.item)
        self.changed()


class ReviewScreen(ModalScreen[str]):
    """One form to read, change and decide on. It ends with what was decided: "sent", "rejected", "gone" when there was nothing
    left to decide, "next" for another form, or "later"."""

    BINDINGS: ClassVar = [
        Binding("a", "send", "Send"),
        Binding("x", "reject", "Don't apply"),
        Binding("n", "end('next')", "Next one"),
        Binding("escape,q", "end('later')", "Later", key_display="esc"),
    ]

    def __init__(self, session: Session, application_id: str) -> None:
        super().__init__()
        self.session = session
        self.application_id = application_id
        self.sheet: Sheet | None = None
        self.saving = asyncio.Lock()
        # Whether a decision is on its way: a second press must not make a second one.
        self.deciding = False

    def compose(self) -> ComposeResult:
        yield Static("", id="about", markup=False)
        yield Static("Reading the form…", id="said", markup=False)
        yield VerticalScroll(id="form", can_focus=False)
        yield Footer()

    def on_mount(self) -> None:
        self.load()

    def say(self, line: str) -> None:
        self.query_one("#said", Static).update(line)

    # Reading the form.

    @work(exclusive=True, group="load")
    async def load(self, why: str = "") -> None:
        """The form as it is now, always read again: it may have changed since it was last on a screen."""
        before = self.sheet
        try:
            sheet = await self.session.sheet(self.application_id)
        except Exception as error:  # noqa: BLE001  Said on the screen, which Escape leaves.
            await self.failed(error)
            return
        if before:
            sheet.keep_from(before)
        self.sheet = sheet
        await self.lay_out()
        self.say(" ".join(part for part in (why, self.standing()) if part))

    async def lay_out(self) -> None:
        sheet = self.sheet
        assert sheet is not None
        about = Text(f"{sheet.title} · {sheet.company}", style="bold")
        if with_it := sheet.sent_with_it:
            resume = f"{with_it['resumeFileName']} (made for this job)" if with_it["tailored"] else with_it["resumeFileName"]
            about.append("\nGoes with it: " + " · ".join(part for part in (with_it["name"], with_it["email"], with_it["phone"], with_it["place"], resume) if part), style="not bold")
        self.query_one("#about", Static).update(about)
        form = self.query_one("#form", VerticalScroll)
        await form.remove_children()
        first = sheet.open_fields()
        parts: list[Widget] = [Static(DRAFTS, classes="hint", markup=False)] if sheet.review_id else []
        section: str | None = None
        for item in [*first, *(item for item in sheet.fields if item not in first)]:
            heading = NEEDED if item in first else item["section"] or "The form"
            if heading != section:
                section = heading
                parts.append(Static(Text(heading), classes="section"))
            parts.append(Field(sheet, item))
        await form.mount_all(parts)
        if fields := self.query(Field):
            fields.first().focus()

    def standing(self) -> str:
        """What is left to do, in a line."""
        sheet = self.sheet
        if sheet is None:
            return ""
        left = len(sheet.open_fields())
        until = f" It waits for you until {day(sheet.expires_at)}." if sheet.expires_at else ""
        if left:
            return f"{left} answer{'' if left == 1 else 's'} needed before it can go.{until}"
        return f"Read it, change what is not right, then press a to send it.{until}"

    async def failed(self, error: Exception) -> None:
        if isinstance(error, ApiError) and error.code in ("not_waiting", "application_not_found"):
            self.notify("This one no longer waits for you. Press s to see how it went.")
            self.end("gone")
        else:
            self.say(errors.explained(error))

    # Changing it.

    @on(Field.Changed)
    def changed(self) -> None:
        self.say(self.standing())
        if self.sheet and self.sheet.review_id:
            # The app's worker, not the screen's: a change made just before Escape is saved all the same.
            self.app.run_worker(self.save(), group="draft")

    async def save(self) -> None:
        """The changes so far, kept by the API for the next time the form is opened, here or elsewhere. One save at a time, each
        with all of them, so the last one always holds the newest."""
        sheet = self.sheet
        assert sheet is not None
        async with self.saving:
            try:
                await self.session.api.save_review(self.application_id, sheet.review_id, sheet.as_edits())
            except ApiError as error:
                if not self.is_current:
                    return
                if error.code == "form_changed":
                    self.load("The company's form has changed. Your answers to the questions that are the same were kept.")
                else:
                    self.say(f"Your change is on this screen but not saved: {error.message}")

    # Deciding.

    def action_send(self) -> None:
        self.decide(self.send)

    def action_reject(self) -> None:
        if self.sheet and not self.sheet.review_id:
            self.say("These are questions only: leave them unanswered, and this application is not sent.")
        else:
            self.decide(self.reject)

    def decide(self, how: Callable[[Sheet], Awaitable[None]]) -> None:
        # Not a worker that takes the place of the one before: that one may be waiting to hear whether the application went.
        if self.sheet and not self.deciding:
            self.deciding = True
            self.run_worker(self._decide(how, self.sheet))

    async def _decide(self, how: Callable[[Sheet], Awaitable[None]], sheet: Sheet) -> None:
        try:
            await how(sheet)
        except Exception as error:  # noqa: BLE001  Said on the screen; what a refusal needs is done below.
            await self.refused(error)
        finally:
            self.deciding = False

    async def send(self, sheet: Sheet) -> None:
        left = sheet.open_fields()
        if left:
            self.point_at({item["fieldId"]: "" for item in left})
            self.say(self.standing())
            return
        changed = f"With {len(sheet.edits)} answer{'' if len(sheet.edits) == 1 else 's'} of yours. " if sheet.edits else ""
        if not await self.app.push_screen_wait(Confirm(f"Send this application to {sheet.company}?", f"{changed}Enter sends it in your name · Esc goes back")):
            return
        self.say("Sending…")
        if sheet.review_id:
            await self.session.approve(self.application_id, sheet.review_id, sheet.as_edits())
        else:
            await self.session.answer(self.application_id, sheet.as_edits())
        self.end("sent")

    async def reject(self, sheet: Sheet) -> None:
        if not await self.app.push_screen_wait(Confirm(f"Not apply to {sheet.company}?", "Nothing is sent, and it does not use one of your applications · Enter drops it · Esc goes back")):
            return
        await self.session.reject(self.application_id, sheet.review_id)
        self.end("rejected")

    async def refused(self, error: Exception) -> None:
        if isinstance(error, ApiError) and error.code == "form_changed":
            self.load("Nothing was sent: the company's form has changed. Your answers to the questions that are the same were kept. Read it again.")
        elif isinstance(error, ApiError) and error.code in ("fix_answers", "invalid_answer"):
            problems = error.extra.get("problems") or [{"fieldId": error.extra.get("questionId", ""), "message": error.message}]
            self.point_at({problem["fieldId"]: problem["message"] for problem in problems})
            self.say(f"Nothing was sent. {error.message}")
        else:
            await self.failed(error)

    def point_at(self, problems: dict[str, str]) -> None:
        """Marks the fields that need work and goes to the first."""
        marked = [field for field in self.query(Field) if field.item["fieldId"] in problems]
        for field in marked:
            field.problem = problems[field.item["fieldId"]]
            field.show()
        if marked:
            marked[0].focus()

    def action_end(self, how: str) -> None:
        self.end(how)

    def end(self, how: str) -> None:
        if self.is_current:
            self.dismiss(how)
