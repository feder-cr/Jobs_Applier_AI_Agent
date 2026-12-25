"""The resume: found however its path is written, and checked before it is sent."""

from __future__ import annotations

import io
import sys
from pathlib import Path
from typing import Any

import pytest
from pypdf import PdfWriter

from aihawk import resume as resume_module
from aihawk.api import MAX_RESUME_BYTES
from aihawk.resume import ResumeNotFound, ResumeNotPdf, ResumeTooLarge, pdf_text, read_pdf, resume_file
from fake_api import PDF

NO_FILE = "There is no file at that path. Drag the file into this window: its path is written for you."


@pytest.mark.parametrize(("name", "written"), [
    pytest.param("My CV.pdf", lambda file: f"  '{file}' ", id="quoted"),
    pytest.param("My CV.pdf", lambda file: f"{file} ", id="a-space-at-the-end"),
    pytest.param("My CV.pdf", lambda file: f'"{file}', id="a-quote-with-no-partner"),
    pytest.param("My CV.pdf", lambda file: f"\u202a{file}", id="invisible-mark-from-properties"),
    pytest.param("My CV.pdf", lambda file: str(file).replace("My CV", "My\xa0CV"), id="no-break-space-typed"),
    pytest.param("My\xa0CV.pdf", str, id="no-break-space-in-the-name"),
    pytest.param("My CV.pdf", lambda file: f"& '{file}'", id="powershell-call"),
    pytest.param("Ada's CV.pdf", lambda file: "& '" + str(file).replace("'", "''") + "'", id="powershell-doubled-quote"),
    pytest.param("My CV.pdf", lambda file: file.as_uri(), id="file-address"),
    pytest.param("My CV.pdf", lambda file: "~/My CV.pdf", id="home"),
    pytest.param("My CV.pdf", lambda file: str(file.with_suffix("")), id="ending-hidden"),
    pytest.param("My CV.pdf", lambda file: str(file.with_name("my cv")), id="ending-hidden-other-case"),
])
def test_a_resume_is_found_however_its_path_is_written(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, name: str, written: Any) -> None:
    monkeypatch.setenv("HOME", str(tmp_path))
    monkeypatch.setenv("USERPROFILE", str(tmp_path))
    file = tmp_path / name
    file.write_bytes(PDF)
    found = resume_file(written(file))
    # Its ending too: Windows finds a file with a space after its name, and ".pdf " would be read as plain text.
    assert found == file and found.suffix == file.suffix


@pytest.mark.parametrize(("name", "written"), [
    pytest.param("My Resume (1).pdf", r"My\ Resume\ \(1\).pdf", id="backslashes"),
    pytest.param("Ada's CV.pdf", r"'Ada'\''s CV.pdf'", id="quote-inside-quotes"),
])
def test_a_shells_escapes_are_undone_off_windows(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, name: str, written: str) -> None:
    monkeypatch.setattr(resume_module, "PLATFORM", "darwin")
    # Relative, so that no separator of this computer's own is taken for an escape.
    monkeypatch.chdir(tmp_path)
    Path(name).write_bytes(PDF)
    assert resume_file(written) == Path(name)


def test_a_file_address_that_names_this_computer_is_read_off_windows(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Python 3.14 refuses a computer's name in a file address on macOS and Linux, and some file managers write it.
    monkeypatch.setattr(resume_module, "PLATFORM", "linux")
    asked: list[str] = []
    file = tmp_path / "My CV.pdf"
    file.write_bytes(PDF)
    monkeypatch.setattr(resume_module, "url2pathname", lambda path: asked.append(path) or str(file))
    assert resume_file("file://adas-laptop/home/ada/My%20CV.pdf") == file
    assert set(asked) == {"/home/ada/My%20CV.pdf"}


def test_on_windows_a_backslash_is_never_an_escape(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(resume_module, "PLATFORM", "win32")
    monkeypatch.chdir(tmp_path)
    Path("My CV.pdf").write_bytes(PDF)
    with pytest.raises(ResumeNotFound):
        resume_file(r"My\ CV.pdf")


@pytest.mark.skipif(sys.platform == "win32", reason="a name cannot hold a backslash on Windows")
def test_the_file_as_written_wins_over_any_other_reading(tmp_path: Path) -> None:
    for name in (r"My\ CV.pdf", "My CV.pdf"):
        (tmp_path / name).write_bytes(PDF)
    assert resume_file(str(tmp_path / r"My\ CV.pdf")) == tmp_path / r"My\ CV.pdf"


def test_a_folder_given_for_a_resume_is_said_to_be_one(tmp_path: Path) -> None:
    with pytest.raises(ResumeNotFound, match="^That is a folder"):
        resume_file(str(tmp_path))


def test_two_files_of_one_name_are_not_guessed_between(tmp_path: Path) -> None:
    for name in ("cv.pdf", "cv.docx", "cv.png"):
        (tmp_path / name).write_bytes(b"x")
    with pytest.raises(ResumeNotFound, match=r"several files with that name: cv\.docx, cv\.pdf\. Add the ending"):
        resume_file(str(tmp_path / "cv"))


@pytest.mark.parametrize("answer", ["nothing.pdf", "x" * 5000, "~nobody-at-all/cv.pdf", "Ada's"])
def test_an_answer_that_names_no_file_says_what_to_do(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, answer: str) -> None:
    monkeypatch.chdir(tmp_path)
    with pytest.raises(ResumeNotFound) as caught:
        resume_file(answer)
    assert str(caught.value) == NO_FILE


@pytest.mark.parametrize("name", ["cv.docx", "cv.txt", "cv.pdf"])
def test_a_file_that_is_not_a_pdf_is_not_sent_and_the_words_say_what_to_do(tmp_path: Path, name: str) -> None:
    # What it is, not how it is called: a Word file with its ending changed is still one.
    path = tmp_path / name
    path.write_bytes(b"PK\x03\x04 a Word file")
    with pytest.raises(ResumeNotPdf, match=f"{name} is not a PDF.*Save it as PDF"):
        read_pdf(path)


def test_a_pdf_is_read_whole_also_one_with_something_before_its_first_line(tmp_path: Path) -> None:
    path = tmp_path / "cv.pdf"
    path.write_bytes(b"\n\n" + PDF)
    assert read_pdf(path) == b"\n\n" + PDF


def test_a_pdf_over_4_mb_is_not_sent(tmp_path: Path) -> None:
    path = tmp_path / "cv.pdf"
    path.write_bytes(PDF.ljust(MAX_RESUME_BYTES, b" "))
    assert len(read_pdf(path)) == MAX_RESUME_BYTES
    path.write_bytes(PDF.ljust(MAX_RESUME_BYTES + 1, b" "))
    with pytest.raises(ResumeTooLarge, match="over 4 MB"):
        read_pdf(path)


def test_a_file_that_cannot_be_opened_says_so(tmp_path: Path) -> None:
    with pytest.raises(ResumeNotFound, match="could not be opened"):
        read_pdf(tmp_path)


def test_a_pdf_with_no_text_or_a_damaged_one_has_no_words_and_stops_nothing() -> None:
    writer = PdfWriter()
    writer.add_blank_page(100, 100)
    page = io.BytesIO()
    writer.write(page)
    assert pdf_text(page.getvalue()) == "" and pdf_text(b"%PDF-1.4 damaged") == ""
