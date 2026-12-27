//! Registration data over RDAP (Registration Data Access Protocol): who an address range or a
//! domain is registered to. The registry to ask comes from IANA's bootstrap files.

use crate::http;
use crate::special::contains;
use serde_json::Value;
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

const ACCEPT: &str = "application/rdap+json, application/json";
/// How long a bootstrap file on disk is used before it is fetched again.
const FRESH: Duration = Duration::from_secs(7 * 24 * 3600);
/// Registries that run RDAP and are missing from IANA's list (checked 2026-12-27).
const UNLISTED: [(&str, &str); 1] = [("de", "https://rdap.denic.de/")];
/// The longest remark, in characters, that is taken for the registry's own words.
const REMARK: usize = 120;

/// What a registry says about a network or a domain.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registration {
    /// Where the data came from, such as `RDAP rdap.db.ripe.net`.
    pub source: String,
    /// Network name or domain name.
    pub name: String,
    /// First and last address of a network.
    pub range: Option<(String, String)>,
    /// The registry's allocation type, such as `ASSIGNED PA`.
    pub kind: String,
    pub country: String,
    pub registrar: String,
    pub status: Vec<String>,
    /// What happened and the day it happened, as `2015-10-25`.
    pub events: Vec<(String, String)>,
    pub nameservers: Vec<String>,
    /// Whether the delegation is DNSSEC-signed, when the registry says.
    pub signed: Option<bool>,
    pub remarks: Vec<String>,
    pub contacts: Vec<Contact>,
    /// Lines of a whois answer, for registries without RDAP.
    pub details: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contact {
    pub roles: Vec<String>,
    /// `redacted` when the registry hides the name.
    pub name: String,
    pub email: String,
    pub phone: String,
    pub address: String,
}

/// The network `ip` is registered in.
pub fn ip(ip: IpAddr) -> Result<Registration, String> {
    let kind = if ip.is_ipv4() { "ipv4" } else { "ipv6" };
    let services = bootstrap(kind)?;
    let (bits, width) = match ip {
        IpAddr::V4(ip) => (u128::from(ip.to_bits()), 32),
        IpAddr::V6(ip) => (ip.to_bits(), 128),
    };
    let base = entries(&services)
        .find(|(prefixes, _)| {
            prefixes.iter().any(|prefix| {
                cidr(prefix).is_some_and(|(net, len)| contains(net, len, bits, width))
            })
        })
        .and_then(|(_, urls)| https(urls))
        .ok_or_else(|| format!("no registry is listed for {ip}"))?;
    let url = format!("{base}ip/{ip}");
    let document = http::json(&url, ACCEPT).map_err(|e| format!("{}: {e}", host(&url)))?;
    Ok(parse(&document, &url))
}

/// The registration of `domain`, which must be a registrable domain. `Ok(None)` when its
/// registry runs no RDAP service.
pub fn domain(domain: &str) -> Result<Option<Registration>, String> {
    let Some(base) = domain_base(domain)? else {
        return Ok(None);
    };
    let url = format!("{base}domain/{domain}");
    let document = match http::json(&url, ACCEPT) {
        Ok(document) => document,
        Err(http::Error::Status(404)) => {
            return Err(format!("{} has no record of {domain}", host(&url)));
        }
        Err(e) => return Err(format!("{}: {e}", host(&url))),
    };
    let mut registration = parse(&document, &url);
    // The registry of a generic TLD holds the dates and the registrar; the people are in the
    // registrar's own record, which the registry links to.
    let people = |r: &Registration| {
        r.contacts
            .iter()
            .any(|c| c.roles.iter().any(|x| x == "registrant"))
    };
    if !people(&registration)
        && let Some(related) = related(&document, &url)
        && let Ok(document) = http::json(&related, ACCEPT)
    {
        for contact in parse(&document, &related).contacts {
            add(&mut registration.contacts, contact);
        }
    }
    Ok(Some(registration))
}

fn domain_base(domain: &str) -> Result<Option<String>, String> {
    let services = bootstrap("dns")?;
    // The longest listed suffix wins: `co.uk` before `uk`.
    let mut suffix = domain;
    loop {
        let listed = entries(&services)
            .find(|(names, _)| names.iter().any(|name| name.eq_ignore_ascii_case(suffix)))
            .and_then(|(_, urls)| https(urls));
        let unlisted = UNLISTED
            .iter()
            .find(|(tld, _)| *tld == suffix)
            .map(|(_, url)| (*url).to_owned());
        if let Some(base) = listed.or(unlisted) {
            return Ok(Some(base));
        }
        match suffix.split_once('.') {
            Some((_, rest)) => suffix = rest,
            None => return Ok(None),
        }
    }
}

/// The `(keys, urls)` pairs of a bootstrap file.
fn entries(services: &Value) -> impl Iterator<Item = (Vec<&str>, Vec<&str>)> {
    fn strings(v: &Value) -> Vec<&str> {
        v.as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    }
    services["services"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| (strings(&entry[0]), strings(&entry[1])))
}

fn https(urls: Vec<&str>) -> Option<String> {
    let url = urls.iter().find(|u| u.starts_with("https://"))?;
    Some(if url.ends_with('/') {
        (*url).to_owned()
    } else {
        format!("{url}/")
    })
}

/// `net/len` as bits, widened to 128 for both families.
fn cidr(prefix: &str) -> Option<(u128, u8)> {
    let (net, len) = prefix.split_once('/')?;
    let bits = match net.parse().ok()? {
        IpAddr::V4(net) => u128::from(net.to_bits()),
        IpAddr::V6(net) => net.to_bits(),
    };
    Some((bits, len.parse().ok()?))
}

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest)
}

/// One of IANA's bootstrap files: from memory, from disk while fresh, or from the network.
fn bootstrap(kind: &'static str) -> Result<Arc<Value>, String> {
    static LOADED: Mutex<Option<HashMap<&'static str, Arc<Value>>>> = Mutex::new(None);
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    let loaded = loaded.get_or_insert_with(HashMap::new);
    if let Some(services) = loaded.get(kind) {
        return Ok(services.clone());
    }
    let file = cache_dir().map(|dir| dir.join(format!("rdap-{kind}.json")));
    let fresh = |path: &PathBuf| {
        let age = SystemTime::now().duration_since(path.metadata().ok()?.modified().ok()?);
        // A file dated in the future counts as fresh.
        age.map_or(true, |age| age < FRESH).then_some(())
    };
    let cached = file
        .as_ref()
        .filter(|path| fresh(path).is_some())
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let services = match cached {
        Some(services) => services,
        None => {
            let url = format!("https://data.iana.org/rdap/{kind}.json");
            let services = http::json(&url, "application/json")
                .map_err(|e| format!("cannot load the registry list from data.iana.org: {e}"))?;
            if let Some(path) = &file {
                // A failed write only means the list is fetched again next time.
                let _ = path.parent().map(std::fs::create_dir_all);
                let _ = std::fs::write(path, services.to_string());
            }
            services
        }
    };
    let services = Arc::new(services);
    loaded.insert(kind, services.clone());
    Ok(services)
}

fn cache_dir() -> Option<PathBuf> {
    let var = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else {
        var("XDG_CACHE_HOME").or_else(|| Some(var("HOME")?.join(".cache")))?
    };
    Some(base.join("hopwho").join("cache"))
}

/// The registrar's RDAP record that a registry's record links to.
fn related(document: &Value, own: &str) -> Option<String> {
    document["links"].as_array()?.iter().find_map(|link| {
        let href = link["href"].as_str()?;
        let rdap = link["type"].as_str().is_some_and(|t| t.contains("rdap"));
        (link["rel"] == "related" && rdap && !href.eq_ignore_ascii_case(own))
            .then(|| href.to_owned())
    })
}

fn parse(document: &Value, url: &str) -> Registration {
    let text = |v: &Value| v.as_str().unwrap_or_default().trim().to_owned();
    let list = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| a.iter().map(text).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default()
    };
    let name = match document["ldhName"].as_str() {
        Some(domain) => domain.to_lowercase(),
        None => text(&document["name"]),
    };
    let range = match (&document["startAddress"], &document["endAddress"]) {
        (Value::String(start), Value::String(end)) => Some((start.clone(), end.clone())),
        _ => None,
    };
    let events = document["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|event| {
            let action = event["eventAction"].as_str()?;
            let day = event["eventDate"].as_str()?.get(..10)?;
            // When the registry's database was copied says nothing about the object.
            (!action.contains("RDAP database")).then(|| (action.to_owned(), day.to_owned()))
        })
        .collect();
    let nameservers = document["nameservers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|ns| text(&ns["ldhName"]).to_lowercase())
        .filter(|ns| !ns.is_empty())
        .collect();
    let remarks = document["remarks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|remark| list(&remark["description"]).join(" "))
        // Some registries frame a remark with a row of dashes.
        .map(|remark| {
            remark
                .trim_matches(|c: char| "-=*".contains(c) || c.is_whitespace())
                .to_owned()
        })
        // A registry's own remark is a few words ("webhosting servers"); the long ones are
        // the legal and how-to-report text that every record of the registry carries.
        .filter(|remark| !remark.is_empty() && remark.chars().count() <= REMARK)
        .collect();
    // After a redirect the record names the registry that answered.
    let answered = document["links"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|link| link["rel"] == "self")
        .and_then(|link| link["href"].as_str())
        .unwrap_or(url);
    let mut contacts = Vec::new();
    let mut registrar = String::new();
    for entity in document["entities"].as_array().into_iter().flatten() {
        collect(entity, &mut contacts, &mut registrar);
    }
    Registration {
        source: format!("RDAP {}", host(answered)),
        name,
        range,
        kind: text(&document["type"]),
        country: text(&document["country"]),
        registrar,
        status: list(&document["status"]),
        events,
        nameservers,
        signed: document["secureDNS"]["delegationSigned"].as_bool(),
        remarks,
        contacts,
        details: Vec::new(),
    }
}

/// Adds `entity` and the entities inside it. One person often holds several roles, as
/// separate entities: they are merged.
fn collect(entity: &Value, contacts: &mut Vec<Contact>, registrar: &mut String) {
    let roles: Vec<String> = entity["roles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r.as_str().map(str::to_owned))
        .collect();
    let mut contact = Contact {
        roles,
        ..Contact::default()
    };
    let mut org = String::new();
    for field in entity["vcardArray"][1].as_array().into_iter().flatten() {
        let value = field[3].as_str().unwrap_or_default().trim();
        match field[0].as_str() {
            Some("fn") => contact.name = value.to_owned(),
            Some("org") => org = value.to_owned(),
            Some("email") if contact.email.is_empty() => contact.email = value.to_owned(),
            Some("tel") if contact.phone.is_empty() => {
                contact.phone = value.trim_start_matches("tel:").to_owned();
            }
            Some("adr") => contact.address = address(field),
            _ => {}
        }
    }
    if contact.name.is_empty() {
        contact.name = org;
    }
    let hidden = contact.name.is_empty() || contact.name.to_uppercase().contains("REDACTED");
    if hidden {
        contact.name = "redacted".into();
    }
    if contact.roles.iter().any(|r| r == "registrar") && !hidden {
        registrar.clone_from(&contact.name);
    } else if !contact.roles.is_empty() {
        add(contacts, contact);
    }
    for inner in entity["entities"].as_array().into_iter().flatten() {
        collect(inner, contacts, registrar);
    }
}

/// Adds `contact`, or its roles to the contact it repeats.
fn add(contacts: &mut Vec<Contact>, contact: Contact) {
    // RIPE names the maintainer object of a record as its registrant: a handle, not a holder.
    if contact.name.ends_with("-MNT") {
        return;
    }
    let hidden = |c: &Contact| c.name == "redacted";
    let same = |c: &&mut Contact| {
        let mail = !c.email.is_empty() && c.email == contact.email;
        (c.name == contact.name && c.email == contact.email)
            || (mail && (hidden(c) || hidden(&contact)))
    };
    let Some(known) = contacts.iter_mut().find(same) else {
        contacts.push(contact);
        return;
    };
    if hidden(known) {
        known.name = contact.name;
    }
    for role in contact.roles {
        if !known.roles.contains(&role) {
            known.roles.push(role);
        }
    }
    if known.phone.is_empty() {
        known.phone = contact.phone;
    }
    if known.address.is_empty() {
        known.address = contact.address;
    }
}

/// A postal address as one line, from the label or from the parts.
fn address(field: &Value) -> String {
    let line = |s: &str| {
        s.split(['\n', '\r'])
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    };
    if let Some(label) = field[1]["label"].as_str() {
        return line(label);
    }
    let parts: Vec<&str> = field[3]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prefixes() {
        let (net, len) = cidr("188.0.0.0/8").unwrap();
        let ip: std::net::Ipv4Addr = "188.146.10.20".parse().unwrap();
        assert!(contains(net, len, u128::from(ip.to_bits()), 32));
        let (net, len) = cidr("2a00::/12").unwrap();
        let ip: std::net::Ipv6Addr = "2a01:110::1".parse().unwrap();
        assert!(contains(net, len, ip.to_bits(), 128));
        assert!(!contains(
            net,
            len,
            "2606::1".parse::<std::net::Ipv6Addr>().unwrap().to_bits(),
            128
        ));
    }

    #[test]
    fn network_record() {
        let document = json!({
            "name": "ERANET", "type": "ASSIGNED PA", "country": "PL",
            "startAddress": "188.146.0.0", "endAddress": "188.147.127.255",
            "remarks": [{"description": ["blueconnect"]}],
            "events": [
                {"eventAction": "registration", "eventDate": "2010-03-23T12:11:39Z"},
                {"eventAction": "last update of RDAP database", "eventDate": "2026-12-27T00:00:00Z"}
            ],
            "entities": [
                {"roles": ["administrative"], "vcardArray": ["vcard", [["fn", {}, "text", "T-mobile.pl admins"], ["email", {}, "text", "abuse@t-mobile.pl"]]]},
                {"roles": ["technical"], "vcardArray": ["vcard", [["fn", {}, "text", "T-mobile.pl admins"], ["email", {}, "text", "abuse@t-mobile.pl"]]]}
            ]
        });
        let r = parse(&document, "https://rdap.db.ripe.net/ip/188.146.10.20");
        assert_eq!(r.source, "RDAP rdap.db.ripe.net");
        assert_eq!(r.name, "ERANET");
        assert_eq!(
            r.range,
            Some(("188.146.0.0".into(), "188.147.127.255".into()))
        );
        assert_eq!(r.remarks, ["blueconnect"]);
        assert_eq!(
            r.events,
            [("registration".to_owned(), "2010-03-23".to_owned())]
        );
        assert_eq!(r.contacts.len(), 1);
        assert_eq!(r.contacts[0].roles, ["administrative", "technical"]);
    }

    #[test]
    fn domain_record() {
        let document = json!({
            "ldhName": "EXAMPLE.COM", "status": ["client transfer prohibited"],
            "secureDNS": {"delegationSigned": false},
            "nameservers": [{"ldhName": "NS1.EXAMPLE.NET"}],
            "links": [{"rel": "related", "type": "application/rdap+json", "href": "https://rdap.registrar.example/domain/EXAMPLE.COM"}],
            "entities": [{"roles": ["registrar"], "vcardArray": ["vcard", [["fn", {}, "text", "Registrar SAS"]]],
                "entities": [{"roles": ["abuse"], "vcardArray": ["vcard", [["fn", {}, "text", ""], ["tel", {}, "uri", "tel:+33123"], ["email", {}, "text", "abuse@registrar.example"]]]}]}]
        });
        let url = "https://rdap.verisign.com/com/v1/domain/example.com";
        let r = parse(&document, url);
        assert_eq!(r.name, "example.com");
        assert_eq!(r.registrar, "Registrar SAS");
        assert_eq!(r.signed, Some(false));
        assert_eq!(r.nameservers, ["ns1.example.net"]);
        assert_eq!(r.contacts[0].name, "redacted");
        assert_eq!(r.contacts[0].phone, "+33123");
        assert_eq!(
            related(&document, url).as_deref(),
            Some("https://rdap.registrar.example/domain/EXAMPLE.COM")
        );
    }
}
