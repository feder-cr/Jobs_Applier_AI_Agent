"""What one run of AIHawk does alone, another waits for, and a lock never outlives its run."""

from __future__ import annotations

import os
import subprocess
import sys
import time
from pathlib import Path

import pytest

from aihawk.locks import Busy, locked

HOLDER = "import sys, time, pathlib; from aihawk.locks import locked\nwith locked(pathlib.Path(sys.argv[1])): print('has it', flush=True); time.sleep(60)"


def test_another_run_does_not_get_the_lock_and_gets_it_when_the_first_is_killed(tmp_path: Path) -> None:
    path = tmp_path / "data" / "a.lock"
    other = subprocess.Popen([sys.executable, "-c", HOLDER, str(path)], stdout=subprocess.PIPE, env={**os.environ, "PYTHONPATH": os.pathsep.join(sys.path)})
    try:
        assert other.stdout is not None and b"has it" in other.stdout.readline()
        started = time.monotonic()
        with pytest.raises(Busy), locked(path, patience=0.2):
            pass
        assert time.monotonic() - started >= 0.2
        other.kill()
        with locked(path, patience=5):
            pass
    finally:
        other.kill()
        other.wait()


def test_the_lock_is_free_again_after_an_error(tmp_path: Path) -> None:
    with pytest.raises(ZeroDivisionError), locked(tmp_path / "a.lock"):
        _ = 1 / 0
    with locked(tmp_path / "a.lock", patience=0):
        pass
