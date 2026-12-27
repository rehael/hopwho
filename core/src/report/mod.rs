//! Everything about one target, gathered in one go and laid out as sections of rows.

mod render;
mod sections;

use crate::asn::{self, Origin};
use crate::dns::{self, Outcome, Record, RecordType, Resolver};
use crate::rdap::{self, Registration};
use crate::target::Target;
use crate::verdict::{self, IpFacts, IpVerdict};
use crate::whois;
use std::net::IpAddr;
use std::thread;

/// Record types asked at a host name, in the order they are shown. The CNAME chain comes
/// back with the A answer.
const KINDS: [RecordType; 8] = [
    RecordType::A,
    RecordType::AAAA,
    RecordType::NS,
    RecordType::SOA,
    RecordType::MX,
    RecordType::TXT,
    RecordType::CAA,
    RecordType::DS,
];
/// What is asked at the registrable domain when the target is a name inside it.
const ZONE_KINDS: [RecordType; 4] = [
    RecordType::NS,
    RecordType::SOA,
    RecordType::MX,
    RecordType::DS,
];
const SHOWN: [&str; 9] = ["CNAME", "A", "AAAA", "NS", "SOA", "MX", "TXT", "CAA", "DS"];
/// Addresses of one name that are looked up; a name with more gets a note.
const ADDRESSES: usize = 6;

#[derive(Clone, Debug)]
pub struct Report {
    pub target: Target,
    /// Who answered the DNS questions.
    pub resolver: String,
    /// The line that says what the target is.
    pub verdict: String,
    pub records: Vec<Record>,
    pub addresses: Vec<Address>,
    /// Registration of the domain; `None` for an address, whose registration is in
    /// `addresses`.
    pub registration: Option<Result<Registration, String>>,
    /// The registrable domain the registration is of.
    pub domain: String,
    pub notes: Vec<String>,
    /// False when nothing at all was found.
    pub found: bool,
}

#[derive(Clone, Debug)]
pub struct Address {
    pub ip: IpAddr,
    pub reverse: Vec<String>,
    pub origin: Option<Origin>,
    /// The registry's network record; `None` when it was not asked for.
    pub registration: Option<Result<Registration, String>>,
    pub verdict: IpVerdict,
}

/// One block of the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// A label and its value.
    Pair(String, String),
    /// Text across the whole width.
    Line(String),
}

impl Report {
    pub fn sections(&self) -> Vec<Section> {
        sections::of(self)
    }

    /// Plain text for a terminal or a ticket.
    pub fn text(&self) -> String {
        render::text(self)
    }

    pub fn markdown(&self) -> String {
        render::markdown(self)
    }
}

/// Looks `target` up. Blocks for as long as the slowest source takes.
pub fn gather(target: &Target, resolver: &Resolver) -> Report {
    match target {
        Target::Ip(ip) => gather_ip(target, *ip, resolver),
        Target::Host(host) => gather_host(target, host, resolver),
    }
}

fn gather_ip(target: &Target, ip: IpAddr, resolver: &Resolver) -> Report {
    let address = address(resolver, ip, true);
    let mut notes = Vec::new();
    note_address(&address, false, &mut notes);
    let found = address.verdict.special.is_some()
        || !address.reverse.is_empty()
        || address.origin.is_some()
        || matches!(address.registration, Some(Ok(_)));
    Report {
        target: target.clone(),
        resolver: resolver.label(),
        verdict: address.verdict.to_string(),
        records: Vec::new(),
        addresses: vec![address],
        registration: None,
        domain: String::new(),
        notes,
        found,
    }
}

fn gather_host(target: &Target, host: &str, resolver: &Resolver) -> Report {
    // A name with no public suffix, such as `localhost`, has no registration to look up.
    let domain = psl::domain_str(host).map(str::to_owned);
    let zone = domain.as_deref().filter(|domain| *domain != host);
    let questions: Vec<(&str, RecordType)> = KINDS
        .iter()
        .map(|kind| (host, *kind))
        .chain(
            zone.into_iter()
                .flat_map(|zone| ZONE_KINDS.iter().map(move |kind| (zone, *kind))),
        )
        .collect();
    let (mut answers, registration) = thread::scope(|scope| {
        let handles: Vec<_> = questions
            .iter()
            .map(|(name, kind)| scope.spawn(move || dns::query(resolver, name, *kind)))
            .collect();
        let registration = domain
            .as_deref()
            .map(|domain| scope.spawn(move || register(domain)));
        let answers: Vec<Outcome> = handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or(Outcome::Failed("a lookup crashed".into()))
            })
            .collect();
        (answers, registration.and_then(|h| h.join().ok()))
    });
    let zone_answers = answers.split_off(KINDS.len());

    let mut notes = Vec::new();
    let missing = answers.first() == Some(&Outcome::NoName);
    let mut records: Vec<Record> = Vec::new();
    let owns = |records: &[Record], kind: &str| records.iter().any(|r| r.kind == kind);
    for outcome in answers {
        merge(&mut records, outcome, &mut notes);
    }
    // The zone's own records matter when the name has none: who runs DNS and mail for it.
    for (outcome, kind) in zone_answers.into_iter().zip(ZONE_KINDS) {
        if !owns(&records, &kind.to_string()) {
            merge(&mut records, outcome, &mut notes);
        }
    }
    records.sort_by_cached_key(|r| {
        let kind = SHOWN
            .iter()
            .position(|k| *k == r.kind)
            .unwrap_or(SHOWN.len());
        // An alias chain keeps the order it was answered in. Mail servers go by preference,
        // the rest by value, so that two runs print the same report.
        let (rank, value) = match r.kind.as_str() {
            "CNAME" => (0, String::new()),
            "MX" => (
                r.value
                    .split(' ')
                    .next()
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(0),
                r.value.clone(),
            ),
            _ => (0, r.value.clone()),
        };
        (kind, r.name != host, rank, value)
    });

    let mut ips: Vec<IpAddr> = records
        .iter()
        .filter(|r| r.kind == "A" || r.kind == "AAAA")
        .filter_map(|r| r.value.parse().ok())
        .collect();
    ips.dedup();
    if ips.len() > ADDRESSES {
        notes.push(format!(
            "The name has {} addresses; the first {ADDRESSES} are looked up.",
            ips.len()
        ));
        ips.truncate(ADDRESSES);
    }
    // The registry is asked about the first address of each family: the others of one name
    // are nearly always in the same network, and registries limit how often they are asked.
    let first_v6 = ips.iter().position(IpAddr::is_ipv6);
    let addresses: Vec<Address> = thread::scope(|scope| {
        let handles: Vec<_> = ips
            .iter()
            .enumerate()
            .map(|(i, ip)| {
                let full = i == 0 || Some(i) == first_v6;
                scope.spawn(move || address(resolver, *ip, full))
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    for address in &addresses {
        note_address(address, true, &mut notes);
    }

    let registered = registration.as_ref().and_then(|r| r.as_ref().ok());
    let mut verdict = verdict::host(
        host,
        &records,
        addresses.first().map(|a| &a.verdict),
        registered,
    );
    if missing {
        verdict = "the name does not exist in DNS".into();
    } else if verdict.is_empty() {
        verdict = "the name exists and has no address".into();
    }
    let found = !records.is_empty() || registered.is_some();
    Report {
        target: target.clone(),
        resolver: resolver.label(),
        verdict,
        records,
        addresses,
        registration,
        domain: domain.unwrap_or_default(),
        notes,
        found,
    }
}

/// Adds the records of `outcome` that are not there yet; a failure becomes a note.
fn merge(records: &mut Vec<Record>, outcome: Outcome, notes: &mut Vec<String>) {
    match outcome {
        Outcome::Records(new) => {
            for record in new {
                // The CNAME chain comes back with every answer.
                let known = records.iter().any(|r| {
                    r.name == record.name && r.kind == record.kind && r.value == record.value
                });
                if !known && SHOWN.contains(&record.kind.as_str()) {
                    records.push(record);
                }
            }
        }
        Outcome::Failed(reason) => {
            let note = format!("A DNS question failed: {reason}.");
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        Outcome::NoData | Outcome::NoName => {}
    }
}

/// Registration of a domain: RDAP, or whois where the registry has no RDAP.
fn register(domain: &str) -> Result<Registration, String> {
    match rdap::domain(domain)? {
        Some(registration) => Ok(registration),
        None => whois::domain(domain),
    }
}

/// What is known about `ip`. `full` also asks the registry for the network record.
fn address(resolver: &Resolver, ip: IpAddr, full: bool) -> Address {
    let special = crate::special::range(ip).is_some();
    let (reverse, origin, registration) = thread::scope(|scope| {
        let reverse = scope.spawn(|| dns::reverse(resolver, ip));
        // No registry and no routing table knows an address that is not public.
        let origin = (!special).then(|| scope.spawn(|| asn::origin(resolver, ip)));
        let registration = (full && !special).then(|| scope.spawn(|| rdap::ip(ip)));
        (
            reverse.join().unwrap_or_default(),
            origin.and_then(|h| h.join().ok()).flatten(),
            registration.and_then(|h| h.join().ok()),
        )
    });
    let verdict = verdict::ip(&IpFacts {
        ip,
        reverse: &reverse,
        origin: origin.as_ref(),
        registration: registration.as_ref().and_then(|r| r.as_ref().ok()),
    });
    Address {
        ip,
        reverse,
        origin,
        registration,
        verdict,
    }
}

/// What the reader should know about an address beyond the data. `answer` says it came from
/// a DNS answer rather than from the user.
fn note_address(address: &Address, answer: bool, notes: &mut Vec<String>) {
    let ip = address.ip;
    let note = if let Some(range) = address.verdict.special {
        if answer {
            format!(
                "{ip} is in {range}, so it is not the public address of this name. The network \
                 this was asked from rewrote the answer, or the name is internal. Another \
                 resolver may be rewritten the same way."
            )
        } else {
            format!("{ip} is in {range}. No registry and no public route knows it.")
        }
    } else if address.verdict.rented() {
        format!(
            "{} rents the addresses of this network out. The registry does not say who uses them.",
            address.verdict.holder
        )
    } else if address.verdict.pooled() {
        format!(
            "Operators give addresses of such a pool to subscribers in turn, often to many at \
             once. Only the operator can tie {ip} to one of them, through its abuse contact."
        )
    } else {
        return;
    };
    if !notes.contains(&note) {
        notes.push(note);
    }
}
