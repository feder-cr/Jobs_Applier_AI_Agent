"""A program run in a real terminal of its own: what it prints is read, and what a person types is typed, Ctrl+C too. Not on Windows."""

from __future__ import annotations

import os
import select
import subprocess
import sys
import time
from pathlib import Path
from typing import Self

CTRL_C = "\x03"
# The terminal becomes the program's own: Ctrl+C reaches it, and /dev/tty is this one.
AT_IT = "import fcntl, os, sys, termios; fcntl.ioctl(0, termios.TIOCSCTTY, 0); os.execvp(sys.argv[1], sys.argv[1:])"


class Terminal:
    def __init__(self, *command: str, folder: Path, **env: str) -> None:
        import pty

        self._screen, theirs = pty.openpty()
        self.said, self._closed = "", False
        self._program = subprocess.Popen(
            [sys.executable, "-c", AT_IT, *command], stdin=theirs, stdout=theirs, stderr=theirs, cwd=folder, start_new_session=True,
            env={"PATH": os.environ["PATH"], "HOME": str(folder), "TERM": "xterm", **env},
        )  # fmt: skip
        os.close(theirs)

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *_: object) -> None:
        self._program.kill()
        self._program.wait()
        if not self._closed:
            os.close(self._screen)

    def _read(self) -> None:
        if select.select([self._screen], [], [], 0.05)[0]:
            try:
                self.said += os.read(self._screen, 4096).decode("utf-8", "replace").replace("\r\n", "\n")
            except OSError:
                # Linux ends a terminal that nobody holds any more with an error.
                time.sleep(0.05)

    def sees(self, words: str) -> None:
        until = time.monotonic() + 20
        while words not in self.said:
            assert time.monotonic() < until, f"waited for {words!r}, on the screen: {self.said}"
            self._read()

    def types(self, text: str) -> None:
        # No person is quicker: a Ctrl+C in the instant before Python listens to the keyboard is lost in any program.
        time.sleep(0.5)
        os.write(self._screen, text.encode())

    def closes_the_window(self) -> int:
        """The window is closed while the program runs: the system tells it so, and it ends with this code."""
        os.close(self._screen)
        self._closed = True
        return self._program.wait(10)

    def ends(self) -> int:
        """The code it ended with. A program that goes on for ten more seconds did not end."""
        until = time.monotonic() + 10
        while (code := self._program.poll()) is None:
            assert time.monotonic() < until, f"it goes on, on the screen: {self.said}"
            self._read()
        self._read()
        return code
