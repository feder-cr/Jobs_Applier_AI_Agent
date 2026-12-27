//! Whether a change was asked for by one of our own pages.

use url::Url;

/// `header` gives a header of the request by its name. One that does not say where it comes from is refused.
pub fn same_origin<'a>(header: impl Fn(&str) -> Option<&'a str>) -> bool {
    let site = header("sec-fetch-site").is_none_or(|site| site.is_empty() || site == "same-origin");
    // Behind a platform, the host is the one the visitor asked for.
    let forwarded = header("x-forwarded-host")
        .and_then(|hosts| hosts.split(',').next())
        .map(str::trim);
    let host = forwarded.filter(|host| !host.is_empty()).or_else(|| header("host"));
    let origin = header("origin").and_then(|origin| Url::parse(origin).ok());
    let (Some(host), Some(origin)) = (host, origin) else {
        return false;
    };
    let from = &origin[url::Position::BeforeHost..url::Position::AfterPort];
    site && !from.is_empty() && from == host.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: (&str, &str) = ("host", "aihawk.example.com");
    const OURS: (&str, &str) = ("origin", "https://aihawk.example.com");

    fn from(headers: &[(&str, &'static str)]) -> bool {
        same_origin(|name| headers.iter().find(|(one, _)| *one == name).map(|(_, value)| *value))
    }

    #[test]
    fn our_own_page_may_change_things() {
        assert!(from(&[HOST, OURS]));
        assert!(from(&[HOST, OURS, ("sec-fetch-site", "same-origin")]));
        assert!(from(&[("host", "LOCALHOST:3000"), ("origin", "http://localhost:3000")]));
    }

    #[test]
    fn behind_a_platform_the_host_is_the_one_the_visitor_asked_for() {
        let behind = [
            ("host", "internal:3000"),
            ("x-forwarded-host", "aihawk.example.com, proxy"),
        ];
        assert!(from(&[behind[0], behind[1], OURS]));
        assert!(!from(&[behind[0], behind[1], ("origin", "https://internal:3000")]));
    }

    #[test]
    fn every_other_page_may_not() {
        let others = [
            "https://evil.example",
            "https://aihawk.example.com.evil.example",
            "https://evil.aihawk.example.com",
            "https://aihawk.example.com:8443",
            "null",
            "aihawk.example.com",
        ];
        for origin in others {
            assert!(!from(&[HOST, ("origin", origin)]), "{origin}");
        }
        for site in ["cross-site", "same-site"] {
            assert!(!from(&[HOST, OURS, ("sec-fetch-site", site)]), "{site}");
        }
    }

    #[test]
    fn a_request_that_does_not_say_where_it_comes_from_may_not_either() {
        assert!(!from(&[HOST]));
        assert!(!from(&[OURS]));
        assert!(!from(&[("host", ""), ("origin", "data:text/html,x")]));
    }
}
