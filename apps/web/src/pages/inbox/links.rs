//! The links in the text of a mail. What companies write is text here and nothing else, and only an address that begins
//! with https:// can be pressed.

const SECURE: &str = "https://";

#[derive(Debug, PartialEq)]
pub enum Part<'a> {
    Text(&'a str),
    Link(&'a str),
}

/// The address at the beginning of a text, without the point or the bracket that belongs to the sentence around it.
fn address(text: &str) -> Option<&str> {
    let is_over = |one: char| one.is_whitespace() || "<>\"')]".contains(one);
    let end = text.find(is_over).unwrap_or(text.len());
    let address = text[..end].trim_end_matches(['.', ',', ';', ':']);
    (address.len() > SECURE.len()).then_some(address)
}

pub fn parts(text: &str) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    // Where the text begins that is in no part yet, and from where on a link is looked for.
    let (mut begin, mut from) = (0, 0);
    while let Some(at) = text[from..].find(SECURE).map(|at| from + at) {
        let Some(link) = address(&text[at..]) else {
            from = at + SECURE.len();
            continue;
        };
        if at > begin {
            parts.push(Part::Text(&text[begin..at]));
        }
        parts.push(Part::Link(link));
        begin = at + link.len();
        from = begin;
    }
    if begin < text.len() {
        parts.push(Part::Text(&text[begin..]));
    }
    parts
}

/// Who a link leads to, as a browser reads it: what stands before an @ is no part of the host, and a slash too many is
/// passed over.
pub fn host(link: &str) -> &str {
    let link = link
        .strip_prefix(SECURE)
        .unwrap_or(link)
        .trim_start_matches(['/', '\\']);
    let end = link.find(['/', '?', '#', '\\']).unwrap_or(link.len());
    link[..end].rsplit('@').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Part::{Link, Text};

    #[test]
    fn only_secure_addresses_become_links_and_the_point_after_one_stays_text() {
        assert_eq!(
            parts("Pick a time (https://crust.example/book?a=1&b=2). Or http://crust.example, or javascript:alert(1)"),
            [
                Text("Pick a time ("),
                Link("https://crust.example/book?a=1&b=2"),
                Text("). Or http://crust.example, or javascript:alert(1)"),
            ]
        );
        assert_eq!(
            parts("https://a.example\nhttps://b.example/ü."),
            [
                Link("https://a.example"),
                Text("\n"),
                Link("https://b.example/ü"),
                Text("."),
            ]
        );
        assert_eq!(parts("https:// nothing"), [Text("https:// nothing")]);
        assert_eq!(parts(""), []);
    }

    #[test]
    fn the_host_is_the_one_the_browser_goes_to() {
        assert_eq!(
            host("https://careers.kestrel.example/book/ada"),
            "careers.kestrel.example"
        );
        assert_eq!(host("https://kestrel.example@elsewhere.example/x"), "elsewhere.example");
        assert_eq!(host("https://elsewhere.example\\@kestrel.example"), "elsewhere.example");
        assert_eq!(host("https://a.example?to=b.example/@c"), "a.example");
        assert_eq!(
            host("https:///\\elsewhere.example/kestrel.example"),
            "elsewhere.example"
        );
    }
}
