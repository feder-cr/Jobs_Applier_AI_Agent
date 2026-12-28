//! Reads the document an app publishes about itself. Whoever starts a sign-in chooses the address, so this is the one
//! place where the server goes where a stranger sends it, and it goes only to the public internet.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use http::{StatusCode, header};
use regex::Regex;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::{Certificate, Client, ClientBuilder, redirect, retry};
use serde_json::Value;
use store::log::{Facts, Failure, facts};
use tokio::net::lookup_host;
use url::{Host, Url};

const MOST_BYTES: usize = 20 * 1024;
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub(super) enum NotRead {
    /// A redirect too: it would lead somewhere nobody checked.
    #[error("The document answered {0}.")]
    Answered(StatusCode),
    #[error("The document is not JSON.")]
    NotJson,
    #[error("The document is too large.")]
    TooLarge,
    #[error("This name leads to a private address.")]
    Private,
    #[error("The document did not arrive.")]
    NoAnswer(#[source] reqwest::Error),
}

impl From<reqwest::Error> for NotRead {
    fn from(error: reqwest::Error) -> Self {
        let mut cause: Option<&dyn std::error::Error> = Some(&error);
        while let Some(one) = cause {
            if one.is::<NotPublic>() {
                return Self::Private;
            }
            cause = one.source();
        }
        Self::NoAnswer(error)
    }
}

impl Failure for NotRead {
    fn facts(&self) -> Facts {
        let (kind, status, timeout) = match self {
            Self::Answered(status) => ("document_refused", Some(status.as_u16().into()), None),
            Self::NotJson => ("document_not_json", None, None),
            Self::TooLarge => ("document_too_large", None, None),
            Self::Private => ("document_at_a_private_address", None, None),
            Self::NoAnswer(error) => ("document_did_not_arrive", None, Some(error.is_timeout().into())),
        };
        facts([("error", Some(kind.into())), ("status", status), ("timeout", timeout)])
    }
}

/// An address a document can be read from: https, a name with a dot, written the one way there is to write it.
pub(super) fn document_url(address: &str) -> Option<Url> {
    let url = Url::parse(address).ok()?;
    let Some(Host::Domain(name)) = url.host() else {
        return None;
    };
    let (_, last) = name.rsplit_once('.')?;
    let good = url.as_str() == address
        && address.len() <= 500
        && url.scheme() == "https"
        && url.path() != "/"
        && url.username().is_empty()
        && url.password().is_none()
        && !address.contains('#')
        // An IPv4 address ends in a digit.
        && last.starts_with(|letter: char| letter.is_ascii_lowercase())
        && last.bytes().all(|one| one.is_ascii_alphanumeric() || one == b'-');
    good.then_some(url)
}

/// The JSON at this address. `from` is [`public_only`], but for a test that asks this computer.
pub(super) async fn read_document(from: &Client, address: Url) -> Result<Value, NotRead> {
    static JSON: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?i-u:application/([\w.-]+\+)?json\b)").expect("the pattern is a constant"));
    let asked = from.get(address).header(header::ACCEPT, "application/json");
    let mut answer = asked.timeout(PATIENCE).send().await?;
    if answer.status() != StatusCode::OK {
        return Err(NotRead::Answered(answer.status()));
    }
    let kind = answer.headers().get(header::CONTENT_TYPE);
    if !kind.is_some_and(|kind| kind.to_str().is_ok_and(|kind| JSON.is_match(kind))) {
        return Err(NotRead::NotJson);
    }
    let mut read = Vec::new();
    while let Some(chunk) = answer.chunk().await? {
        read.extend_from_slice(&chunk);
        if read.len() > MOST_BYTES {
            return Err(NotRead::TooLarge);
        }
    }
    serde_json::from_slice(&read).map_err(|_| NotRead::NotJson)
}

/// A client that goes where it is sent, once, and nowhere from there.
fn straight() -> ClientBuilder {
    Client::builder()
        .redirect(redirect::Policy::none())
        .retry(retry::never())
        // It would look up the name in our place.
        .no_proxy()
}

/// The same for the public internet alone.
pub(super) fn public_only() -> reqwest::Result<Client> {
    let trusted = webpki_root_certs::TLS_SERVER_ROOT_CERTS
        .iter()
        .map(|certificate| Certificate::from_der(certificate))
        .collect::<reqwest::Result<Vec<_>>>()?;
    straight()
        .tls_certs_only(trusted)
        .dns_resolver(Arc::new(PublicNames))
        .https_only(true)
        .build()
}

/// Decides as the connection is made, so a name that answers with another address the second time gains nothing.
struct PublicNames;

#[derive(Debug, thiserror::Error)]
#[error("This name leads to a private address.")]
struct NotPublic;

impl Resolve for PublicNames {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> = lookup_host((name.as_str(), 0)).await?.collect();
            if !found.iter().all(|address| is_public(address.ip())) {
                return Err(NotPublic.into());
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

/// The networks that are not for everyone, and how many bits name each. Of IPv6 only 2000::/3 is the public internet:
/// in it are two ways to write an IPv4 address, and the addresses for documentation.
const NOT_PUBLIC_V4: [([u8; 4], u32); 14] = [
    ([0, 0, 0, 0], 8),
    ([10, 0, 0, 0], 8),
    ([100, 64, 0, 0], 10),
    ([127, 0, 0, 0], 8),
    ([169, 254, 0, 0], 16),
    ([172, 16, 0, 0], 12),
    ([192, 0, 0, 0], 24),
    ([192, 0, 2, 0], 24),
    ([192, 88, 99, 0], 24),
    ([192, 168, 0, 0], 16),
    ([198, 18, 0, 0], 15),
    ([198, 51, 100, 0], 24),
    ([203, 0, 113, 0], 24),
    ([224, 0, 0, 0], 3),
];
const PUBLIC_V6: (u128, u32) = (0x2000 << 112, 3);
const NOT_PUBLIC_V6: [(u128, u32); 3] = [(0x2001 << 112, 32), (0x2002 << 112, 16), (0x2001_0db8 << 96, 32)];

fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => !NOT_PUBLIC_V4
            .iter()
            .any(|(network, bits)| (u32::from_be_bytes(*network) ^ address.to_bits()) >> (32 - bits) == 0),
        IpAddr::V6(address) => {
            let is_in = |(network, bits): &(u128, u32)| (network ^ address.to_bits()) >> (128 - bits) == 0;
            is_in(&PUBLIC_V6) && !NOT_PUBLIC_V6.iter().any(is_in)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future::pending;
    use std::time::Instant;

    use axum::body::{Body, Bytes};
    use axum::response::{IntoResponse, Response};

    use super::*;
    use crate::testing::Company;

    /// Reads from this computer, in place of the https one that the address of a document names.
    async fn read(answer: impl Fn() -> Response + Clone + Send + Sync + 'static) -> (Result<Value, NotRead>, usize) {
        let company = Company::new(move |_| std::future::ready(answer())).await;
        let client = straight().build().unwrap();
        let read = read_document(&client, company.url.clone()).await;
        (read, company.heard().len())
    }

    const JSON: [(header::HeaderName, &str); 1] = [(header::CONTENT_TYPE, "application/json")];

    #[tokio::test]
    async fn a_document_is_read_when_it_is_a_short_json_answer() {
        let (read, _) = read(|| (JSON, r#"{"client_name":"An app"}"#).into_response()).await;
        assert_eq!(read.unwrap(), serde_json::json!({ "client_name": "An app" }));
    }

    #[tokio::test]
    async fn a_redirect_is_not_followed() {
        let elsewhere = || (StatusCode::FOUND, [(header::LOCATION, "/elsewhere")]).into_response();
        let (read, asked) = read(elsewhere).await;
        assert!(matches!(read, Err(NotRead::Answered(StatusCode::FOUND))), "{read:?}");
        assert_eq!(asked, 1);
    }

    #[tokio::test]
    async fn a_page_a_broken_document_and_an_endless_one_are_refused() {
        let page = || ([(header::CONTENT_TYPE, "text/html")], "{}").into_response();
        assert!(matches!(read(page).await.0, Err(NotRead::NotJson)));
        assert!(matches!(
            read(|| (JSON, "{").into_response()).await.0,
            Err(NotRead::NotJson)
        ));
        let endless = || {
            let more = futures_util::stream::repeat_with(|| Ok::<_, std::io::Error>(Bytes::from(vec![b' '; 8 * 1024])));
            (JSON, Body::from_stream(more)).into_response()
        };
        assert!(matches!(read(endless).await.0, Err(NotRead::TooLarge)));
        for kind in ["application/json; charset=utf-8", "Application/Client-Metadata+JSON"] {
            let (read, _) = read(move || ([(header::CONTENT_TYPE, kind)], "{}").into_response()).await;
            assert!(read.is_ok(), "{kind}");
        }
    }

    /// The five seconds are for all of it, and not only until the answer begins.
    #[tokio::test]
    async fn a_server_that_takes_too_long_is_left() {
        let begun = || {
            let first = futures_util::stream::iter([Ok::<_, std::io::Error>(Bytes::from("{"))]);
            let never = futures_util::stream::once(pending());
            (JSON, Body::from_stream(futures_util::StreamExt::chain(first, never))).into_response()
        };
        let start = Instant::now();
        let (read, _) = read(begun).await;
        assert!(
            matches!(&read, Err(NotRead::NoAnswer(error)) if error.is_timeout()),
            "{read:?}"
        );
        assert!((4..=7).contains(&start.elapsed().as_secs()));
    }

    #[tokio::test]
    async fn a_name_that_leads_to_this_computer_is_not_connected_to() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        // Every computer answers for localhost by itself, so this asks nobody.
        let here = "https://localhost/client.json".parse().unwrap();
        let read = read_document(&public_only().unwrap(), here).await;
        assert!(matches!(read, Err(NotRead::Private)), "{read:?}");
    }

    #[test]
    fn only_addresses_of_the_public_internet_are_public() {
        let wrong = |addresses: &[&'static str], public: bool| -> Vec<&'static str> {
            let as_it_should = |address: &&str| is_public(address.parse().unwrap()) == public;
            addresses
                .iter()
                .filter(|address| !as_it_should(address))
                .copied()
                .collect()
        };
        let public = [
            "8.8.8.8",
            "104.18.2.1",
            "172.32.0.1",
            "100.128.0.1",
            "223.255.255.255",
            "2606:4700::1",
        ];
        assert_eq!(wrong(&public, true), Vec::<&str>::new());
        let private = [
            "0.0.0.0",
            "10.1.2.3",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "192.0.0.8",
            "192.0.2.1",
            "192.88.99.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.51.100.1",
            "203.0.113.7",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "::ffff:8.8.8.8",
            "64:ff9b::a00:1",
            "fc00::1",
            "fe80::1",
            "ff02::1",
            "2001:db8::1",
            "2001::1",
            "2002:7f00:1::",
        ];
        assert_eq!(wrong(&private, false), Vec::<&str>::new());
    }

    #[test]
    fn a_client_id_is_an_address_only_when_it_is_https_and_written_one_way() {
        assert!(document_url("https://app.example.com/oauth/client.json").is_some());
        for address in [
            "http://app.example.com/client.json",
            "https://app.example.com",
            "https://app.example.com/",
            "https://app.example.com/a/../client.json",
            "https://APP.example.com/client.json",
            "https://app.example.com:443/client.json",
            "https://app.example.com/client.json#here",
            "https://jane@app.example.com/client.json",
            "https://127.0.0.1/client.json",
            "https://[::1]/client.json",
            "https://localhost/client.json",
            &format!("https://app.example.com/{}", "a".repeat(500)),
        ] {
            assert!(document_url(address).is_none(), "{address}");
        }
    }
}
