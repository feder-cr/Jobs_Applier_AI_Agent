//! The way out of this computer.

use reqwest::{Certificate, ClientBuilder, redirect, retry};
use std::env;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum CannotCall {
    #[error("the certificates in {0} cannot be read")]
    Certificates(String),
    #[error(transparent)]
    Client(#[from] reqwest::Error),
}

/// A client that trusts the certificates this program brings along, or those in the file that `SSL_CERT_FILE` names: a
/// company that looks into its connections has its own, and OpenSSL's programs find them the same way.
pub fn outside() -> Result<ClientBuilder, CannotCall> {
    // Refused when there is one already, and then it is this one.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let trusted = match env::var("SSL_CERT_FILE") {
        Ok(file) if !file.is_empty() => std::fs::read(&file)
            .ok()
            .and_then(|pem| Certificate::from_pem_bundle(&pem).ok())
            .filter(|found| !found.is_empty())
            .ok_or(CannotCall::Certificates(file))?,
        _ => webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .map(|certificate| Certificate::from_der(certificate))
            .collect::<Result<_, _>>()?,
    };
    Ok(reqwest::Client::builder()
        .tls_certs_only(trusted)
        .connect_timeout(Duration::from_secs(15))
        // It would carry the key to an address nobody looked at.
        .redirect(redirect::Policy::none())
        // Whoever calls knows what may be asked twice.
        .retry(retry::never()))
}
