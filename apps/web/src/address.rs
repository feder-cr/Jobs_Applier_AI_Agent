//! What stands in an address after the question mark. The router undoes the `%26` of a value before it takes the query
//! apart at the `&` (Dioxus #5781), so in the addresses it reads, every `%` is written as `%25`.
//!
//! Nobody else has to know: an address from outside is put right by [`twice`] before the router sees it, on the server,
//! in the browser as the program starts, and after each step inside of the app.
//!
//! The site itself, "/", opens on the jobs, and is read as their address there as well. As two pages they would each begin
//! anew at the first filter.
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use rules::links::encoded;
use rules::next::HOME;
use std::convert::Infallible;
use std::fmt::{Display, Formatter, Result as Written};
use std::str::FromStr;

/// One value of a query, as it is meant.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Said(pub String);

impl Display for Said {
    fn fmt(&self, f: &mut Formatter<'_>) -> Written {
        f.write_str(&encoded(&self.0).replace('%', "%25"))
    }
}

impl FromStr for Said {
    type Err = Infallible;

    fn from_str(written: &str) -> Result<Self, Infallible> {
        Ok(Self(percent_decode_str(written).decode_utf8_lossy().into_owned()))
    }
}

/// A whole query without its question mark, as it was written: for a page that reads it itself.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Query(pub String);

impl Display for Query {
    fn fmt(&self, f: &mut Formatter<'_>) -> Written {
        const BARE: &AsciiSet = &CONTROLS.add(b' ').add(b'"').add(b'#').add(b'<').add(b'>');
        f.write_str(&utf8_percent_encode(&self.0, BARE).to_string().replace('%', "%25"))
    }
}

impl From<&str> for Query {
    fn from(read: &str) -> Self {
        Self(read.to_owned())
    }
}

/// An address as the router reads it right. None when it is one already.
pub fn twice(address: &str) -> Option<String> {
    let end = |of: &str, at: char| of.find(at).unwrap_or(of.len());
    let (asked, place) = address.split_at(end(address, '#'));
    let (path, query) = asked.split_at(end(asked, '?'));
    let is_right = !query.contains('+') && query.split('%').skip(1).all(|code| code.starts_with("25"));
    if is_right && path != "/" {
        return None;
    }
    let path = if path == "/" { HOME } else { path };
    // A form writes a blank as a plus.
    let query = match is_right {
        true => query.to_owned(),
        false => query.replace('+', "%20").replace('%', "%25"),
    };
    Some([path, &query, place].concat())
}

/// Where a part of the old start page is now. Links to it are still around, and no server sees the place after the `#`.
#[cfg(any(test, not(feature = "server")))]
pub fn moved(path: &str, place: &str) -> Option<String> {
    let is_moved = path == "/" && ["#how", "#price", "#questions"].contains(&place);
    is_moved.then(|| format!("/about{place}"))
}

/// The way back: the address as everyone else writes it.
pub fn once(address: &str) -> String {
    match address.split_once('?') {
        Some((path, query)) => format!("{path}?{}", query.replace("%25", "%")),
        None => address.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::Route;

    fn next(address: &str) -> String {
        match twice(address).as_deref().unwrap_or(address).parse() {
            Ok(Route::SignIn { next: Some(next) }) => next.0,
            _ => panic!("{address} is not the way to sign in"),
        }
    }

    #[test]
    fn a_value_arrives_as_it_was_meant_whoever_wrote_the_address() {
        for meant in [
            "/jobs",
            "/jobs?title=R%26D&place=Lyon",
            "/jobs?title=C%2B%2B#top",
            "/oauth/authorize?redirect_uri=https%3A%2F%2Fa.example%2F%3Fx%3D1%26y%3D2&state=100%25",
            "/jobs?title=Łódź",
        ] {
            let ours = Route::SignIn {
                next: Some(Said(meant.into())),
            }
            .to_string();
            assert_eq!(twice(&ours), None, "{ours} is right already");
            assert_eq!(next(&ours), meant);
            assert_eq!(next(&format!("/sign-in?next={}", encoded(meant))), meant);
        }
    }

    #[test]
    fn a_query_of_another_app_reaches_the_page_letter_by_letter() {
        let query = "client_id=x&redirect_uri=https%3A%2F%2Fa.example%2Fcb%3Fa%3D1%26b%3D2&state=a%2Bb%3D%3D";
        let address = format!("/oauth/authorize?{query}");
        let route: Route = twice(&address)
            .expect("it is not ours")
            .parse()
            .expect("there is such a page");
        assert_eq!(route, Route::Consent { query: query.into() });
        assert_eq!(twice(&route.to_string()), None);
        assert_eq!(once(&route.to_string()), address);
        // A form of another site writes its blanks as pluses.
        let Ok(Route::Jobs { query }) = twice("/jobs?title=Night+nurse").unwrap().parse() else {
            panic!("there is such a page")
        };
        assert_eq!(query.0, "title=Night%20nurse");
    }

    #[test]
    fn an_address_without_a_query_is_left_alone() {
        for plain in ["/jobs", "/applications/a%20b", "/start?step=details", "/about#price"] {
            assert_eq!(twice(plain), None);
            assert_eq!(once(plain), plain);
        }
    }

    #[test]
    fn an_old_link_to_the_price_still_leads_there() {
        for place in ["#how", "#price", "#questions"] {
            assert_eq!(moved("/", place), Some(format!("/about{place}")));
        }
        for (path, place) in [("/", ""), ("/", "#page"), ("/jobs", "#price")] {
            assert_eq!(moved(path, place), None, "{path}{place}");
        }
    }

    #[test]
    fn the_site_opens_on_the_jobs() {
        for (address, right) in [
            ("/", "/jobs"),
            ("/#page", "/jobs#page"),
            ("/?utm_source=a", "/jobs?utm_source=a"),
            ("/?title=Night+nurse#top", "/jobs?title=Night%2520nurse#top"),
        ] {
            assert_eq!(twice(address).as_deref(), Some(right));
            assert!(matches!(right.parse(), Ok(Route::Jobs { .. })));
            assert_eq!(twice(right), None);
        }
    }
}
