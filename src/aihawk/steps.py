"""The questions AIHawk asks before it can apply: who the person is, their resume, their details, what they look for, and the
packs. Each can be left for later, and is asked again when it is needed."""

from __future__ import annotations

import asyncio
from pathlib import Path
from typing import Any

from textual.app import App

from aihawk import before, errors
from aihawk.api import ApiError
from aihawk.chatgpt import USAGE_URL, ChatGptError, ssh_words
from aihawk.config import ACCOUNT_ENV, KEY_ENV, KEY_URL
from aihawk.links import open_link
from aihawk.profile import Line, by_line, details_lines, empty_lines, read_details, read_search, search_lines
from aihawk.resume import ResumeError, ResumeNotFound, resume_file
from aihawk.scored import ScoredSession
from aihawk.screens import Choice, CodePrompt, Confirm, Form, TextPrompt, Waiting
from aihawk.shapes import Offer
from aihawk.telemetry import computer_country
from aihawk.wording import CHANGED, CHANGED_BODY, KEPT, NOT_ON_SALE, STAYS, TOLD, WELCOME, left_words, pack_words, price_words, with_tries

SIGN_IN_CHOICES = [("sign_in", "Sign in by email, and accept the terms"), ("later", "Later")]
PICK_HINT = "↑ ↓ choose · Enter picks · Esc later"
RESUME_QUESTION = "Where is your resume?"
RESUME_PLACEHOLDER = "Drag your resume into this window, or type where it is"
RESUME_HINT = "A PDF of up to 4 MB · Enter sends it to your account · Esc later"
OLD_RESUME = "AIHawk needs your resume as a PDF now, because it goes to companies as it is: {name} is not one. Save it as PDF and give that file."
NO_RESUME = "No resume yet. Press r and give the file."
SCORES_QUESTION = "Which AI scores the jobs?"
SCORES_BODY = (
    "Scores say how well each job fits your resume, from 1 to 5. They need an AI of your own. Everything else works without.\n\n"
    "ChatGPT reads the jobs on the plan you have, and says why each fits. AIHawk charges nothing for it, and your sign-in stays on this computer. "
    "It is new: tell us when something goes wrong.\n\n"
    "OrcaRouter is a paid service. A page of jobs costs a fraction of a cent."
)
CHATGPT_SIGN_IN = "Sign in to ChatGPT in your browser, and allow AIHawk to use your plan. Then come back here."
USING_PLAN = "You're using your ChatGPT plan"
USING_PLAN_HINT = (
    "It reads the jobs of each page you open. Your resume and the jobs go to OpenAI for that, under your own account.\n"
    f"To see what is used, and to limit it: {USAGE_URL}\n\n"
    "Enter: Got it · Ctrl+O opens Manage usage"
)
PLAN_BODY = "Signed in as {email}. The plan reads the jobs of each page you open, and AIHawk charges nothing for it."
MODEL_BODY = "These are the models of your plan. A smaller one uses less of it."
KEY_QUESTION = "Paste your OrcaRouter key"
KEY_HINT = (
    "OrcaRouter is a paid AI service. A page of jobs costs a fraction of a cent.\n"
    f"Get a key at {KEY_URL}\n"
    "Ctrl+O opens it in your browser · It stays on this computer\n"
    "Enter saves · Esc goes back"
)
KEY_REFUSED = "OrcaRouter did not accept that key. Check it and paste it again."
NO_CREDIT_QUESTION = "This key works, but its OrcaRouter account has no credit yet. Add some at orcarouter.ai to see scores."
NO_CREDIT_HINT = "Enter checks again · Ctrl+O opens orcarouter.ai · Esc goes on without"
# The state that says the person was asked for a PDF and told why.
PDF_ASKED = "pdf_asked"


class Steps(App[None]):
    """The app's questions. They are asked one at a time, over whatever is on the screen."""

    session: ScoredSession
    # The resume given on the command line, or in answer to the question.
    resume: Path | None = None
    # What the upload read in the resume, for the forms that follow it.
    suggestions: dict[str, Any]

    def say(self, line: str, again: bool = False, replace: bool = False) -> None:
        raise NotImplementedError

    # Who the person is.

    async def ask_sign_in(self) -> bool:
        """Whether the person is signed in and has read where their things go. Someone who knew AIHawk before is told once what
        changed, also when a key is there already: nothing of theirs is sent until they said yes to that."""
        session = self.session
        known = before.was_here(session.config) and not session.store.state(TOLD)
        if session.signed_in():
            if known and not await self.push_screen_wait(Confirm(CHANGED, f"{CHANGED_BODY}\n\n{STAYS}\n\nEnter goes on · Esc later")):
                return False
            session.store.set_state(TOLD, "yes")
            return True
        session.telemetry.step("sign_in_asked")
        offer = await session.api.offer()
        if await self.push_screen_wait(self._welcome(offer, known)) != "sign_in" or not await self.take_code():
            session.telemetry.step("sign_in_later")
            return False
        session.store.set_state(TOLD, "yes")
        session.telemetry.step("signed_in")
        return True

    def _welcome(self, offer: Offer, known: bool) -> Choice:
        parts = [f"{CHANGED_BODY} {STAYS}", price_words(offer)] if known else [price_words(offer), KEPT]
        return Choice(CHANGED if known else WELCOME, "\n\n".join(parts), SIGN_IN_CHOICES, PICK_HINT, f"Terms: {offer['termsUrl']}\nPrivacy: {offer['privacyUrl']}")

    async def take_code(self) -> bool:
        """The email, the code sent to it, and the key made with it. Whatever goes wrong is said in the question it is about."""
        session = self.session
        email, problem = "", ""
        while True:
            answer = await self.push_screen_wait(
                TextPrompt("Your email", placeholder="you@example.com", value=email, problem=problem, hint="AIHawk sends a code to it, there is no password · Enter · Esc goes back")
            )
            if not answer:
                return False
            email = answer
            try:
                started = await session.api.start_sign_in(email)
            except ApiError as error:
                problem = error.message
                continue
            session.telemetry.step("code_sent")
            problem = ""
            while True:
                code = await self.push_screen_wait(
                    CodePrompt(f"Type the code sent to {started['sentTo']}", problem=problem, hint="Enter signs in · Ctrl+R sends a new code · Esc goes back to the email")
                )
                problem = ""
                if not code:
                    break
                try:
                    if code == CodePrompt.AGAIN:
                        started = await session.api.start_sign_in(email)
                    else:
                        await session.sign_in(started, code)
                        return True
                except ApiError as error:
                    session.telemetry.step("code_refused", error=errors.named(error))
                    problem = with_tries(error)
                    if code != CodePrompt.AGAIN and error.code != "wrong_code" and not error.unanswered:
                        # Not about this code: another one, or another address, is what helps.
                        break

    # What an application needs.

    async def get_ready(self) -> bool:
        """Asks for what the account still lacks before it can apply; False when the person left any of it for later."""
        for name, ask in (("resume", self.ask_resume), ("details", self.ask_details)):
            if name in self.session.missing() and not await ask():
                return False
        return True

    async def ask_resume(self) -> bool:
        """The resume, given on the command line, found here from before, or asked for; then kept by the account."""
        session = self.session
        question, problem, value = RESUME_QUESTION, "", ""
        kept = before.resume(session.config)
        if self.resume is None and kept and "resume" in session.missing():
            name = before.resume_name(session.config)
            if kept.suffix.lower() == ".pdf":
                if await self.push_screen_wait(Confirm(f"Use the resume AIHawk has here, {name}?", "Enter sends it to your account · Esc to give another file")):
                    problem = await self._put(kept, name)
                    if not problem:
                        return True
            elif not session.store.state(PDF_ASKED):
                session.store.set_state(PDF_ASKED, "yes")
                question = OLD_RESUME.format(name=name)
        session.telemetry.step("resume_asked")
        while True:
            path, self.resume = self.resume, None
            if path is None:
                path = await self._resume_prompt(question, problem, value)
            if path is None:
                session.telemetry.step("resume_later")
                return False
            problem = await self._put(path)
            if not problem:
                return True
            value = str(path)

    async def _put(self, path: Path, name: str = "") -> str:
        """The resume sent to the account; what was wrong with it, or nothing."""
        self.say("Sending your resume…", again=True)
        try:
            uploaded = await self.session.put_resume(path, name)
        except (ResumeError, ApiError) as error:
            self.session.telemetry.step("resume_failed", error=errors.named(error), kind=path.suffix.lower())
            self.say(str(error), again=True)
            return str(error)
        self.suggestions = uploaded["suggestions"]
        self.session.telemetry.step("resume_sent", kind=path.suffix.lower())
        self.say(f"Your resume is in your account: {uploaded['resume']['fileName']}.", replace=True)
        return ""

    async def _resume_prompt(self, question: str, problem: str, value: str) -> Path | None:
        """The file the person names; None when they name none."""
        found: list[Path] = []

        def missing(answer: str) -> str | None:
            # In the dialog, which stays open, so that the person sees it: the log is behind it.
            if answer:
                try:
                    found.append(resume_file(answer))
                except ResumeNotFound as error:
                    self.session.telemetry.step("resume_not_found")
                    return str(error)
            return None

        answer = await self.push_screen_wait(TextPrompt(question, placeholder=RESUME_PLACEHOLDER, hint=RESUME_HINT, check=missing, problem=problem, value=value or None))
        return found[-1] if answer else None

    async def ask_details(self) -> bool:
        session = self.session
        assert session.profile is not None
        known = {"country": computer_country(), **self.suggestions, **before.details(session.config, session.store)}
        session.telemetry.step("details_asked")
        lines = details_lines(session.profile["details"], known)
        saved = await self.push_screen_wait(Form("Your details, as companies ask for them", lines, lambda values: self._save_details(lines, values)))
        session.telemetry.step("details_saved" if saved else "details_later")
        return saved

    async def _save_details(self, lines: list[Line], values: dict[str, str]) -> tuple[dict[str, str], str]:
        assert self.session.profile is not None
        told, problems = read_details(values, self.session.profile["details"])
        problems = {**empty_lines(lines, values), **problems}
        return (problems, "") if problems else await self._save(lines, details=told)

    def never_searched(self) -> bool:
        """Whether nobody said yet what to look for: the account has no job titles, or only the ones just read from the resume."""
        assert self.session.profile is not None
        return self.session.profile["search"]["titles"] in ([], self.suggestions.get("titles"))

    async def ask_search(self) -> bool:
        """What the person looks for; whether it was changed, and the jobs with it."""
        session = self.session
        assert session.profile is not None
        session.telemetry.step("search_asked")
        old = session.profile["search"]
        lines = search_lines(old, before.search(session.config) if self.never_searched() else {})

        async def save(values: dict[str, str]) -> tuple[dict[str, str], str]:
            told, problems = read_search(values)
            return (problems, "") if problems else await self._save(lines, search=told)

        saved = await self.push_screen_wait(Form("What you look for", lines, save))
        session.telemetry.step("search_saved" if saved else "search_later")
        if not saved or session.profile["search"] == old:
            return False
        session.search_again()
        if not session.on_plan():
            # They were given for another role, or another place. ChatGPT's are about the resume alone.
            session.forget_scores()
        return True

    async def _save(self, lines: list[Line], **told: Any) -> tuple[dict[str, str], str]:
        """The account changed; what the API found wrong, by line."""
        try:
            self.session.profile = await self.session.api.update_profile(**told)
        except ApiError as error:
            problems, others = by_line(error.extra.get("fields"), lines)
            return problems, others or ("" if problems else error.message)
        return {}, ""

    # The packs.

    async def ask_pack(self) -> bool:
        """What is left and what more costs. Whether a pack was paid for."""
        session = self.session
        session.account = account = await session.api.account()
        left = account["applicationsLeft"]
        parts = [f"{left['free']:,} free" if left["free"] else "", f"{left['paid']:,} from packs" if left["paid"] else ""]
        body = " and ".join(part for part in parts if part)
        body = f"{f'{body}. ' if body else ''}An application uses one only when it is sent. "
        title = f"You have {left_words(left['total'])}"
        session.telemetry.step("packs_seen")
        if not account["packsOnSale"]:
            await self.push_screen_wait(Confirm(title, f"{body}{NOT_ON_SALE}\n\nEsc goes back"))
            return False
        choices = [(str(pack["applications"]), pack_words(pack)) for pack in account["packs"]]
        choice = await self.push_screen_wait(Choice(title, f"{body}Packs do not expire.", choices, "↑ ↓ choose · Enter opens the payment page · Esc goes back"))
        if not choice:
            return False
        started = await session.api.buy(int(choice))
        session.telemetry.step("checkout_opened")

        async def paid() -> bool:
            return (await session.api.purchase(started["purchaseId"]))["status"] == "paid"

        words = f"Pay in your browser: {pack_words(started)}."
        if not await self.push_screen_wait(Waiting(words, started["checkoutUrl"], paid)):
            self.say("Once it is paid, the applications show here by themselves.")
            return False
        session.telemetry.step("pack_paid")
        session.account = await session.api.account()
        self.say(f"Thank you. You have {left_words(session.left())}.")
        return True

    # The AI for the scores.

    async def ask_scores(self) -> bool:
        """Which AI of the person's gives the scores. Whether it is another one now, and the list to be made with it."""
        session = self.session
        if session.on_plan():
            await self.change_plan()
            return False
        known = session.chatgpt.email()
        choices = [("chatgpt", f"Continue with ChatGPT as {known} (new)" if known else "Continue with ChatGPT (new)")]
        if known:
            choices.append(("another", "Continue with another ChatGPT account"))
        choices.append(("key", "Paste another OrcaRouter key" if session.config.api_key() else "Paste an OrcaRouter key"))
        choice = await self.push_screen_wait(Choice(SCORES_QUESTION, SCORES_BODY, choices, "↑ ↓ choose · Enter picks · Esc goes back"))
        if choice == "key":
            return await self.ask_key()
        return bool(choice) and await self.ask_chatgpt(another=choice == "another")

    async def ask_chatgpt(self, another: bool) -> bool:
        """The sign-in to ChatGPT, which the person does in their browser. Whether they did."""
        session = self.session
        before = session.chatgpt.email()
        session.telemetry.step("chatgpt_asked")
        address: asyncio.Future[str] = asyncio.get_running_loop().create_future()
        signing_in = asyncio.create_task(session.chatgpt.sign_in(address.set_result, another))

        async def over() -> bool:
            await asyncio.wait({signing_in})
            return True

        try:
            await asyncio.wait({signing_in, address}, return_when=asyncio.FIRST_COMPLETED)
            if address.done():
                words = "\n\n".join(filter(None, (CHATGPT_SIGN_IN, ssh_words(address.result()))))
                if not await self.push_screen_wait(Waiting(words, address.result(), over)):
                    session.telemetry.step("chatgpt_later")
                    return False
            await signing_in
        except ChatGptError as error:
            session.telemetry.step("chatgpt_refused", error=errors.named(error))
            self.say(error.message)
            return False
        finally:
            signing_in.cancel()
        session.telemetry.step("chatgpt_signed_in")
        session.plan.forget()
        if session.chatgpt.email() != before:
            await self.push_screen_wait(Confirm(USING_PLAN, USING_PLAN_HINT, link=USAGE_URL))
        return True

    async def change_plan(self) -> None:
        """What the person can change of the ChatGPT plan that gives the scores."""
        session = self.session
        choices = [("usage", "Manage usage"), ("model", "Choose the model"), ("sign_out", "Sign out of ChatGPT")]
        choice = await self.push_screen_wait(Choice("Using ChatGPT plan", PLAN_BODY.format(email=session.chatgpt.email()), choices, "↑ ↓ choose · Enter picks · Esc goes back"))
        if choice == "usage":
            # A limit may be another one after this.
            session.plan.forget()
            if not open_link(USAGE_URL):
                self.say(USAGE_URL)
        elif choice == "model":
            models, now = await session.plan.models(), await session.plan.model()
            options = [(slug, f"{name}, used now" if slug == now else name) for slug, name in models]
            if picked := await self.push_screen_wait(Choice("Which model scores the jobs?", MODEL_BODY, options, "↑ ↓ choose · Enter picks · Esc goes back")):
                await asyncio.to_thread(session.chatgpt.choose_model, picked)
                self.say(f"{dict(models)[picked]} scores the jobs from the next page on.")
        elif choice == "sign_out":
            self.say("Signing out of ChatGPT…", again=True)
            heard = await asyncio.to_thread(session.chatgpt.sign_out)
            session.plan.forget()
            self.say("Signed out of ChatGPT." if heard else f"Signed out of ChatGPT here, but ChatGPT did not hear of it. Remove AIHawk there too: {USAGE_URL}", replace=True)

    async def ask_key(self) -> bool:
        """The OrcaRouter key, tried before it is kept. Whether there is a new one."""
        session = self.session
        if session.config.key_from_environment():
            self.say(f"The key comes from the {KEY_ENV} variable, which wins over one typed here.")
            return False
        problem = ""
        while key := await self.push_screen_wait(TextPrompt(KEY_QUESTION, placeholder="sk-orca-...", password=True, hint=KEY_HINT, problem=problem, link=KEY_URL)):
            self.say("Checking the key…", again=True)
            if await session.key_accepted(key):
                session.save_key(key)
                session.telemetry.step("key_saved")
                await self._check_credit(key)
                return True
            problem = KEY_REFUSED
        return False

    async def _check_credit(self, key: str) -> None:
        """A new OrcaRouter account has a key that works and no credit, and the first call would be refused. Said before it: Enter
        looks again, Esc goes on without. Nothing is said when the service does not say."""
        while await self.session.has_no_credit(key):
            if not await self.push_screen_wait(Confirm(NO_CREDIT_QUESTION, NO_CREDIT_HINT, link=KEY_URL)):
                return
            self.say("Looking for the credit…", again=True)
        self.say("The key works.", again=True)

    # Leaving.

    async def ask_sign_out(self) -> bool:
        """Whether this computer was signed out."""
        session = self.session
        if session.config.account_from_environment():
            self.say(f"The key comes from the {ACCOUNT_ENV} variable: remove it there to sign out.")
            return False
        email = session.account["email"] if session.account else "your account"
        if not await self.push_screen_wait(Confirm(f"Sign {email} out of this computer?", "Applications on their way go on · Enter signs out · Esc goes back")):
            return False
        if not await session.sign_out():
            self.say("Signed out here. AIHawk could not be reached, so also remove this computer on the website, under your account.")
        return True
