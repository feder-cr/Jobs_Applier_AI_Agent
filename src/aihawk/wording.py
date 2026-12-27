"""The words the app and the commands share: what AIHawk is, times, prices, and how an application went."""

from __future__ import annotations

from datetime import datetime

from aihawk.api import ApiError
from aihawk.config import ACCOUNT_ENV
from aihawk.shapes import Application, Offer, Pack
from aihawk.store import Sent, sent_word

WELCOME = "Find jobs and apply from here"
_GETS = "The company gets its own form, as you read it, with the resume you chose."
KEPT = f"Your resume, your details and your applications are kept by AIHawk, which fills in the companies' forms for you. {_GETS}"
# What a person reads who knows AIHawk as a program that opened a browser on this computer and sent nothing to anyone.
CHANGED = "AIHawk works differently now"
CHANGED_BODY = (
    "It no longer fills in forms from this computer, and applying needs no AI key. "
    f"Your resume, your details and your applications are now kept by AIHawk's service, which fills in the companies' forms for you. {_GETS}"
)
STAYS = "Nothing has been sent yet, and what you sent before is not sent again."
# The state that says they have read it.
TOLD = "told_of_the_api"
OLD_KEY = f"The key in {ACCOUNT_ENV} is no longer good. Remove or replace it, and start AIHawk again."
NOT_ON_SALE = "Packs are not on sale yet."
# In place of the address companies write to, while there is none.
NO_ADDRESS = "made with your first application"
NO_MAIL = f"No mail yet. The address companies write to is {NO_ADDRESS}."


def when_short(when: str) -> str:
    """A time as a person reads it, on their own clock: 2026-11-05 10:00. One the store wrote in UTC is converted; one with no zone is as it is."""
    try:
        moment = datetime.fromisoformat(when)
    except ValueError:
        return when[:16].replace("T", " ")
    if moment.tzinfo is not None:
        moment = moment.astimezone()
    return moment.strftime("%Y-%m-%d %H:%M")


def day(when: str | None) -> str:
    """The day of a time the API gives, on the person's own calendar: Jan 6."""
    try:
        moment = datetime.fromisoformat(when or "").astimezone()
    except ValueError:
        return ""
    return f"{moment:%b} {moment.day}"


def dollars(cents: int) -> str:
    """A price as a person writes it: $6, $2.50."""
    return f"${cents // 100}" if cents % 100 == 0 else f"${cents / 100:.2f}"


def pack_words(pack: Pack) -> str:
    return f"{pack['applications']:,} applications for {dollars(pack['amountCents'])}"


def price_words(offer: Offer) -> str:
    then = f"After that, {pack_words(offer['packs'][0])}." if offer["packsOnSale"] else NOT_ON_SALE
    return f"Looking at jobs is free, and so are your first {offer['freeApplications']} applications. {then}"


def left_words(left: int) -> str:
    return f"{left:,} application{'' if left == 1 else 's'} left"


def with_tries(error: ApiError) -> str:
    """A refusal of a code, with how many tries are left when its words do not say."""
    left = error.extra.get("triesLeft")
    said = isinstance(left, int) and str(left) not in error.message
    return f"{error.message} {left} {'try' if left == 1 else 'tries'} left." if said else error.message


def story(item: Application | Sent) -> list[str]:
    """How an application went, in a person's words."""
    if isinstance(item, Sent):
        lines = [f"{sent_word(item.status).capitalize()} · {when_short(item.when)}"]
        if item.evidence:
            lines.append(f"The page said: {item.evidence}")
        elif item.note and item.status not in ("submitted", "unconfirmed"):
            lines.append(item.note)
        return [*lines, "An earlier version of AIHawk sent this one from this computer."]
    lines = [f"{sent_word(item['status']).capitalize()} · {when_short(item['sentAt'] or item['updatedAt'])}"]
    if item["status"] == "sending":
        lines.append("The company's form is being filled in for you to read." if item["review"] else "The company's form is being filled in and sent.")
    if item["status"] == "not_confirmed":
        lines.append("The company's site did not confirm it, so it may have arrived. Check your AIHawk mail, or ask the company: it is not sent again.")
    if item["failure"]:
        lines.append(item["failure"]["message"])
    if item["charged"] is False:
        lines.append("It did not use one of your applications.")
    return lines
