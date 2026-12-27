//! Text that employers wrote, made safe to show in a page, a terminal or an agent: no markup, no control characters.
use std::sync::LazyLock;

use regex::{Captures, Regex};
use url::Url;

macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).expect("the pattern is a constant"));
    };
}

// The blanks of `contract::is_blank`.
pattern!(SPACES, r"[\s\x{feff}&&[^\x{85}]]+");
pattern!(SPACES_IN_LINE, r"[^\S\n]+");
pattern!(TAGGED, r"(?i-u:</?[a-z])[^<>]*>");
// Goes on after a name only where the name ends: `<my_tag>` is no `<my>`.
pattern!(TAG, r"<(/?)((?i-u:[a-z][a-z0-9]*))(?-u:\b)([^<>]*)>|<![^<>]*>");
pattern!(HREF, r#"(?i-u:\bhref)\s*=\s*["']?([^"'\s]+)"#);
pattern!(ENTITY, r"&(?i-u:(#x[0-9a-f]{1,6}|#[0-9]{1,7}|[a-z]{2,8}));");
pattern!(BULLET, r"(?m)^ ?[•·▪●◦‣*–-] +");
pattern!(AROUND_BREAK, r" ?\n ?");
pattern!(LONE_BULLET, r"(?m)^-\n+");
pattern!(LOOSE_LIST, r"\n{2,}- ");
pattern!(WIDE_GAP, r"\n{3,}");

/// Control characters, which can move a terminal's cursor, and the ones that turn the direction of the text around them.
fn unseen(one: char) -> bool {
    matches!(one, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{200b}'
        | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// Several lines stay several lines.
pub fn clean(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    text.replace(unseen, "").trim().to_owned()
}

pub fn clean_line(text: &str) -> String {
    SPACES.replace_all(&clean(text), " ").into_owned()
}

/// The address when it is a link one may open.
pub fn https_link(address: &str) -> Option<String> {
    web_link(address).filter(|link| link.starts_with("https:"))
}

/// Some companies still have their jobs on plain http.
pub fn web_link(address: &str) -> Option<String> {
    Url::parse(address)
        .ok()
        .filter(|link| matches!(link.scheme(), "http" | "https"))
        .map(Url::into)
}

/// Plain text with paragraphs and "- " bullets, from HTML or from text that is plain already.
pub fn plain_text(source: &str) -> String {
    let text = clean(&if TAGGED.is_match(source) {
        without_tags(source)
    } else {
        source.to_owned()
    });
    let text = SPACES_IN_LINE.replace_all(&text, " ");
    let text = BULLET.replace_all(&text, "- ");
    let text = AROUND_BREAK.replace_all(&text, "\n");
    let text = LONE_BULLET.replace_all(&text, "- "); // a bullet whose words were in a paragraph of their own
    let text = LOOSE_LIST.replace_all(&text, "\n- "); // one list, however far apart its lines were
    let text = WIDE_GAP.replace_all(&text, "\n\n");
    let mut spaced = String::with_capacity(text.len());
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        spaced.push_str(line);
        let Some(next) = lines.peek() else { break };
        let list_begins = !line.is_empty() && !line.starts_with("- ") && next.starts_with("- ");
        spaced.push_str(if list_begins { "\n\n" } else { "\n" });
    }
    spaced.trim().to_owned()
}

/// Goes over the tags once, whatever they are, so that a hostile page costs no more than a long one.
fn without_tags(html: &str) -> String {
    let source = without_comments(html);
    let mut text = String::with_capacity(source.len());
    let mut silent_until: Option<String> = None;
    let mut link: Option<(String, usize)> = None;
    let mut at = 0;
    let say = |text: &mut String, words: &str| text.push_str(&SPACES.replace_all(&entities(words), " "));
    for tag in TAG.captures_iter(&source) {
        let whole = tag.get_match();
        if silent_until.is_none() {
            say(&mut text, &source[at..whole.start()]);
        }
        at = whole.end();
        let Some(name) = tag.get(2).map(|name| name.as_str().to_ascii_lowercase()) else {
            continue;
        };
        let closes = &tag[1] == "/";
        if let Some(end) = &silent_until {
            if closes && name == *end {
                silent_until = None;
            }
            continue;
        }
        match name.as_str() {
            "script" | "style" | "head" | "title" | "template" | "noscript" | "svg" => {
                if !closes && !tag[3].ends_with('/') {
                    silent_until = Some(name);
                }
            }
            "li" if closes => {}
            "li" => text.push_str("\n- "),
            "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "aside" | "h1" | "h2" | "h3"
            | "h4" | "h5" | "h6" | "ul" | "ol" | "table" | "blockquote" | "pre" | "hr" | "dl" | "figure" => {
                text.push_str("\n\n");
            }
            "br" | "tr" | "dt" | "dd" => text.push('\n'),
            "td" | "th" => text.push(' '),
            "a" if !closes => {
                link = HREF
                    .captures(&tag[3])
                    .map(|address| (entities(&address[1]), text.len()))
            }
            "a" => {
                if let Some((address, from)) = link.take() {
                    let words = text[from..].trim();
                    // An image's link has no words, and an address needs no second one behind it.
                    if !words.is_empty() && https_link(&address).is_some() && !bare(&address).starts_with(bare(words)) {
                        text.push_str(&format!(" ({address})"));
                    }
                }
            }
            _ => {}
        }
    }
    if silent_until.is_none() {
        say(&mut text, &source[at..]);
    }
    text
}

/// An address without what goes without saying.
fn bare(address: &str) -> &str {
    pattern!(SCHEME, r"^(?i-u:https?)://(?i-u:www\.)?");
    &address[SCHEME.find(address).map_or(0, |scheme| scheme.end())..]
}

fn without_comments(html: &str) -> String {
    let mut kept = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<!--") {
        kept.push_str(&rest[..start]);
        let Some(end) = rest[start..].find("-->") else {
            return kept;
        };
        rest = &rest[start + end + "-->".len()..];
    }
    kept + rest
}

fn entities(text: &str) -> String {
    let read = |entity: &Captures| {
        let name = &entity[1];
        let Some(code) = name.strip_prefix('#') else {
            return named(&name.to_ascii_lowercase()).unwrap_or(&entity[0]).to_owned();
        };
        let code = match code.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => code.parse(),
        };
        code.ok()
            .filter(|code| *code > 0)
            .and_then(char::from_u32)
            .map(String::from)
            .unwrap_or_default()
    };
    ENTITY.replace_all(text, read).into_owned()
}

fn named(entity: &str) -> Option<&'static str> {
    Some(match entity {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "ndash" => "–",
        "mdash" => "—",
        "hellip" => "...",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "bull" => "•",
        "middot" => "·",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "euro" => "€",
        "pound" => "£",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_and_turned_text_are_taken_out_lines_and_other_languages_stay() {
        assert_eq!(
            clean(" Clear\u{1b}[2J screen\u{7}\r\nnext\tline "),
            "Clear[2J screen\nnext\tline"
        );
        assert_eq!(clean_line("Pay\u{202e} 000,1\u{202c}\n a  week"), "Pay 000,1 a week");
        assert_eq!(clean("مرحبا 👩‍💻 São Paulo"), "مرحبا 👩‍💻 São Paulo");
    }

    #[test]
    fn only_https_links_are_links() {
        assert_eq!(
            https_link("https://example.com/terms").as_deref(),
            Some("https://example.com/terms")
        );
        for address in [
            "http://example.com",
            "javascript:alert(1)",
            "data:text/html,x",
            "//example.com",
            "",
        ] {
            assert_eq!(https_link(address), None, "{address}");
        }
        assert_eq!(web_link("javascript:alert(1)"), None);
        assert_eq!(web_link("http://example.com").as_deref(), Some("http://example.com/"));
    }

    #[test]
    fn a_jobs_html_reads_as_paragraphs_and_bullets() {
        let html = r#"<html><head><title>x</title><style>p{color:red}</style></head><body><h2>About&nbsp;us</h2>
    <p>We bake   bread &amp; <b>cakes</b>.<br>Every day.</p><!-- <p>old</p> -->
    <ul><li>Flour</li><li><p>Water &#8211; cold</p></li></ul><script>alert("<p>no</p>")</script>
    <p>Read <a href="https://example.com/more">more</a> or <a href="javascript:x">less</a>.</p></body></html>"#;
        assert_eq!(
            plain_text(html),
            "About us\n\nWe bake bread & cakes.\nEvery day.\n\n- Flour\n- Water – cold\n\n\
             Read more (https://example.com/more) or less."
        );
    }

    #[test]
    fn what_is_odd_in_html_is_read_as_the_other_version_reads_it() {
        for (html, text) in [
            ("a<!-->b<b>c</b>", "abc"),
            ("a<!--b<b>c</b>", "a"),
            ("<p>&#x41;&#0;&#xD800;&nope;&AMP;</p>", "A&nope;&"),
            ("<p>1 <my_tag> 2</p>", "1 <my_tag> 2"),
            ("<svg/>x<svg>y</svg><b>z</b>", "xz"),
            (r#"<a href="https://www.example.com/a">example.com</a>"#, "example.com"),
            (r#"<a href=https://example.com/a><img></a>x"#, "x"),
            ("<dt>K</dt><td>a</td><td>b</td>", "K\na b"),
            ("<b>New</b>\u{feff}York<i>x\u{85}y</i>", "New Yorkxy"),
        ] {
            assert_eq!(plain_text(html), text, "{html}");
        }
    }

    #[test]
    fn plain_text_stays_as_it_is_with_one_kind_of_bullet() {
        assert_eq!(
            plain_text("What you do\n\n• Bake\n• Sell\n\n\n\nWe pay 5 < 6"),
            "What you do\n\n- Bake\n- Sell\n\nWe pay 5 < 6"
        );
        assert_eq!(
            plain_text("Tasks:\n- One\n- Two\nThen rest"),
            "Tasks:\n\n- One\n- Two\nThen rest"
        );
        assert_eq!(
            plain_text("You bring\n- Flour\n\n- Water\n\n\n\n- Salt\n\nWe pay"),
            "You bring\n\n- Flour\n- Water\n- Salt\n\nWe pay"
        );
    }

    #[test]
    fn a_page_made_to_be_slow_is_not() {
        let started = std::time::Instant::now();
        for piece in ["<", "<p", "<!--", "<script>", "&#", "- \n", "<a href=", "\n \n"] {
            plain_text(&piece.repeat(200_000));
        }
        assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    }
}
