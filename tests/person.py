"""A person at the app: presses keys, waits for what they wait for, and reads what is on the screen."""

from __future__ import annotations

import asyncio
import re
from collections.abc import AsyncIterator, Callable
from contextlib import asynccontextmanager
from pathlib import Path
from typing import Any

from textual.pilot import Pilot
from textual.widgets import DataTable, Input, Static, TextArea

from aihawk.screens import Said, YesNo
from aihawk.tui import AIHawk


class Person:
    def __init__(self, app: AIHawk, pilot: Pilot[None]) -> None:
        self.app = app
        self.pilot = pilot

    async def press(self, *keys: str) -> None:
        for key in keys:
            await self.pilot.press(key)
            await self.pilot.pause()

    async def type(self, text: str) -> None:
        """Writes in the line that has the cursor, as a paste does: key by key takes a test seconds."""
        line = self.app.focused
        assert isinstance(line, Input), line
        line.value = text
        await self.pilot.pause()

    async def until(self, check: Callable[[], Any], what: str = "") -> None:
        """Waits until something is so, which is how a person waits: not for a number of seconds."""
        for _ in range(400):
            if self.app.is_running and check():
                await self.pilot.pause()
                return
            await asyncio.sleep(0.01)
        raise AssertionError(f"waited for {what or 'it'}; on the screen: {self.app.screen} {self.reads()}\nlog: {self.log()}")

    async def sees(self, text: str) -> None:
        await self.until(lambda: text in self.reads() or text in self.log(), repr(text))

    async def on(self, screen: type) -> Any:
        """Waits for a screen, and gives it."""
        await self.until(lambda: isinstance(self.app.screen, screen), screen.__name__)
        return self.app.screen

    def reads(self) -> str:
        """All that the screen on top says, in one line."""
        said = []
        for widget in self.app.screen.query("*"):
            if not widget.display or any(not parent.display for parent in widget.ancestors if hasattr(parent, "display")):
                continue
            if isinstance(widget, DataTable):
                said += [" ".join(str(cell) for cell in widget.get_row_at(row)) for row in range(widget.row_count)]
            elif isinstance(widget, Input):
                said.append("•" * len(widget.value) if widget.password else widget.value or widget.placeholder)
            elif isinstance(widget, TextArea):
                said.append(widget.text)
            elif isinstance(widget, Static | YesNo):
                said.append(str(widget.render()))
        return " ".join(" ".join(said).split())

    def drawn(self) -> list[str]:
        """The lines as the terminal shows them."""
        return ["".join(segment.text for segment in strip).rstrip() for strip in self.app.screen._compositor.render_strips()]

    def dialog(self) -> str:
        """What can be seen of the dialog, in one line, without its frame and its scrollbar."""
        inside = [line.split("│")[1] for line in self.drawn() if line.count("│") >= 2]
        return " ".join(re.sub("[▀▁▂▃▄▅▆▇█▉▊]", " ", " ".join(inside)).split())

    def footer(self) -> str:
        return self.drawn()[-1].strip()

    async def foot(self, *shows: str, hides: str = "", ends: str = "") -> None:
        """Waits for what the footer says. It is drawn a moment after the rest, and is empty while it is drawn again."""

        def so() -> bool:
            footer = self.footer()
            return bool(footer) and all(key in footer for key in shows) and not (hides and hides in footer) and footer.endswith(ends)

        await self.until(so, f"a footer with {shows}, without {hides!r}, that ends with {ends!r}")

    def log(self) -> str:
        return "\n".join(self.app.screen_stack[0].query_one(Said).said)

    def rows(self) -> list[list[str]]:
        """The jobs' table."""
        table = self.app.screen_stack[0].query_one("#jobs", DataTable)
        return [[str(cell) for cell in table.get_row_at(row)] for row in range(table.row_count)]

    def heading(self) -> str:
        top = self.app.screen_stack[0]
        return f"{top.query_one('#heading', Static).render()} | {top.query_one('#count', Static).render()}"


@asynccontextmanager
async def at_the_app(home: Path, resume: Path | None = None, size: tuple[int, int] = (110, 32)) -> AsyncIterator[Person]:
    app = AIHawk(home, resume)
    async with app.run_test(size=size) as pilot:
        yield Person(app, pilot)
