//! DNS questions, asked through the resolver the user picked.

mod system;
mod wire;

pub use hickory_proto::rr::RecordType;
use std::net::{IpAddr, Ipv4Addr};

/// Who answers the questions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolver {
    /// The resolver of the OS, with its cache, hosts file and per-domain rules.
    System,
    /// The first DNS server of the active network adapter, asked directly.
    First,
    /// A public resolver, asked directly.
    Server { label: &'static str, addr: IpAddr },
}

impl Resolver {
    pub const CLOUDFLARE: Self = Self::Server {
        label: "Cloudflare",
        addr: IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
    };
    pub const OPENDNS: Self = Self::Server {
        label: "OpenDNS",
        addr: IpAddr::V4(Ipv4Addr::new(208, 67, 222, 222)),
    };
    pub const GOOGLE: Self = Self::Server {
        label: "Google",
        addr: IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
    };

    /// Every choice, in the order the user sees them.
    pub fn all() -> [Self; 5] {
        [
            Self::System,
            Self::First,
            Self::CLOUDFLARE,
            Self::OPENDNS,
            Self::GOOGLE,
        ]
    }

    /// The short name of the choice, as the settings file and the window spell it.
    pub fn key(&self) -> &'static str {
        match self {
            Self::System => "system",
            Self::First => "first",
            Self::Server { label, .. } => label,
        }
    }

    /// The choice with that short name, whatever its case.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::all()
            .into_iter()
            .find(|r| r.key().eq_ignore_ascii_case(key.trim()))
    }

    pub fn label(&self) -> String {
        match self {
            Self::System => "system resolver".into(),
            Self::First => match system::first_server() {
                Some(addr) => format!("first DNS server ({addr})"),
                None => "first DNS server (none found)".into(),
            },
            Self::Server { label, addr } => format!("{label} ({addr})"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// Owner name without the trailing dot.
    pub name: String,
    /// `A`, `MX` and so on.
    pub kind: String,
    pub ttl: u32,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Records(Vec<Record>),
    /// The name exists and has no record of this type.
    NoData,
    /// The name does not exist.
    NoName,
    Failed(String),
}

impl Outcome {
    pub fn records(self) -> Vec<Record> {
        match self {
            Self::Records(records) => records,
            _ => Vec::new(),
        }
    }
}

/// Asks `resolver` for the records of `kind` at `name`. The answer keeps the CNAME chain.
pub fn query(resolver: &Resolver, name: &str, kind: RecordType) -> Outcome {
    let direct = |server: Option<IpAddr>| match server {
        Some(server) => wire::query(server, name, kind),
        None => Outcome::Failed("no DNS server is configured on this machine".into()),
    };
    match resolver {
        // The OS answers the common types; the rest goes to its first server.
        Resolver::System => {
            system::query(name, kind).unwrap_or_else(|| direct(system::first_server()))
        }
        Resolver::First => direct(system::first_server()),
        Resolver::Server { addr, .. } => direct(Some(*addr)),
    }
}

/// An SOA record as one line. The administrator's mailbox is written with a dot in DNS.
pub(crate) fn soa(primary: &str, admin: &str, serial: u32) -> String {
    let admin = admin.replacen('.', "@", 1);
    format!("primary {primary} · admin {admin} · serial {serial}")
}

/// The values of the records of `kind` in the answer, without the CNAME chain.
pub fn values(resolver: &Resolver, name: &str, kind: RecordType) -> Vec<String> {
    let kind_name = kind.to_string();
    query(resolver, name, kind)
        .records()
        .into_iter()
        .filter(|r| r.kind == kind_name)
        .map(|r| r.value)
        .collect()
}

/// The name that holds the PTR records of `ip`.
pub fn reverse_name(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, d] = ip.octets();
            format!("{d}.{c}.{b}.{a}.in-addr.arpa")
        }
        IpAddr::V6(ip) => format!("{}.ip6.arpa", nibbles(ip)),
    }
}

/// The hex digits of `ip`, last first, separated by dots.
pub(crate) fn nibbles(ip: std::net::Ipv6Addr) -> String {
    let hex: Vec<String> = ip
        .octets()
        .iter()
        .rev()
        .flat_map(|b| [b & 0x0f, b >> 4])
        .map(|n| format!("{n:x}"))
        .collect();
    hex.join(".")
}

/// The reverse names of `ip`, without trailing dots.
pub fn reverse(resolver: &Resolver, ip: IpAddr) -> Vec<String> {
    values(resolver, &reverse_name(ip), RecordType::PTR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_names() {
        assert_eq!(
            reverse_name("188.146.10.20".parse().unwrap()),
            "20.10.146.188.in-addr.arpa"
        );
        assert_eq!(
            reverse_name("2001:db8::1".parse().unwrap()),
            "1.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa"
        );
    }
}
