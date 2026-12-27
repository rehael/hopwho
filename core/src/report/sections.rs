//! The report as sections of rows: what the terminal, the clipboard and the window all show.

use super::{Address, Report, Row, Section};
use crate::rdap::{Contact, Registration};
use crate::target::Target;

/// Contacts of one registry record that are shown; a cloud network lists a dozen.
const CONTACTS: usize = 4;
/// The roles that matter most to someone asking "who is this", first.
const ROLES: [&str; 4] = ["registrant", "abuse", "administrative", "technical"];

pub fn of(report: &Report) -> Vec<Section> {
    let mut sections = Vec::new();
    if !report.records.is_empty() {
        sections.push(dns(report));
    }
    // For an address the line at the top is the verdict of that address already.
    let named = matches!(report.target, Target::Host(_));
    for address in &report.addresses {
        sections.push(self::address(address, named));
    }
    if let Some(registration) = &report.registration {
        let mut rows = Vec::new();
        match registration {
            Ok(registration) => self::registration(registration, &mut rows),
            Err(reason) => rows.push(Row::Line(format!("not available: {reason}"))),
        }
        sections.push(Section {
            title: format!("REGISTRATION  {}", report.domain),
            rows,
        });
    }
    if !report.notes.is_empty() {
        sections.push(Section {
            title: "NOTES".into(),
            rows: report.notes.iter().cloned().map(Row::Line).collect(),
        });
    }
    sections
}

fn dns(report: &Report) -> Section {
    let target = match &report.target {
        Target::Host(host) => host.as_str(),
        Target::Ip(_) => "",
    };
    let rows = report
        .records
        .iter()
        .map(|record| {
            let arrow = if record.kind == "CNAME" { "→ " } else { "" };
            // A record of another name is part of the alias chain or belongs to the zone.
            let owner = if record.name == target {
                String::new()
            } else {
                format!("at {}, ", record.name)
            };
            Row::Pair(
                record.kind.clone(),
                format!("{arrow}{}  ({owner}ttl {})", record.value, record.ttl),
            )
        })
        .collect();
    Section {
        title: "DNS".into(),
        rows,
    }
}

fn address(address: &Address, verdict: bool) -> Section {
    let pair = |key: &str, value: String| Row::Pair(key.into(), value);
    let mut rows = Vec::new();
    if verdict {
        rows.push(pair("what", address.verdict.to_string()));
    }
    if address.verdict.special.is_none() || !address.reverse.is_empty() {
        let reverse = match address.reverse.as_slice() {
            [] => "no reverse name".to_owned(),
            names => names.join(", "),
        };
        rows.push(pair("reverse", reverse));
    }
    if let Some(origin) = &address.origin {
        let holder = match origin.holder.as_str() {
            "" => String::new(),
            holder => format!(" {holder}"),
        };
        rows.push(pair(
            "announced",
            format!(
                "{} by AS{}{holder}  ({}, {})",
                origin.prefix, origin.asn, origin.country, origin.registry
            ),
        ));
    }
    match &address.registration {
        Some(Ok(registration)) => self::registration(registration, &mut rows),
        Some(Err(reason)) => rows.push(pair("registry", format!("not available: {reason}"))),
        None => {}
    }
    Section {
        title: format!("ADDRESS  {}", address.ip),
        rows,
    }
}

fn registration(r: &Registration, rows: &mut Vec<Row>) {
    let mut pair = |key: &str, value: String| {
        if !value.is_empty() {
            rows.push(Row::Pair(key.into(), value));
        }
    };
    let network = r.range.is_some();
    if let Some((first, last)) = &r.range {
        let range = format!("{first} – {last}");
        let parts = [r.name.as_str(), &range, &r.kind, &r.country];
        let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        pair("network", parts.join(" · "));
    }
    pair("registrar", r.registrar.clone());
    for remark in &r.remarks {
        pair("remark", remark.clone());
    }
    let day = |action: &str| {
        r.events
            .iter()
            .find(|(a, _)| a == action)
            .map(|(_, day)| day.clone())
            .unwrap_or_default()
    };
    pair("registered", day("registration"));
    pair("expires", day("expiration"));
    pair("changed", day("last changed"));
    // Every network record is "active"; the status of a domain says which locks are set.
    if !network {
        pair("status", r.status.join(", "));
    }
    pair("name servers", r.nameservers.join(", "));
    if let Some(signed) = r.signed {
        pair(
            "DNSSEC",
            if signed { "signed" } else { "not signed" }.into(),
        );
    }
    let rank = |c: &&Contact| {
        ROLES
            .iter()
            .position(|role| c.roles.iter().any(|r| r == role))
            .unwrap_or(ROLES.len())
    };
    let mut contacts: Vec<&Contact> = r.contacts.iter().collect();
    contacts.sort_by_key(rank);
    for contact in contacts.iter().take(CONTACTS) {
        pair(&roles(contact), person(contact));
    }
    if contacts.len() > CONTACTS {
        pair(
            "more",
            format!(
                "{} more contacts in the registry",
                contacts.len() - CONTACTS
            ),
        );
    }
    for line in &r.details {
        rows.push(Row::Line(line.clone()));
    }
    rows.push(Row::Pair("source".into(), r.source.clone()));
}

fn roles(contact: &Contact) -> String {
    let short = |role: &String| match role.as_str() {
        "administrative" => "admin".to_owned(),
        "technical" => "tech".to_owned(),
        other => other.to_owned(),
    };
    let mut roles: Vec<&String> = contact.roles.iter().collect();
    roles.sort_by_key(|role| ROLES.iter().position(|r| r == role).unwrap_or(ROLES.len()));
    roles.into_iter().map(short).collect::<Vec<_>>().join(", ")
}

/// A contact as one line. Phone and postal address are shown for the holder only: for the
/// other roles they repeat it or name a help desk.
fn person(contact: &Contact) -> String {
    let mut text = contact.name.clone();
    if !contact.email.is_empty() {
        text.push_str(&format!(" <{}>", contact.email));
    }
    if contact.roles.iter().any(|r| r == "registrant") {
        for extra in [&contact.phone, &contact.address] {
            if !extra.is_empty() {
                text.push_str(&format!(" · {extra}"));
            }
        }
    }
    text
}
