// Which addresses are one inbox, and which are at a provider that anyone can have one at.
const COUNTRY = String.raw`(com|[a-z]{2}|com?\.[a-z]{2})`;
/** Those that read nothing after a plus, like Gmail. Anywhere else a+b may be somebody of their own. */
const DROPS_TAGS = new RegExp(
  `^((outlook|hotmail|live)\\.${COUNTRY}|(icloud|me|mac|msn|fastmail|protonmail)\\.com|(proton|pm)\\.me)$`,
);
const BIG = new RegExp(
  `^(gmail|yahoo|ymail|aol|gmx|yandex|zoho|naver|qq|163|126|orange|libero|web|mail|free|seznam|rediffmail)\\.${COUNTRY}$`,
);

/** The inbox behind an address, so that writing it in another way does not make another person. */
export function mailboxOf(email: string): string {
  const [name = "", host = ""] = email.toLowerCase().split("@");
  const untagged = name.replace(/\+.*/, "");
  // Gmail reads no dots either.
  if (host === "gmail.com" || host === "googlemail.com") return `${untagged.replaceAll(".", "")}@gmail.com`;
  return `${DROPS_TAGS.test(host) ? untagged : name}@${host}`;
}

/** The domain of an address, or null where so many people have theirs that it says nothing. */
export function ownDomainOf(mailbox: string): string | null {
  const host = mailbox.split("@")[1] ?? "";
  return DROPS_TAGS.test(host) || BIG.test(host) ? null : host;
}
