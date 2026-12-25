"""The key a posting is known by, from its link: the same posting under two links has one key, so that a job sent under one of
them is not sent again under the other."""

from __future__ import annotations

import re

# Parameters that say where a visitor came from, not which posting this is.
TRACKING = re.compile(r"[?&](utm_[a-z]+|gh_src|source|src|ref|lever-[a-z-]+|trk|jobPipeline)=[^&#]*")
WORKDAY = re.compile(r"^([a-z0-9-]+)\.wd[0-9]+\.myworkdayjobs\.com/.*_([^_/]+)\Z")
WORKDAY_SITE = re.compile(r"^wd[0-9]+\.myworkdaysite\.com/(?:|.*?/)recruiting/([^/]+)/.*_([^_/]+)\Z")
SMARTRECRUITERS = re.compile(r"^(?:jobs|careers|api)\.smartrecruiters\.com/(?:|.*?/)([0-9]{12,})(?:-|/|\Z)")
GREENHOUSE = re.compile(r"^(job-boards|boards)(\.eu)?\.greenhouse\.io/")


def posting_link(url: str) -> str:
    """The link without its scheme, www, tracking parameters and a trailing /apply or /application. What is left of the query stays: on
    some sites it is what names the posting."""
    link = TRACKING.sub("", re.sub(r"^https?://(www\.)?", "", url))
    return re.sub(r"(/apply|/application|/)?([?#].*)?\Z", r"\2", link, count=1).lower()


def posting_key(url: str) -> str:
    """Workday serves one posting under its company's career sites, with or without the language or the city in the path, and on
    myworkdaysite.com too: the company and the requisition id at the end are the posting. SmartRecruiters serves one posting
    under jobs., careers. and api., with a slug and a query that vary: its numeric id is the posting. Greenhouse serves one
    posting from several hosts."""
    link = posting_link(url)
    if found := WORKDAY.search(link) or WORKDAY_SITE.search(link):
        return f"workday:{found[1]}:{found[2]}"
    if found := SMARTRECRUITERS.search(link):
        return f"smartrecruiters:{found[1]}"
    return GREENHOUSE.sub("greenhouse.io/", link)
