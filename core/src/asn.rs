//! Which network announces an address, from Team Cymru's IP-to-ASN mapping. It is served over
//! DNS, so one lookup costs two small questions and needs no registry.

use crate::dns::{self, RecordType, Resolver};
use std::net::IpAddr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// Autonomous system number of the network that announces the prefix.
    pub asn: u32,
    /// The announced prefix that holds the address.
    pub prefix: String,
    pub country: String,
    /// The regional registry that allocated the prefix, such as `ripencc`.
    pub registry: String,
    /// Who holds the autonomous system; empty when the second question failed.
    pub holder: String,
}

pub fn origin(resolver: &Resolver, ip: IpAddr) -> Option<Origin> {
    let question = match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, d] = ip.octets();
            format!("{d}.{c}.{b}.{a}.origin.asn.cymru.com")
        }
        IpAddr::V6(ip) => format!("{}.origin6.asn.cymru.com", dns::nibbles(ip)),
    };
    // "12912 | 188.146.0.0/17 | PL | ripencc | 2009-04-01"; several origins share one line.
    let answer = dns::values(resolver, &question, RecordType::TXT)
        .into_iter()
        .next()?;
    let mut fields = answer.split('|').map(str::trim);
    let asn = fields.next()?.split_whitespace().next()?.parse().ok()?;
    let prefix = fields.next()?.to_owned();
    let country = fields.next().unwrap_or_default().to_owned();
    let registry = fields.next().unwrap_or_default().to_owned();
    // "12912 | PL | ripencc | 2000-11-15 | NETARTGROUP - Nazwa.pl Sp.z.o.o., PL"
    let holder = dns::values(resolver, &format!("AS{asn}.asn.cymru.com"), RecordType::TXT)
        .into_iter()
        .next()
        .and_then(|line| line.rsplit('|').next().map(holder))
        .unwrap_or_default();
    Some(Origin {
        asn,
        prefix,
        country,
        registry,
        holder,
    })
}

/// The readable part of "AS-NAME - Description, CC".
fn holder(field: &str) -> String {
    let field = field.trim();
    let field = match field.rsplit_once(", ") {
        Some((rest, country)) if country.len() == 2 => rest,
        _ => field,
    };
    let field = field.split_once(" - ").map_or(field, |(_, text)| text);
    field.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::holder;

    #[test]
    fn holders() {
        assert_eq!(
            holder(" NETARTGROUP - Nazwa.pl Sp.z.o.o., PL"),
            "Nazwa.pl Sp.z.o.o."
        );
        assert_eq!(
            holder("MICROSOFT-CORP-MSN-AS-BLOCK - Microsoft Corporation, US"),
            "Microsoft Corporation"
        );
        assert_eq!(holder("CLOUDFLARENET, US"), "CLOUDFLARENET");
        assert_eq!(holder("Example Net"), "Example Net");
    }
}
