//! Address ranges that are not public unicast space. An answer in one of them says something
//! about the network the question was asked from, not about the target.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const V4: [(Ipv4Addr, u8, &str); 15] = [
    (Ipv4Addr::new(0, 0, 0, 0), 8, "\"this network\" (0.0.0.0/8)"),
    (Ipv4Addr::new(10, 0, 0, 0), 8, "private space (10.0.0.0/8)"),
    (
        Ipv4Addr::new(100, 64, 0, 0),
        10,
        "shared address space for carrier NAT (100.64.0.0/10)",
    ),
    (Ipv4Addr::new(127, 0, 0, 0), 8, "loopback (127.0.0.0/8)"),
    (
        Ipv4Addr::new(169, 254, 0, 0),
        16,
        "link-local space (169.254.0.0/16)",
    ),
    (
        Ipv4Addr::new(172, 16, 0, 0),
        12,
        "private space (172.16.0.0/12)",
    ),
    (
        Ipv4Addr::new(192, 0, 0, 0),
        24,
        "protocol assignments (192.0.0.0/24)",
    ),
    (
        Ipv4Addr::new(192, 0, 2, 0),
        24,
        "documentation space (192.0.2.0/24)",
    ),
    (
        Ipv4Addr::new(192, 168, 0, 0),
        16,
        "private space (192.168.0.0/16)",
    ),
    (
        Ipv4Addr::new(198, 18, 0, 0),
        15,
        "benchmarking space (198.18.0.0/15)",
    ),
    (
        Ipv4Addr::new(198, 51, 100, 0),
        24,
        "documentation space (198.51.100.0/24)",
    ),
    (
        Ipv4Addr::new(203, 0, 113, 0),
        24,
        "documentation space (203.0.113.0/24)",
    ),
    (Ipv4Addr::new(224, 0, 0, 0), 4, "multicast (224.0.0.0/4)"),
    (
        Ipv4Addr::new(240, 0, 0, 0),
        4,
        "reserved space (240.0.0.0/4)",
    ),
    (
        Ipv4Addr::new(255, 255, 255, 255),
        32,
        "the broadcast address",
    ),
];

const V6: [(Ipv6Addr, u8, &str); 6] = [
    (Ipv6Addr::LOCALHOST, 128, "loopback (::1)"),
    (Ipv6Addr::UNSPECIFIED, 128, "the unspecified address (::)"),
    (
        Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 0),
        7,
        "unique local space (fc00::/7)",
    ),
    (
        Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 0),
        10,
        "link-local space (fe80::/10)",
    ),
    (
        Ipv6Addr::new(0xff00, 0, 0, 0, 0, 0, 0, 0),
        8,
        "multicast (ff00::/8)",
    ),
    (
        Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0),
        32,
        "documentation space (2001:db8::/32)",
    ),
];

/// The name of the special range `ip` is in; `None` for a public address.
pub fn range(ip: IpAddr) -> Option<&'static str> {
    match ip {
        IpAddr::V4(ip) => v4(ip),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(mapped) => v4(mapped),
            None => V6
                .iter()
                .find(|(net, len, _)| contains(net.to_bits(), *len, ip.to_bits(), 128))
                .map(|(_, _, name)| *name),
        },
    }
}

fn v4(ip: Ipv4Addr) -> Option<&'static str> {
    V4.iter()
        .find(|(net, len, _)| {
            contains(
                u128::from(net.to_bits()),
                *len,
                u128::from(ip.to_bits()),
                32,
            )
        })
        .map(|(_, _, name)| *name)
}

/// Whether `ip` is inside `net/len`, both `width` bits wide.
pub(crate) fn contains(net: u128, len: u8, ip: u128, width: u8) -> bool {
    if len == 0 {
        return true;
    }
    let shift = u32::from(width.saturating_sub(len));
    (net >> shift) == (ip >> shift)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let name = |s: &str| range(s.parse().unwrap());
        assert!(name("100.64.1.3").unwrap().contains("carrier NAT"));
        assert!(name("100.128.0.1").is_none());
        assert!(name("192.168.0.10").unwrap().contains("private"));
        assert!(name("172.32.0.1").is_none());
        assert!(name("188.146.10.20").is_none());
        assert!(name("::ffff:10.1.2.3").unwrap().contains("private"));
        assert!(name("fe80::1").unwrap().contains("link-local"));
        assert!(name("2606:4700::1111").is_none());
    }
}
