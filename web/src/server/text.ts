// Text that employers wrote, made safe to show in a page, a terminal or an agent: no markup, no control characters.

// Control characters, which can move a terminal's cursor, and the ones that turn the direction of the text around them.
// biome-ignore lint/suspicious/noControlCharactersInRegex: taking them out is what this is for.
const UNSEEN = /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\u200b\u202a-\u202e\u2060-\u2069\ufeff]/g;

/** Several lines stay several lines. */
export function clean(text: string): string {
  return text.replace(/\r\n?/g, "\n").replace(UNSEEN, "").trim();
}

export function cleanLine(text: string): string {
  return clean(text).replace(/\s+/g, " ");
}

/** The address when it is a link one may open, else null. */
export function httpsLink(url: string): string | null {
  const link = webLink(url);
  return link?.startsWith("https:") ? link : null;
}

/** Some companies still have their jobs on plain http. */
export function webLink(url: string): string | null {
  const parsed = URL.canParse(url) ? new URL(url) : null;
  return parsed && /^https?:$/.test(parsed.protocol) ? parsed.href : null;
}

const SILENT = new Set(["script", "style", "head", "title", "template", "noscript", "svg"]);
const BLOCKS = new Set(
  "p div section article header footer main aside h1 h2 h3 h4 h5 h6 ul ol table blockquote pre hr dl figure".split(" "),
);
const LINES = new Set(["br", "tr", "dt", "dd"]);
const ENTITIES: Record<string, string> = {
  amp: "&",
  lt: "<",
  gt: ">",
  quot: '"',
  apos: "'",
  nbsp: " ",
  ndash: "–",
  mdash: "—",
  hellip: "...",
  lsquo: "‘",
  rsquo: "’",
  ldquo: "“",
  rdquo: "”",
  bull: "•",
  middot: "·",
  copy: "©",
  reg: "®",
  trade: "™",
  euro: "€",
  pound: "£",
};

/** Plain text with paragraphs and "- " bullets, from HTML or from text that is plain already. */
export function plainText(source: string): string {
  const text = /<\/?[a-z][^<>]*>/i.test(source) ? withoutTags(source) : source;
  return clean(text)
    .replace(/[^\S\n]+/g, " ")
    .replace(/^ ?[•·▪●◦‣*–-] +/gm, "- ")
    .replace(/ ?\n ?/g, "\n")
    .replace(/^-\n+/gm, "- ") // a bullet whose words were in a paragraph of their own
    .replace(/\n{2,}(?=- )/g, "\n") // one list, however far apart its lines were
    .replace(/\n{3,}/g, "\n\n")
    .replace(/^(?!- )(.+)\n(?=- )/gm, "$1\n\n")
    .trim();
}

/** Goes over the tags once, whatever they are, so that a hostile page costs no more than a long one. */
function withoutTags(html: string): string {
  let text = "";
  let silentUntil: string | null = null;
  let link: { url: string; from: number } | null = null;
  let at = 0;
  const say = (words: string) => {
    if (!silentUntil) text += entities(words).replace(/\s+/g, " ");
  };
  const source = withoutComments(html);
  for (const tag of source.matchAll(/<(\/?)([a-z][a-z0-9]*)\b([^<>]*)>|<![^<>]*>/gi)) {
    say(source.slice(at, tag.index));
    at = tag.index + tag[0].length;
    const name = tag[2]?.toLowerCase();
    if (!name) continue;
    const closes = tag[1] === "/";
    if (silentUntil) {
      if (closes && name === silentUntil) silentUntil = null;
    } else if (SILENT.has(name)) {
      if (!closes && !tag[3]?.endsWith("/")) silentUntil = name;
    } else if (name === "li") {
      if (!closes) text += "\n- ";
    } else if (BLOCKS.has(name)) text += "\n\n";
    else if (LINES.has(name)) text += "\n";
    else if (name === "td" || name === "th") text += " ";
    else if (name === "a" && !closes) {
      const address = /\bhref\s*=\s*["']?([^"'\s]+)/i.exec(tag[3] ?? "")?.[1];
      link = address ? { url: entities(address), from: text.length } : null;
    } else if (name === "a" && link) {
      const words = text.slice(link.from).trim();
      // An image's link has no words, and an address needs no second one behind it.
      if (words && httpsLink(link.url) && !bare(link.url).startsWith(bare(words))) text += ` (${link.url})`;
      link = null;
    }
  }
  say(source.slice(at));
  return text;
}

const bare = (address: string) => address.replace(/^https?:\/\/(www\.)?/i, "");

function withoutComments(html: string): string {
  let kept = "";
  let at = 0;
  for (;;) {
    const start = html.indexOf("<!--", at);
    if (start < 0) return kept + html.slice(at);
    kept += html.slice(at, start);
    const end = html.indexOf("-->", start);
    if (end < 0) return kept;
    at = end + 3;
  }
}

function entities(text: string): string {
  return text.replace(/&(#x[0-9a-f]{1,6}|#\d{1,7}|[a-z]{2,8});/gi, (whole, name: string) => {
    if (!name.startsWith("#")) return ENTITIES[name.toLowerCase()] ?? whole;
    const code = /^#x/i.test(name) ? Number.parseInt(name.slice(2), 16) : Number(name.slice(1));
    return code > 0 && code <= 0x10ffff && !(code >= 0xd800 && code < 0xe000) ? String.fromCodePoint(code) : "";
  });
}
