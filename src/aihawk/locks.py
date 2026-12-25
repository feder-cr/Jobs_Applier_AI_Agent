"""A lock between the runs of AIHawk on this computer: what one must do alone, the others wait for or leave."""

from __future__ import annotations

import os
import sys
import time
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path

if sys.platform == "win32":
    import msvcrt

    def _take(file: int) -> None:
        msvcrt.locking(file, msvcrt.LK_NBLCK, 1)
else:
    import fcntl

    def _take(file: int) -> None:
        fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)


class Busy(Exception):
    """Another run of AIHawk has the lock."""


@contextmanager
def locked(path: Path, patience: float = 60.0) -> Iterator[None]:
    """Has the lock while the block runs, or raises Busy when another run has it for longer than `patience` seconds. It is the system's
    lock on a file, not the file: a run that is killed never leaves it behind."""
    path.parent.mkdir(parents=True, exist_ok=True)
    file = os.open(path, os.O_RDWR | os.O_CREAT, 0o600)
    try:
        until = time.monotonic() + patience
        while True:
            try:
                _take(file)
                break
            except OSError:
                if time.monotonic() >= until:
                    raise Busy(path.name) from None
                time.sleep(0.05)
        yield
    finally:
        os.close(file)
