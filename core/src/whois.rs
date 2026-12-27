//! Port-43 whois, for registries that run no RDAP service. The answer is free text: the legal
//! boilerplate is cut and the rest is kept as lines.

use crate::rdap::Registration;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(6);
/// More than any registry sends for one domain.
const LIMIT: u64 = 64 * 1024;

/// The registration of `domain`, which must be a registrable domain.
pub fn domain(domain: &str) -> Result<Registration, String> {
    let tld = domain.rsplit('.').next().unwrap_or(domain);
    let server = ask("whois.iana.org", tld)?
        .lines()
        .find_map(|line| line.strip_prefix("whois:").map(|s| s.trim().to_owned()))
        .filter(|server| !server.is_empty())
        .ok_or_else(|| format!("the registry of .{tld} runs neither RDAP nor whois"))?;
    let details = clean(&ask(&server, domain)?);
    if details.is_empty() {
        return Err(format!("{server} sent an empty answer"));
    }
    Ok(Registration {
        source: format!("whois {server}"),
        name: domain.to_owned(),
        registrar: registrar(&details),
        details,
        ..Registration::default()
    })
}

/// The registrar's name: on the `Registrar:` line, or on a `Name:` line of its block.
fn registrar(details: &[String]) -> String {
    let value = |line: &str, key: &str| {
        let (found, value) = line.trim().split_once(':')?;
        (found.eq_ignore_ascii_case(key) && !value.trim().is_empty())
            .then(|| value.trim().to_owned())
    };
    let Some(at) = details
        .iter()
        .position(|line| line.trim().to_lowercase().starts_with("registrar:"))
    else {
        return String::new();
    };
    value(&details[at], "registrar")
        .or_else(|| {
            details[at + 1..]
                .iter()
                .take_while(|line| !line.is_empty())
                .find_map(|line| value(line, "name"))
        })
        .unwrap_or_default()
}

fn ask(server: &str, question: &str) -> Result<String, String> {
    let closed = |e: std::io::Error| {
        format!("{server} is not reachable on port 43, which this network may block ({e})")
    };
    let address = (server, 43)
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve {server}: {e}"))?
        .next()
        .ok_or_else(|| format!("cannot resolve {server}"))?;
    let mut stream = TcpStream::connect_timeout(&address, TIMEOUT).map_err(closed)?;
    let io = |e: std::io::Error| format!("{server}: {e}");
    stream.set_read_timeout(Some(TIMEOUT)).map_err(io)?;
    stream.set_write_timeout(Some(TIMEOUT)).map_err(io)?;
    stream
        .write_all(format!("{question}\r\n").as_bytes())
        .map_err(io)?;
    let mut answer = Vec::new();
    stream.take(LIMIT).read_to_end(&mut answer).map_err(io)?;
    Ok(String::from_utf8_lossy(&answer).into_owned())
}

/// The lines that carry data: no comments, no legal notices, no redaction filler.
fn clean(answer: &str) -> Vec<String> {
    /// Longer lines are keys and digests: cut, they still say that the thing is there.
    const WIDTH: usize = 110;
    const NOISE: [&str; 10] = [
        "visit www.",
        "visit http",
        "redacted for privacy",
        "terms of use",
        "notice:",
        "url of the icann",
        "for more information on whois status",
        "last update of whois database",
        "please query the rdds",
        "the registrar's sponsorship",
    ];
    let mut lines: Vec<String> = Vec::new();
    for line in answer.lines() {
        let line = line.trim_end();
        let text = line.trim_start();
        let lower = text.to_lowercase();
        if text.starts_with(['%', '#', ';', '>']) || NOISE.iter().any(|n| lower.contains(n)) {
            continue;
        }
        // The legal text of gTLD registries follows the data as long prose paragraphs.
        if text.len() > 160 && !text.contains(": ") {
            continue;
        }
        // One blank line between blocks, none at the start.
        if text.is_empty() && lines.last().is_none_or(String::is_empty) {
            continue;
        }
        lines.push(match line.char_indices().nth(WIDTH) {
            Some((at, _)) => format!("{}…", &line[..at]),
            None => line.to_owned(),
        });
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::{clean, registrar};

    #[test]
    fn noise_is_cut() {
        let answer = "% Copyright (c) EURid\n% WHOIS\n\n\nDomain: example.eu\nScript: LATIN\n\nRegistrant:\n        NOT DISCLOSED!\n        Visit www.eurid.eu for the web-based WHOIS.\n\n\nRegistrar:\n        Name: Example Sp. z o.o.\n>>> Last update of whois database: now <<<\nRegistrant Name: REDACTED FOR PRIVACY\n\n";
        let lines = clean(answer);
        assert_eq!(registrar(&lines), "Example Sp. z o.o.");
        assert_eq!(
            registrar(&["Registrar: Inline Ltd".to_owned()]),
            "Inline Ltd"
        );
        assert_eq!(registrar(&["Domain: x".to_owned()]), "");
        assert_eq!(
            lines,
            [
                "Domain: example.eu",
                "Script: LATIN",
                "",
                "Registrant:",
                "        NOT DISCLOSED!",
                "",
                "Registrar:",
                "        Name: Example Sp. z o.o.",
            ]
        );
    }
}
