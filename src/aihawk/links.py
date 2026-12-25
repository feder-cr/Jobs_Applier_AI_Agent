"""Opening an address in the person's own browser, and a folder in their files."""

from __future__ import annotations

import os
import sys
import webbrowser
from pathlib import Path
from urllib.parse import urlsplit


def open_link(url: str) -> bool:
    """Whether a browser was opened on it. Over SSH, or on a Linux with no desktop, there is none for the person to see, and Python
    would start a browser made of text over AIHawk's own screen: whoever calls this shows the address too. An address that is not
    the web's is not opened, since some of them come from postings and forms."""
    return urlsplit(url).scheme in ("https", "http") and _at_a_desktop() and webbrowser.open(url)


def open_folder(path: Path) -> bool:
    """Whether a folder of this computer was opened, for the person to see its files."""
    return _at_a_desktop() and webbrowser.open(path.as_uri())


def _at_a_desktop() -> bool:
    desktop = not sys.platform.startswith("linux") or os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")
    return bool(desktop) and not os.environ.get("SSH_CONNECTION")
