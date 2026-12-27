//! The one line that says what the target is. It is a reading of names and registry data, not
//! a fact from one source: the facts stay in the report below it.

use crate::asn::Origin;
use crate::dns::Record;
use crate::rdap::Registration;
use crate::special;
use std::net::IpAddr;

/// Networks that rent their addresses out, by autonomous system number.
const RENTED: [(u32, &str, &str); 17] = [
    (8075, "Microsoft", CLOUD),
    (8068, "Microsoft", CLOUD),
    (16509, "Amazon Web Services", CLOUD),
    (14618, "Amazon Web Services", CLOUD),
    (15169, "Google", CLOUD),
    (396982, "Google Cloud", CLOUD),
    (31898, "Oracle Cloud", CLOUD),
    (45102, "Alibaba Cloud", CLOUD),
    (132203, "Tencent Cloud", CLOUD),
    (13335, "Cloudflare", CDN),
    (20940, "Akamai", CDN),
    (16625, "Akamai", CDN),
    (54113, "Fastly", CDN),
    (16276, "OVH", HOSTING),
    (24940, "Hetzner", HOSTING),
    (14061, "DigitalOcean", HOSTING),
    (63949, "Akamai (Linode)", HOSTING),
];
const CLOUD: &str = "cloud network";
const CDN: &str = "content delivery network";
const HOSTING: &str = "hosting network";
const MOBILE: &str = "mobile carrier pool";
const ACCESS: &str = "broadband customer pool";

const MOBILE_WORDS: [&str; 12] = [
    "mobile", "mobil", "gprs", "lte", "umts", "cellular", "wireless", "wwan", "apn", "3g", "4g",
    "5g",
];
const ACCESS_WORDS: [&str; 22] = [
    "dsl",
    "adsl",
    "vdsl",
    "xdsl",
    "dynamic",
    "dyn",
    "dhcp",
    "pool",
    "cable",
    "ftth",
    "fttx",
    "fiber",
    "fibre",
    "broadband",
    "customer",
    "customers",
    "cust",
    "residential",
    "ppp",
    "pppoe",
    "dialup",
    "catv",
];
const HOSTING_WORDS: [&str; 12] = [
    "hosting",
    "webhosting",
    "hosted",
    "shared",
    "vps",
    "server",
    "servers",
    "dedicated",
    "colo",
    "colocation",
    "datacenter",
    "cloud",
];

/// Operators of name servers, by a part of the server's host name.
const DNS_HOSTS: [(&str, &str); 10] = [
    ("azure-dns.", "Azure DNS"),
    ("awsdns-", "Amazon Route 53"),
    (".ns.cloudflare.com", "Cloudflare"),
    (".googledomains.com", "Google"),
    (".google.com", "Google"),
    (".nsone.net", "NS1"),
    (".domaincontrol.com", "GoDaddy"),
    (".ultradns.", "UltraDNS"),
    (".dnsmadeeasy.com", "DNS Made Easy"),
    (".ovh.net", "OVH"),
];
/// Mail services, by the end of the mail server's host name.
const MAIL_HOSTS: [(&str, &str); 8] = [
    (".google.com", "Google Workspace"),
    (".googlemail.com", "Google Workspace"),
    (".outlook.com", "Microsoft 365"),
    (".pphosted.com", "Proofpoint"),
    (".mimecast.com", "Mimecast"),
    (".zoho.com", "Zoho"),
    (".zoho.eu", "Zoho"),
    (".protonmail.ch", "Proton"),
];
/// Platforms a web name is an alias of, by the end of the alias target.
const WEB_HOSTS: [(&str, &str); 16] = [
    (".azurefd.net", "Azure Front Door"),
    (".azurewebsites.net", "Azure App Service"),
    (".trafficmanager.net", "Azure Traffic Manager"),
    (".cloudapp.azure.com", "Azure"),
    (".cloudfront.net", "Amazon CloudFront"),
    (".elb.amazonaws.com", "an AWS load balancer"),
    (".github.io", "GitHub Pages"),
    (".netlify.app", "Netlify"),
    (".vercel-dns.com", "Vercel"),
    (".vercel.app", "Vercel"),
    (".fastly.net", "Fastly"),
    (".edgekey.net", "Akamai"),
    (".edgesuite.net", "Akamai"),
    (".akamaiedge.net", "Akamai"),
    (".cdn.cloudflare.net", "Cloudflare"),
    (".herokudns.com", "Heroku"),
];

/// What is known about one address.
pub struct IpFacts<'a> {
    pub ip: IpAddr,
    pub reverse: &'a [String],
    pub origin: Option<&'a Origin>,
    pub registration: Option<&'a Registration>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IpVerdict {
    /// What kind of network the address is in; empty when nothing tells.
    pub kind: &'static str,
    /// Who runs the network; empty when unknown.
    pub holder: String,
    pub asn: Option<u32>,
    pub country: String,
    /// The special range of an address that is not public.
    pub special: Option<&'static str>,
}

impl IpVerdict {
    /// Addresses that the network's owner rents out to others.
    pub fn rented(&self) -> bool {
        [CLOUD, CDN, HOSTING].contains(&self.kind)
    }

    /// Addresses that an operator hands to its subscribers.
    pub fn pooled(&self) -> bool {
        [MOBILE, ACCESS].contains(&self.kind)
    }

    /// `Microsoft (cloud network)`, for use inside another sentence.
    pub fn short(&self) -> String {
        match (self.holder.is_empty(), self.kind.is_empty()) {
            (false, false) => format!("{} ({})", self.holder, self.kind),
            (false, true) => self.holder.clone(),
            (true, false) => self.kind.to_owned(),
            (true, true) => String::new(),
        }
    }
}

impl std::fmt::Display for IpVerdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(range) = self.special {
            return write!(f, "not a public address: {range}");
        }
        let asn = self.asn.map(|n| format!("AS{n}")).unwrap_or_default();
        let lead = match (self.kind.is_empty(), self.holder.is_empty()) {
            (false, false) => format!("{} · {}", self.kind, self.holder),
            (false, true) => self.kind.to_owned(),
            (true, false) => format!("network of {}", self.holder),
            (true, true) => String::new(),
        };
        let parts = [lead.as_str(), &asn, &self.country];
        let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            return f.write_str("nothing is known about this address");
        }
        f.write_str(&parts.join(" · "))
    }
}

pub fn ip(facts: &IpFacts) -> IpVerdict {
    if let Some(range) = special::range(facts.ip) {
        return IpVerdict {
            special: Some(range),
            ..IpVerdict::default()
        };
    }
    let asn = facts.origin.map(|o| o.asn);
    let rented = RENTED
        .iter()
        .find(|(known, _, _)| Some(*known) == asn)
        .map(|(_, holder, kind)| (*holder, *kind));
    let holder = match (rented, facts.origin, facts.registration) {
        (Some((holder, _)), _, _) => holder.to_owned(),
        (None, Some(origin), _) if !origin.holder.is_empty() => origin.holder.clone(),
        (None, _, Some(registration)) => registration.name.clone(),
        _ => String::new(),
    };
    let country = match (facts.registration, facts.origin) {
        (Some(registration), _) if !registration.country.is_empty() => registration.country.clone(),
        (_, Some(origin)) => origin.country.clone(),
        _ => String::new(),
    };
    IpVerdict {
        kind: rented.map_or_else(|| kind(facts), |(_, kind)| kind),
        holder,
        asn,
        country,
        special: None,
    }
}

/// Reads the kind of network from the words in the reverse names and the registry record.
fn kind(facts: &IpFacts) -> &'static str {
    let mut words = String::new();
    for name in facts.reverse {
        // The operator's own domain is no hint: every `t-mobile.pl` name holds "mobile".
        let own = psl::domain_str(name).unwrap_or_default();
        words.push_str(name.strip_suffix(own).unwrap_or(name));
        words.push(' ');
    }
    if let Some(registration) = facts.registration {
        words.push_str(&registration.name);
        for remark in &registration.remarks {
            words.push(' ');
            words.push_str(remark);
        }
    }
    let words = words.to_lowercase();
    let tokens: Vec<&str> = words
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    // A long word also counts inside a longer one: "webhosting", "mobileinternet".
    let has = |list: &[&str]| {
        tokens.iter().any(|t| {
            list.iter()
                .any(|w| t == w || (w.len() >= 6 && t.contains(w)))
        })
    };
    if has(&MOBILE_WORDS) {
        MOBILE
    } else if has(&ACCESS_WORDS) {
        ACCESS
    } else if has(&HOSTING_WORDS) {
        HOSTING
    } else {
        ""
    }
}

/// `DNS: … · mail: … · web: … · registrar: …` for a host name. `web` is the verdict of its
/// first address.
pub fn host(
    name: &str,
    records: &[Record],
    web: Option<&IpVerdict>,
    registration: Option<&Registration>,
) -> String {
    let own = psl::domain_str(name).unwrap_or(name);
    fn of<'a>(records: &'a [Record], kind: &'a str) -> impl Iterator<Item = &'a str> {
        records
            .iter()
            .filter(move |r| r.kind == kind)
            .map(|r| r.value.as_str())
    }
    let values = |kind| of(records, kind);
    let mut parts = Vec::new();
    if let Some(server) = values("NS").next() {
        parts.push(format!("DNS: {}", operator(server, &DNS_HOSTS, own)));
    }
    if let Some(exchange) = values("MX").next() {
        let server = exchange.rsplit(' ').next().unwrap_or(exchange);
        parts.push(format!("mail: {}", operator(server, &MAIL_HOSTS, own)));
    }
    let platform = values("CNAME").find_map(|target| known(target, &WEB_HOSTS));
    match (platform, web) {
        (Some(platform), _) => parts.push(format!("web: {platform}")),
        (None, Some(verdict)) if verdict.special.is_some() => {
            parts.push("web: not a public address".into());
        }
        (None, Some(verdict)) if !verdict.short().is_empty() => {
            parts.push(format!("web: {}", verdict.short()));
        }
        _ => {}
    }
    if let Some(registration) = registration
        && !registration.registrar.is_empty()
    {
        parts.push(format!("registrar: {}", registration.registrar));
    }
    parts.join(" · ")
}

fn known(server: &str, table: &[(&str, &'static str)]) -> Option<&'static str> {
    let dotted = format!(".{server}");
    table
        .iter()
        .find(|(part, _)| dotted.contains(part))
        .map(|(_, name)| *name)
}

/// Who runs `server`: a known service, the target's own domain, or the server's domain.
fn operator(server: &str, table: &[(&str, &'static str)], own: &str) -> String {
    if let Some(name) = known(server, table) {
        return name.to_owned();
    }
    match psl::domain_str(server) {
        Some(domain) if domain == own => "its own servers".into(),
        Some(domain) => domain.to_owned(),
        None => server.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(asn: u32, holder: &str) -> Origin {
        Origin {
            asn,
            prefix: String::new(),
            country: "PL".into(),
            registry: String::new(),
            holder: holder.into(),
        }
    }

    #[test]
    fn mobile_pool() {
        let reverse = ["188.146.10.20.mobile.internet.t-mobile.pl".to_owned()];
        let origin = origin(12912, "T-Mobile Polska S.A.");
        let verdict = ip(&IpFacts {
            ip: "188.146.10.20".parse().unwrap(),
            reverse: &reverse,
            origin: Some(&origin),
            registration: None,
        });
        assert_eq!(
            verdict.to_string(),
            "mobile carrier pool · T-Mobile Polska S.A. · AS12912 · PL"
        );
        assert!(verdict.pooled());
    }

    #[test]
    fn operator_name_is_no_hint() {
        let reverse = ["gw1.t-mobile.pl".to_owned()];
        let origin = origin(12912, "T-Mobile Polska S.A.");
        let verdict = ip(&IpFacts {
            ip: "188.146.10.20".parse().unwrap(),
            reverse: &reverse,
            origin: Some(&origin),
            registration: None,
        });
        assert_eq!(
            verdict.to_string(),
            "network of T-Mobile Polska S.A. · AS12912 · PL"
        );
    }

    #[test]
    fn hosting_and_cloud() {
        let reverse = ["shared-alu193.rev.nazwa.pl".to_owned()];
        let hosting = origin(15967, "Nazwa.pl Sp.z.o.o.");
        let verdict = ip(&IpFacts {
            ip: "85.128.178.193".parse().unwrap(),
            reverse: &reverse,
            origin: Some(&hosting),
            registration: None,
        });
        assert_eq!(verdict.short(), "Nazwa.pl Sp.z.o.o. (hosting network)");
        let cloud = origin(8075, "Microsoft Corporation");
        let verdict = ip(&IpFacts {
            ip: "40.127.227.132".parse().unwrap(),
            reverse: &[],
            origin: Some(&cloud),
            registration: None,
        });
        assert_eq!(
            verdict.to_string(),
            "cloud network · Microsoft · AS8075 · PL"
        );
        assert!(verdict.rented());
    }

    #[test]
    fn special_address() {
        let verdict = ip(&IpFacts {
            ip: "100.64.1.3".parse().unwrap(),
            reverse: &[],
            origin: None,
            registration: None,
        });
        assert!(verdict.to_string().starts_with("not a public address"));
    }

    #[test]
    fn host_line() {
        let record = |kind: &str, value: &str| Record {
            name: "www.example.com".into(),
            kind: kind.into(),
            ttl: 60,
            value: value.into(),
        };
        let records = [
            record("NS", "ns1-07.azure-dns.com"),
            record("MX", "1 aspmx.l.google.com"),
            record("CNAME", "endpoint.a03.azurefd.net"),
        ];
        assert_eq!(
            host("www.example.com", &records, None, None),
            "DNS: Azure DNS · mail: Google Workspace · web: Azure Front Door"
        );
        let records = [record("NS", "ns1.nazwa.pl"), record("MX", "10 example.com")];
        assert_eq!(
            host("example.com", &records, None, None),
            "DNS: nazwa.pl · mail: its own servers"
        );
    }
}
