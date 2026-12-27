"""What AIHawk's API sends and takes, with the API's own names. The website keeps the same shapes in
web/src/contract/schema.ts, and a test holds the two together. A field that is not here is one this app does not read."""

from __future__ import annotations

from typing import Any, NotRequired, TypedDict


class Pack(TypedDict):
    applications: int
    amountCents: int


class Offer(TypedDict):
    freeApplications: int
    priceCents: int
    currency: str
    packs: list[Pack]
    packsOnSale: bool
    termsVersion: str
    termsUrl: str
    privacyUrl: str


class SignInStarted(TypedDict):
    signInId: str
    sentTo: str
    expiresInSeconds: int


class SignedIn(TypedDict):
    apiKey: str
    keyId: str
    email: str
    created: bool


class Ready(TypedDict):
    resume: bool
    details: bool
    missing: list[str]


class ApplicationsLeft(TypedDict):
    free: int
    paid: int
    total: int


class Account(TypedDict):
    email: str
    applicationsLeft: ApplicationsLeft
    hasBought: bool
    priceCents: int
    packs: list[Pack]
    packsOnSale: bool
    ready: Ready


class WorkAuthorization(TypedDict):
    country: str
    authorized: bool
    needsSponsorship: bool


class Details(TypedDict):
    firstName: str
    lastName: str
    email: str
    phone: str
    country: str
    postalCode: str
    city: str | None
    state: str | None
    linkedin: str | None
    github: str | None
    website: str | None
    workAuthorizations: list[WorkAuthorization]


class Search(TypedDict):
    titles: list[str]
    places: list[str]
    remote: bool
    exclude: list[str]
    postedWithinDays: int


class Resume(TypedDict):
    fileName: str
    bytes: int
    uploadedAt: str


class Mail(TypedDict):
    address: str | None


class Profile(TypedDict):
    details: Details
    resume: Resume | None
    search: Search
    mail: Mail
    ready: Ready


class ResumeUploaded(TypedDict):
    resume: Resume
    suggestions: dict[str, Any]


class Score(TypedDict):
    value: int
    reason: str


class JobApplication(TypedDict):
    applicationId: str
    status: str


class Job(TypedDict):
    listingId: str
    title: str
    company: str
    logo: str | None
    locations: list[str]
    workplace: str | None
    employment: str | None
    salary: str | None
    postedAt: str | None
    url: str
    application: JobApplication | None
    score: Score | None


class JobDetail(Job):
    description: str | None
    tailoredResume: str | None


class JobPage(TypedDict):
    jobs: list[Job]
    nextCursor: str | None
    unknownPlaces: list[str]


class Failure(TypedDict):
    reason: str
    message: str
    canRetry: bool


class Application(TypedDict):
    applicationId: str
    status: str
    listingId: str | None
    title: str | None
    company: str | None
    url: str | None
    createdAt: str
    updatedAt: str
    sentAt: str | None
    confirmed: bool | None
    failure: Failure | None
    charged: bool | None
    questionCount: int
    review: bool
    reviewExpiresAt: str | None


class Option(TypedDict):
    label: str
    value: str


class Question(TypedDict):
    questionId: str
    label: str
    kind: str
    choices: list[Option] | None
    context: str | None


class Answer(TypedDict):
    label: str
    value: str


class ApplicationDetail(Application):
    questions: list[Question]
    answers: list[Answer]


class Counts(TypedDict):
    waiting: int
    sending: int
    sent: int
    failed: int


class ApplicationPage(TypedDict):
    applications: list[Application]
    nextCursor: str | None
    counts: Counts


class ApplyOutcome(TypedDict):
    """What came of one job of a call: `application` when it was taken, `code` and `message` when it was not."""

    ok: bool
    listingId: str | None
    jobUrl: str | None
    application: NotRequired[Application]
    code: NotRequired[str]
    message: NotRequired[str]


class ApplyResult(TypedDict):
    results: list[ApplyOutcome]
    applicationsLeft: ApplicationsLeft


# A field's value: a text, a number, a yes or no, or the values picked from a list.
Value = str | int | float | bool | list[str]


class Link(TypedDict):
    label: str
    url: str


class Draft(TypedDict):
    value: Value
    basis: str


class ReviewField(TypedDict):
    fieldId: str
    section: str | None
    label: str
    kind: str
    value: Value | None
    shown: str | None
    options: list[Option] | None
    required: bool
    editable: bool
    needsAnswer: bool
    fileName: str | None
    removable: bool
    links: list[Link]
    draft: Draft | None


class Edit(TypedDict):
    fieldId: str
    value: Value | None


class SentWithIt(TypedDict):
    name: str
    email: str
    phone: str
    place: str
    resumeFileName: str
    tailored: bool


class Review(TypedDict):
    application: Application
    reviewId: str
    fields: list[ReviewField]
    sentWithIt: SentWithIt
    edits: list[Edit]
    expiresAt: str


# Written this way because "from" is a word of Python's.
Message = TypedDict(
    "Message",
    {"messageId": str, "from": str, "fromName": str | None, "subject": str | None, "preview": str | None, "receivedAt": str, "isCode": bool},
)


class MessageDetail(Message):
    to: str
    text: str


class MessagePage(TypedDict):
    messages: list[Message]
    nextCursor: str | None


class Purchase(TypedDict):
    purchaseId: str
    status: str
    applications: int
    amountCents: int
    createdAt: str
    takenBack: int
    paidAt: str | None


class StartedPurchase(Purchase):
    checkoutUrl: str


# The link of a computer, which docs/link-protocol.md describes and the contract does not.


class LinkStarted(TypedDict):
    secret: str
    code: str
    expiresInSeconds: int
    askAgainAfterSeconds: float


class Linked(TypedDict):
    state: str
    apiKey: NotRequired[str]
    email: NotRequired[str | None]


class TaskDone(TypedDict):
    state: str
    message: str | None
