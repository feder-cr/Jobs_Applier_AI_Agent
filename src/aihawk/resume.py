"""The resume: found however its path is written, checked before it is sent, and read for its text."""

from __future__ import annotations

import io
import os
import re
import shlex
import sys
import unicodedata
from collections.abc import Iterator
from pathlib import Path
from urllib.parse import urlsplit
from urllib.request import url2pathname

from pypdf import PdfReader

from aihawk.api import MAX_RESUME_BYTES

# The endings a resume is looked for under when its name is given without one: a Word file is found too, to say what to do with it.
RESUME_SUFFIXES = (".pdf", ".docx", ".doc", ".txt", ".md")
# A constant, so that a test can read an answer as another system would.
PLATFORM = sys.platform


class ResumeError(Exception):
    """A resume that cannot be used, with why and what to do."""


class ResumeNotFound(ResumeError):
    """There is no file at the path given."""


class ResumeNotPdf(ResumeError):
    """The file is a Word file, a text or something else."""


class ResumeTooLarge(ResumeError):
    """The file is larger than the API takes."""


def _unquoted(text: str) -> str:
    quoted = len(text) > 1 and text[0] == text[-1] and text[0] in "\"'"
    return text[1:-1].strip() if quoted else text


def _readings(answer: str) -> Iterator[str]:
    """What an answer may mean, the most literal first."""
    yield answer.strip()
    # Without the characters nobody sees, such as the one Windows puts before a path copied from a file's Properties.
    seen = "".join(char for char in answer if unicodedata.category(char) != "Cf").strip()
    # "& " is PowerShell's call operator, which VS Code's terminal writes before a dropped file.
    for written in (seen, seen.removeprefix("& ").strip()):
        bare = _unquoted(written)
        yield bare
        yield bare.replace("\xa0", " ")
        if written.startswith("'"):
            # PowerShell writes a quote inside single quotes twice.
            yield bare.replace("''", "'")
        if bare.startswith("file://"):
            # The computer an address names is a shared folder's on Windows. Elsewhere it is this computer, by its own name.
            address = urlsplit(bare)
            shared = PLATFORM == "win32" and address.netloc not in ("", "localhost")
            yield url2pathname(f"//{address.netloc}{address.path}" if shared else address.path)
    # On Windows the backslash separates folders; elsewhere a terminal writes it before a space or a bracket.
    if PLATFORM != "win32":
        try:
            words = shlex.split(seen)
        except ValueError:
            words = []
        if len(words) == 1:
            yield words[0]
    # A quote with no partner, as a path copied in part has.
    yield seen.strip("\"' ")


def resume_file(answer: str) -> Path:
    """The file an answer names, written as a terminal writes a dropped file or as a file manager shows it."""
    # os.path, which answers False where Path raises: a name too long, a user nobody has.
    paths = [Path(os.path.expanduser(reading)) for reading in _readings(answer) if reading]
    for path in paths:
        if os.path.isfile(path):
            return path
    # Windows and macOS hide a file's ending, so people type the name without it.
    for path in paths:
        try:
            alike = sorted(
                file for file in path.parent.iterdir()
                if file.stem.casefold() == path.name.casefold() and file.suffix.lower() in RESUME_SUFFIXES and file.is_file()
            )
        except OSError:
            continue
        if len(alike) == 1:
            return alike[0]
        if alike:
            names = ", ".join(file.name for file in alike)
            raise ResumeNotFound(f"There are several files with that name: {names}. Add the ending, such as .pdf.")
    if any(os.path.isdir(path) for path in paths):
        raise ResumeNotFound("That is a folder. Add the file's name, or drag the file itself into this window.")
    raise ResumeNotFound("There is no file at that path. Drag the file into this window: its path is written for you.")


def read_pdf(path: Path) -> bytes:
    """The file's bytes, when it is a PDF of a size the API takes. Whether it has text to read is for the API to say."""
    try:
        # One byte past the limit is enough to know, whatever the file is.
        with path.open("rb") as file:
            data = file.read(MAX_RESUME_BYTES + 1)
    except OSError as error:
        raise ResumeNotFound(f"{path.name} could not be opened. Is it open in another program?") from error
    # A PDF may have a few bytes before its first line.
    if b"%PDF-" not in data[:1024]:
        raise ResumeNotPdf(f"{path.name} is not a PDF, and companies' forms ask for one. Save it as PDF in the program you wrote it with, and give that file.")
    if len(data) > MAX_RESUME_BYTES:
        raise ResumeTooLarge(f"{path.name} is over 4 MB. Save a smaller PDF: pictures are what makes it large.")
    return data


def pdf_text(data: bytes) -> str:
    """What the PDF says, for the scores; empty when it cannot be read here."""
    try:
        text = "\n".join(page.extract_text() or "" for page in PdfReader(io.BytesIO(data)).pages)
    except Exception:  # noqa: BLE001  pypdf raises whatever a damaged file makes it: there are no scores then, and the rest works.
        return ""
    return re.sub(r"\n\s*\n+", "\n\n", text).strip()
