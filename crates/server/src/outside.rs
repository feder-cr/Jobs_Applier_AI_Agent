//! The way out: one client for everyone the server calls.

use reqwest::{Certificate, Client, redirect, retry};

pub(crate) fn client() -> reqwest::Result<Client> {
    // Refused when there is one already, and then it is this one.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let trusted = webpki_root_certs::TLS_SERVER_ROOT_CERTS
        .iter()
        .map(|certificate| Certificate::from_der(certificate))
        .collect::<reqwest::Result<Vec<_>>>()?;
    Client::builder()
        .tls_certs_only(trusted)
        // It would carry a key to an address nobody looked at.
        .redirect(redirect::Policy::none())
        // Whoever calls knows what may be asked twice.
        .retry(retry::never())
        .user_agent("aihawk")
        .build()
}
