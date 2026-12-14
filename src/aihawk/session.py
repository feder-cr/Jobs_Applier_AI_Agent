"""One person's search, with no screen in it: find, rank, apply. The terminal interface drives this; tests drive it too."""

from __future__ import annotations

import asyncio
import shutil
import subprocess
import sys
import time
from collections.abc import Awaitable, Callable
from dataclasses import replace
from pathlib import Path
from typing import Any

from openai import AsyncOpenAI

from aihawk import diagnostics, errors
from aihawk.apply import MAILBOXES, NOTE, BrowserDidNotOpen, Outcome, apply_to_job, signed_in, site_of
from aihawk.apply import sign_in as sign_in_browser
from aihawk.config import DEFAULT_BASE_URL, DEFAULT_SCORING_BATCH_SIZE, KEY_ENV, Config, ConfigError, load_config
from aihawk.database import DiscoveryStats, load_manifest, search_with_stats
from aihawk.library import Library
from aihawk.liveness import posting_is_closed
from aihawk.llm import ACCOUNT_CAUSES, SPEND, Mark, cause, make_client, no_credit, not_answering, refused
from aihawk.plugins import Plugin, always_plugins, load_plugins, plugin_for
from aihawk.profile import CV_NAME_FILE, ensure_account_password, import_answers_file, install_resume, save_setting
from aihawk.rate_limit import LIMITER
from aihawk.readiness import INSTRUCTIONS, browser_blockers
from aihawk.scoring import NOT_JUDGED, NotAnswering, fits, local_pre_filter_reason, question, score
from aihawk.store import MAIL_PROVIDER, SENT_WORDS, SUBMITTED, Store, Stored, write_applied
from aihawk.telemetry import Telemetry, vendor_of

# Score the next WIDE postings per round in configurable batches (default 10) to stay within Gemini free-tier limits.
WIDE = 50

Log = Callable[[str], None]


# What a posting that is clearly closed ends with, said before any browser is opened for it. Its reason is the one a browser that
# finds the page closed gives, so a closed posting has one name however it was found out.
CLOSED_WORDS = "This posting is closed: it was not opened."

# Gemini does not expose a paid wallet balance endpoint on the free tier.
BALANCE_PATH = ""

class Session:
    def __init__(self, workspace: Path) -> None:
        self.workspace = workspace
        self.config = load_config(workspace)
        self.plugins: tuple[Plugin, ...] = load_plugins(workspace)
        self.store = Store(self.config.store_file)
        self.telemetry = Telemetry(self.config.data_dir)
        import_answers_file(self.config, self.store)
        ensure_account_password(self.store)
        self._client: AsyncOpenAI | None = None
        # The job database on this computer, which a search reads and the chunks still coming add to.
        self.library = Library(self.config.data_dir / "library")
        self.library.days = self.config.max_age_days
        errors.use(self.config.data_dir, self.config.api_key() or "")
        diagnostics.configure(self.workspace, self.config.api_key() or "")
        # How many jobs the whole database holds, once its manifest has been read.
        self.database_jobs = 0
        self.discovery_stats = DiscoveryStats()
        self.rejected_seniority = 0
        self.rejected_experience = 0
        # The browser's engine coming down in the background, while the person looks at the jobs.
        self.engine: subprocess.Popen[bytes] | None = None
        # How many browsers of this session are open or being opened (applications, a mailbox sign-in): while there is one, the
        # engine is not brought in the background. See bring_engine.
        self.browsers = 0

    def close(self) -> None:
        # The downloads are AIHawk's: they do not go on when AIHawk is closed.
        self.library.stopping.set()
        if self.engine is not None and self.engine.poll() is None:
            self.engine.terminate()
        self.store.close()

    @staticmethod
    def engine_here() -> bool:
        """Whether the browser's engine is on this computer. True when that cannot be told: nothing is then brought."""
        try:
            from invisible_core.download import engine_status

            return bool(engine_status()[0])
        except Exception:  # noqa: BLE001  The engine's own package says; if it cannot, the first application finds out.
            return True

    def bring_engine(self) -> None:
        """Starts bringing the browser's engine here, about 270 MB, silently and once, so that the first application does not wait
        for it. It is the engine's own `fetch`, in a process of its own that ends with AIHawk; a failure is no one's concern:
        the application that needs the engine asks for it again.

        Never while a browser is open or being opened: its server downloads the engine itself when it is not here, and a second
        download of the same engine ends by clearing the folder the first one is starting the browser from (the core removes the
        engine's folder and moves its own copy in, and on Windows it deletes what is not in use). The jobs finishing in the middle
        of the first application is how that happened on 2026-11-12. The application downloads it, so nothing is lost."""
        if self.engine is not None or self.browsers or browser_blockers() or self.engine_here():
            return
        flags = subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
        try:
            self.engine = subprocess.Popen(
                [sys.executable, "-m", "invisible_playwright", "fetch"],
                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=flags,
            )
        except OSError:
            self.engine = None

    async def engine_coming(self, note: Callable[[str], None] | None) -> None:
        """Waits for the engine that is being brought here, saying so: an application that opened the browser now would start a
        second download of the same engine."""
        if self.engine is None or self.engine.poll() is not None:
            return
        while self.engine.poll() is None:
            if note:
                note("Getting the browser, only the first time: about 270 MB…")
            await asyncio.sleep(2)
        if note:
            note("")

    @property
    def client(self) -> AsyncOpenAI:
        if self._client is None:
            self._client = make_client(self.config)
        return self._client

    def needs_key(self) -> bool:
        return not self.config.api_key()

    def save_key(self, key: str) -> None:
        self.config.save_key(key)
        errors.use(self.config.data_dir, key)
        diagnostics.register_secrets(key)
        self._client = None

    def refuse_key(self) -> str:
        """The key is wrong, as `wrong_key` says. One typed in is forgotten, so the next question asks for another; one from the environment is named."""
        self._client = None
        if self.config.key_from_environment():
            return f"The AI service refused the key in the {KEY_ENV} variable. Set a valid one there, then start AIHawk again."
        self.config.key_file.unlink(missing_ok=True)
        return "The AI service refused the key, so AIHawk forgot it. Paste a new one."

    def key_client(self, key: str) -> AsyncOpenAI:
        """A client for a key not yet kept, to try it: no retries, and no waiting long on a service that does not answer."""
        return AsyncOpenAI(base_url=DEFAULT_BASE_URL, api_key=key, max_retries=0, timeout=15.0)

    async def key_accepted(self, key: str) -> bool:
        """Whether the service takes this key: its list of models answers a key it does not know with 401 and nothing else is
        asked. A service that cannot be reached does not say no, so the key is kept: the check never blocks."""
        try:
            await self.key_client(key).get("/models", cast_to=dict)
        except Exception as error:  # noqa: BLE001  Only a refusal is an answer; anything else leaves the key to be tried for real.
            return not refused(error)
        return True

    async def wrong_key(self, error: BaseException) -> bool:
        """Whether a call's refusal (401) means the key is wrong: only when the model list refuses the same key too. A key the
        list takes and a call still refuses is an account problem, and asking for the key again would change nothing."""
        return refused(error) and not await self.key_accepted(self.config.api_key() or "")

    async def credit_left(self, key: str) -> float | None:
        """Gemini free tier has no wallet balance endpoint; returns None."""
        return None

    async def has_no_credit(self, key: str) -> bool:
        """Gemini free tier does not require pre-paid credit."""
        return False

    def needs_resume(self) -> bool:
        return not self.config.cv.is_file() or not self.config.filters.include

    async def load_resume(self, path: Path) -> None:
        await install_resume(self.client, self.config, path, self.store)
        self.config = load_config(self.workspace)

    def change_setting(self, name: str, value: str) -> None:
        save_setting(self.config, name, value)
        self.config = load_config(self.workspace)

    def mail(self) -> tuple[str, str]:
        """The address the person applies with, and its mailbox: gmail, outlook, later (left for later) or empty (never asked)."""
        return self.store.answers().get("email", ""), self.store.state(MAIL_PROVIDER)

    def set_mail(self, email: str, provider: str) -> None:
        if email:
            self.store.set_answer("email", email)
        self.store.set_state(MAIL_PROVIDER, provider)

    async def sign_in_mail(self, provider: str, wait: Callable[[], Awaitable[None]]) -> bool:
        """The mailbox open in the browser for the person to sign in, until `wait` returns; whether the inbox was reached."""
        url, _ = MAILBOXES[provider]
        self.browsers += 1
        try:
            await self.engine_coming(NOTE.get())
            where = await sign_in_browser(self.config.browser_profile, self.config.data_dir / "browser", wait, url)
        finally:
            self.browsers -= 1
        return signed_in(provider, where)

    async def sync(self, progress: Callable[[int, int], None], arrived: Callable[[], None], on_bytes: Callable[[int, int], None] = lambda done, total: None) -> None:
        """The job database on this computer brought to the newest build: what is new since the last time, then the chunks
        still missing, one by one. `arrived` is told after each that changes what a search finds, `progress` how many chunks
        are here of how many. Both are told on the loop, which alone touches the screen."""
        loop = asyncio.get_running_loop()
        # The days of this search, which may have changed in the settings since the last time.
        self.library.days = self.config.max_age_days
        manifest = await asyncio.to_thread(load_manifest, self.config.database)
        self.database_jobs = int(manifest.get("rows_out") or 0)
        # The index and the description files read in place, before 2026-11-09: nothing reads them any more.
        await asyncio.to_thread(shutil.rmtree, self.config.data_dir / "index", True)
        await asyncio.to_thread(
            self.library.sync, manifest, self.config.database,
            lambda done, size: loop.call_soon_threadsafe(progress, done, size), lambda: loop.call_soon_threadsafe(arrived),
            lambda done, total: loop.call_soon_threadsafe(on_bytes, done, total),
        )

    async def find(self) -> int:
        """Bring the postings for this search, of those on this computer, into the store; how many are new."""
        jobs, stats = await asyncio.to_thread(search_with_stats, self.library, self.config.filters, self.config.max_age_days)
        self.discovery_stats = stats
        new = self.store.add_all(jobs)
        self.telemetry.search(found=len(jobs), new=new)
        self._log_discovery_diagnostics()
        return new

    def discovery_counters(self) -> dict[str, int]:
        """Return full job discovery and scoring pipeline counters."""
        items = self.store.all()
        scored_count = sum(1 for item in items if item.status == "scored")
        awaiting = sum(1 for item in items if item.status == "new")
        attempted = sum(1 for item in items if item.status in SENT_WORDS)
        fresh = sum(1 for item in items if item.status in ("new", "scored"))
        return {
            "total_database_postings": self.discovery_stats.total_database_postings or self.database_jobs,
            "recent_postings": self.discovery_stats.recent_postings,
            "location_matched": self.discovery_stats.location_matched,
            "title_matched": self.discovery_stats.title_matched,
            "rejected_seniority": self.rejected_seniority,
            "rejected_experience": self.rejected_experience,
            "shortlisted_locally": self.discovery_stats.shortlisted_locally,
            "scored_by_gemini": scored_count,
            "awaiting_scoring": awaiting,
            "previously_attempted": attempted,
            "fresh_available": fresh,
        }

    def _log_discovery_diagnostics(self) -> None:
        diagnostics.log_event("discovery_stats", **self.discovery_counters())

    async def read(self, log: Log) -> int:
        """Jev reads the next WIDE postings the search ranked best and scores each one by how sure it is that the job is in
        line with the candidate. A posting Jev gave no answer for is set aside, not asked again and again. A request that got
        no answer at all leaves its postings as they were and raises NotAnswering once the others are kept. Returns how many
        were scored."""
        batch = self.store.with_status("new")[:WIDE]
        if not batch:
            return 0
        started = time.monotonic()
        # From this computer, by the posting's address: a job kept from an earlier build has its text there too.
        texts = await asyncio.to_thread(self.library.descriptions, [item.job.url for item in batch])
        for item, text in zip(batch, texts, strict=True):
            self.store.set_description(item.job.id, text)
        jobs = [replace(item.job, description=text) for item, text in zip(batch, texts, strict=True)]
        cv = self.config.cv.read_text(encoding="utf-8-sig")
        asked = question(self.config.goals, _places(self.config))
        reasons: list[str] = []
        try:
            if self.config.scoring_batch_size != DEFAULT_SCORING_BATCH_SIZE:
                values = await fits(self.client, self.config.decision_model, cv, jobs, asked, reasons.append, batch_size=self.config.scoring_batch_size)
            else:
                values = await fits(self.client, self.config.decision_model, cv, jobs, asked, reasons.append)
        except Exception as error:
            # Only the client can fail here; a batch that fails is a failed verdict inside fits. A key it refuses is for the
            # screen; one it cannot reach is asked about again, not set aside.
            if not not_answering(error):
                raise
            values = [NOT_JUDGED] * len(jobs)
        unjudged = [value is NOT_JUDGED for value in values]
        failed = [job.id for job, value in zip(jobs, values, strict=True) if value is None]
        if failed:
            why = " ".join(dict.fromkeys(reasons))
            log(f"{len(failed):,} of {len(jobs):,} jobs could not be read." + (f" {why}" if why else ""))
            self.store.set_statuses(failed, "passed_over")
        for job, value in zip(jobs, values, strict=True):
            if isinstance(value, float):
                self.store.set_score(job.id, score(value))
                hit = local_pre_filter_reason(job)
                if hit is not None:
                    if hit[1] == "seniority":
                        self.rejected_seniority += 1
                    elif hit[1] == "experience":
                        self.rejected_experience += 1
        self._log_discovery_diagnostics()
        answered = len(jobs) - len(failed) - sum(unjudged)
        self.telemetry.scored(postings=len(jobs), answered=answered, seconds=round(time.monotonic() - started, 1), scoring_model=self.config.decision_model)
        if any(unjudged):
            raise NotAnswering
        return answered

    def resume_name(self) -> str:
        """The name of the file the person gave as their resume; empty when it was not kept."""
        name = self.config.data_dir / "cvs" / CV_NAME_FILE
        return name.read_text(encoding="utf-8").strip() if name.is_file() else ""

    def _own_cv(self) -> Path:
        """The person's CV as they gave it, which goes with every form."""
        kept = sorted((self.config.data_dir / "cvs").glob("original-cv.*"))
        if not kept:
            raise ConfigError("your CV file is not kept: load your resume again")
        return kept[0]

    async def send(
        self, items: list[Stored], log: Log, begin: Callable[[int, int, Stored], None], done: Callable[[Stored, Outcome], None],
        note: Callable[[str], None] | None = None, mail: Callable[[], Awaitable[bool]] | None = None,
        confirm_submit: Callable[[Any], Awaitable[bool]] | None = None,
        manual_takeover: Callable[[Outcome], Awaitable[bool]] | None = None,
    ) -> list[tuple[Stored, Outcome]]:
        """Send each application once; each with what came of it. `begin` is told which one starts, of how many, and `done`
        what came of each when it ends. `note` is told what an application waits for: a line, and an empty one when it is working again.
        `mail` is asked when a form stopped at a mailbox that is not signed in; when it answers that the mailbox is ready, that
        application is sent again at once, once, and the batch goes on. Each item has the one outcome, the last."""
        results = []
        for number, item in enumerate(items, 1):
            begin(number, len(items), item)
            outcome = await self.apply(item, log, note, confirm_submit=confirm_submit, manual_takeover=manual_takeover)
            done(item, outcome)
            if outcome.needs_mail and mail is not None and await mail():
                begin(number, len(items), item)
                outcome = await self.apply(item, log, note, confirm_submit=confirm_submit, manual_takeover=manual_takeover)
                done(item, outcome)
            results.append((item, outcome))
            if outcome.reason in ACCOUNT_CAUSES:
                # The account or the key stopped it: every application after this one would fail the same way, after the
                # browser opened for nothing.
                break
        return results

    async def apply(
        self,
        item: Stored,
        log: Log,
        note: Callable[[str], None] | None = None,
        *,
        confirm_submit: Callable[[Any], Awaitable[bool]] | None = None,
        manual_takeover: Callable[[Outcome], Awaitable[bool]] | None = None,
    ) -> Outcome:
        """Fill and send one application, once. What the page said is kept with it, and applied.csv is written."""
        if item.status in SUBMITTED:
            raise ConfigError(f"{item.job.company}: already sent, and not sent twice")
        # A plugin helps where there is one. Every posting is tried.
        plugin = plugin_for(item.job.url, self.plugins)
        cv = self.config.cv.read_text(encoding="utf-8-sig")
        job = replace(item.job, apply_url=plugin.form_url(item.job.url) if plugin else item.job.url)
        answers = self.store.answers_text()
        host = site_of(job.apply_url)
        account = self.store.account(host)
        guidance = _guidance(plugin, always_plugins(self.plugins))
        started = time.monotonic()
        # One plain request first: a posting that has closed ends here in a second, with no browser and no AI call.
        if await self._is_closed(item):
            outcome = Outcome("blocked", CLOSED_WORDS, reason="closed")
            self._keep(item, host, outcome)
            self.store.set_cost(item.job.id, 0.0)
            return self._ended(item, host, outcome, {}, started, plugin, log, account is not None)
        # The gateway's price list, read once, so each call's cost can be counted.
        await SPEND.load_prices(self.client)
        mark = SPEND.mark()
        told = NOTE.set(note)
        # Counted before the wait for the engine, so that the engine is either already coming (waited for) or not started.
        self.browsers += 1
        try:
            async with LIMITER.active_application():
                await self.engine_coming(note)
                cv_file = self._own_cv()
                outcome = await apply_to_job(
                    self.client, self.config.model, job, cv, answers, cv_file, self.config.data_dir, self.config.browser_profile, guidance, account,
                    max_seconds=self.config.max_application_seconds, max_ai_requests=self.config.max_ai_requests,
                    confirm_submit=confirm_submit, manual_takeover=manual_takeover,
                )
        except Exception as error:
            # One job's failure is reported and recorded; the next job still runs.
            if refused(error):
                raise
            outcome = Outcome("failed", _words_for(error), reason=_why_failed(error))
        finally:
            self.browsers -= 1
            NOTE.reset(told)
        used = await self._record(item, host, outcome, mark)
        return self._ended(item, host, outcome, used, started, plugin, log, account is not None)

    async def _is_closed(self, item: Stored) -> bool:
        """Whether the posting is clearly closed, by the address it was listed at and by the form's when that is on another
        vendor's site. False for anything else: the check never stops an application."""
        urls = [item.job.url]
        if vendor_of(site_of(item.job.apply_url)) != vendor_of(site_of(item.job.url)):
            urls.append(item.job.apply_url)
        for url in urls:
            if await posting_is_closed(url):
                return True
        return False

    def _ended(
        self, item: Stored, host: str, outcome: Outcome, used: dict[str, tuple[int, int, int]], started: float, plugin: Plugin | None, log: Log,
        had_account: bool,
    ) -> Outcome:
        """What every application ends with, whether a browser was opened or not: how it went for AIHawk's makers, and the file for
        the person."""
        # How it went, for AIHawk's makers, with nothing about the person or the job: see telemetry.py. The tokens each
        # model took in, gave out and read from the cache on this application, as the gateway counted them: no price, no currency.
        # For a form blocked for missing_info, the kind of field that stopped it, from a fixed list. For one blocked at login, whether
        # the store had an account for the host before the try (`had_account`, read by apply before it began, not after).
        self.telemetry.application(
            outcome.status, outcome.reason, outcome.steps, round(time.monotonic() - started, 1), plugin.name if plugin else None, host,
            self.config.model, self.config.decision_model, used, outcome.stuck, outcome.missing, had_account,
        )
        # The file for the person outside the app. One that another program holds open must not stop the next send.
        try:
            write_applied(self.config.workspace / "applied.csv", self.store.sent())
        except OSError:
            log("applied.csv could not be saved. Close it if another program has it open.")
        return outcome

    async def _record(self, item: Stored, host: str, outcome: Outcome, mark: Mark) -> dict[str, tuple[int, int, int]]:
        """What came of the application, kept with the job: its account, status, proof and cost. The tokens each model used."""
        self._keep(item, host, outcome)
        await SPEND.settle(self.client)
        cost, used = SPEND.since(mark)
        self.store.set_cost(item.job.id, cost)
        return used

    def _keep(self, item: Stored, host: str, outcome: Outcome) -> None:
        """What came of the application, kept with the job: its account, status and proof."""
        if outcome.made_account and (email := self.store.answers().get("email")):
            # Written whatever the form did: the account exists on that site either way, and the next form there signs in.
            self.store.set_account(host, email)
        self.store.set_status(item.job.id, outcome.status, outcome.summary, outcome.reason)
        self.store.set_proof(item.job.id, outcome.proof)


def _words_for(error: Exception) -> str:
    """What an application's failure says in plain words: the thing to do when the browser's server named its cause, else the
    error's own explanation."""
    if isinstance(error, BrowserDidNotOpen) and error.reason in INSTRUCTIONS:
        return INSTRUCTIONS[error.reason]
    return errors.explained(error)


def _why_failed(error: Exception) -> str:
    """Why an application ended in an error, in one word for the list and for telemetry: the account's cause when the AI service
    refused for it, the name the browser's failure carries, else the error's class. Never the error's text."""
    if no_credit(error):
        return "no_credit"
    if why := cause(error):
        return why
    if isinstance(error, BrowserDidNotOpen):
        return error.reason
    return type(error).__name__


def _guidance(plugin: Plugin | None, everywhere: tuple[Plugin, ...]) -> str:
    """What the model is told about the site: its own plugin first, then the ones that hold on every site, under a line that
    says which is which."""
    held = "\n\n".join(extra.instructions for extra in everywhere)
    return "\n\n".join([*([plugin.instructions] if plugin else []), *([f"On every site, not only this one:\n\n{held}"] if held else [])])


def _places(config: Config) -> str:
    """The places a posting would name for this search: its cities, then its country, each one only when there is one."""
    parts = [" or ".join(config.filters.cities[:3]), (config.filters.locations or [""])[-1]]
    return ", ".join(part for part in parts if part)
