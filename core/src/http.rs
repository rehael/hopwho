//! HTTPS GET of a JSON document.

use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

pub enum Error {
    /// The server answered with this HTTP status.
    Status(u16),
    Other(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(code) => write!(f, "HTTP {code}"),
            Self::Other(text) => text.fmt(f),
        }
    }
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        // The certificate store of the OS: it also trusts the root of a company's TLS
        // inspection, which a bundled list of public roots would reject.
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(12)))
            .user_agent(concat!("hopwho/", env!("CARGO_PKG_VERSION")))
            .tls_config(tls)
            .build()
            .into()
    })
}

pub fn json(url: &str, accept: &str) -> Result<Value, Error> {
    let mut response = agent()
        .get(url)
        .header("Accept", accept)
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => Error::Status(code),
            other => Error::Other(other.to_string()),
        })?;
    response
        .body_mut()
        .read_json()
        .map_err(|e| Error::Other(e.to_string()))
}
