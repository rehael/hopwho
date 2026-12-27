//! Lookups behind hopwho: what an IP address, a domain or a URL is. Everything here blocks; the
//! callers run it on their own threads.

pub mod asn;
pub mod dns;
mod http;
pub mod rdap;
pub mod report;
pub mod special;
pub mod target;
pub mod trace;
pub mod verdict;
pub mod whois;

pub use report::{Report, gather};
pub use target::Target;

pub const NAME: &str = "hopwho";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
