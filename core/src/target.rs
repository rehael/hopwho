//! What the user typed, cut down to an address or a host name.

use std::net::IpAddr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Ip(IpAddr),
    /// Lower case, without the trailing dot.
    Host(String),
}

impl Target {
    /// Reads an IP address, a host name, `host:port` or a URL.
    pub fn parse(input: &str) -> Result<Self, String> {
        let s = input.trim();
        let s = s.split_once("://").map_or(s, |(_, rest)| rest);
        let s = s.split(['/', '?', '#']).next().unwrap_or(s);
        let s = s.rsplit_once('@').map_or(s, |(_, host)| host);
        if let Some(rest) = s.strip_prefix('[') {
            let inner = rest.split(']').next().unwrap_or(rest);
            return inner
                .parse()
                .map(Self::Ip)
                .map_err(|_| format!("`{inner}` is not an IPv6 address"));
        }
        if let Ok(ip) = s.parse() {
            return Ok(Self::Ip(ip));
        }
        // What is left with a colon is `host:port`: a bare IPv6 address parsed above.
        let host = match s.rsplit_once(':') {
            Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
                host
            }
            _ => s,
        };
        if let Ok(ip) = host.parse() {
            return Ok(Self::Ip(ip));
        }
        let host = host.trim_end_matches('.').to_lowercase();
        let label = |l: &str| {
            !l.is_empty()
                && l.chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        };
        if host.is_empty() {
            return Err("no address, host name or URL given".into());
        }
        if !host.split('.').all(label) {
            return Err(format!("`{host}` is not a host name or an IP address"));
        }
        Ok(Self::Host(host))
    }
}

impl std::fmt::Display for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ip(ip) => ip.fmt(f),
            Self::Host(host) => host.fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(s: &str) -> Target {
        Target::Host(s.into())
    }

    fn ip(s: &str) -> Target {
        Target::Ip(s.parse().unwrap())
    }

    #[test]
    fn addresses() {
        assert_eq!(Target::parse("188.146.10.20"), Ok(ip("188.146.10.20")));
        assert_eq!(Target::parse(" 1.1.1.1:53 "), Ok(ip("1.1.1.1")));
        assert_eq!(Target::parse("2606:4700::1111"), Ok(ip("2606:4700::1111")));
        assert_eq!(
            Target::parse("[2606:4700::1111]:443"),
            Ok(ip("2606:4700::1111"))
        );
        assert_eq!(
            Target::parse("https://[2606:4700::1111]/x"),
            Ok(ip("2606:4700::1111"))
        );
    }

    #[test]
    fn hosts() {
        assert_eq!(Target::parse("Example.COM."), Ok(host("example.com")));
        assert_eq!(Target::parse("example.com:8443"), Ok(host("example.com")));
        assert_eq!(
            Target::parse("https://user:pw@app.example.com:8443/a/b?c=d#e"),
            Ok(host("app.example.com"))
        );
        assert_eq!(
            Target::parse("_dmarc.example.com"),
            Ok(host("_dmarc.example.com"))
        );
        assert_eq!(Target::parse("localhost"), Ok(host("localhost")));
    }

    #[test]
    fn rejected() {
        assert!(Target::parse("").is_err());
        assert!(Target::parse("https://").is_err());
        assert!(Target::parse("two words").is_err());
        assert!(Target::parse("a..b").is_err());
        assert!(Target::parse("[nope]").is_err());
    }
}
