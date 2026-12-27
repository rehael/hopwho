//! What the OS knows: its own resolver and the DNS servers of its network adapters.

use super::{Outcome, RecordType};
use std::net::IpAddr;

/// Asks the resolver of the OS. `None` when it cannot answer this type of question here; the
/// caller then asks the first DNS server directly.
pub fn query(name: &str, kind: RecordType) -> Option<Outcome> {
    imp::query(name, kind)
}

/// The first DNS server of the adapter that carries the default route.
pub fn first_server() -> Option<IpAddr> {
    imp::first_server()
}

#[cfg(windows)]
mod imp {
    use super::super::{Outcome, Record, RecordType, soa};
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{DNS_ERROR_RCODE_NAME_ERROR, ERROR_BUFFER_OVERFLOW};
    use windows_sys::Win32::NetworkManagement::Dns::{
        DNS_QUERY_STANDARD, DNS_RECORDW, DNS_TYPE_A, DNS_TYPE_AAAA, DNS_TYPE_CNAME, DNS_TYPE_MX,
        DNS_TYPE_NS, DNS_TYPE_PTR, DNS_TYPE_SOA, DNS_TYPE_TEXT, DnsFree, DnsFreeRecordList,
        DnsQuery_W,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
        GetAdaptersAddresses, IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;

    /// `DnsQuery` reports "the name exists, the type does not" with this code.
    const DNS_INFO_NO_RECORDS: u32 = 9501;
    const AF_INET: u16 = 2;
    const AF_INET6: u16 = 23;

    pub fn query(name: &str, kind: RecordType) -> Option<Outcome> {
        let code = match kind {
            RecordType::A => DNS_TYPE_A,
            RecordType::AAAA => DNS_TYPE_AAAA,
            RecordType::CNAME => DNS_TYPE_CNAME,
            RecordType::NS => DNS_TYPE_NS,
            RecordType::SOA => DNS_TYPE_SOA,
            RecordType::MX => DNS_TYPE_MX,
            RecordType::TXT => DNS_TYPE_TEXT,
            RecordType::PTR => DNS_TYPE_PTR,
            _ => return None,
        };
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut list = null_mut();
        // SAFETY: `wide` is NUL-terminated and outlives the call; `list` receives a list that
        // is freed below.
        let status = unsafe {
            DnsQuery_W(
                wide.as_ptr(),
                code,
                DNS_QUERY_STANDARD,
                null_mut(),
                &mut list,
                null_mut(),
            )
        };
        let outcome = match status {
            0 => {
                let mut records = Vec::new();
                let mut next = list.cast::<DNS_RECORDW>().cast_const();
                // SAFETY: a successful call returns a NULL-terminated list of records that
                // stays valid until `DnsFree`.
                while let Some(record) = unsafe { next.as_ref() } {
                    // The low two bits of the flags are the section; 1 is the answer.
                    if unsafe { record.Flags.DW } & 3 == 1
                        && let Some(value) = unsafe { value(record) }
                    {
                        records.push(Record {
                            name: unsafe { text(record.pName) }
                                .trim_end_matches('.')
                                .to_lowercase(),
                            kind: kind_name(record.wType),
                            ttl: record.dwTtl,
                            value,
                        });
                    }
                    next = record.pNext;
                }
                if records.is_empty() {
                    Outcome::NoData
                } else {
                    Outcome::Records(records)
                }
            }
            DNS_ERROR_RCODE_NAME_ERROR => Outcome::NoName,
            DNS_INFO_NO_RECORDS => Outcome::NoData,
            other => Outcome::Failed(format!("the system resolver failed with error {other}")),
        };
        if !list.is_null() {
            // SAFETY: `list` came from `DnsQuery_W` and is not used after this.
            unsafe { DnsFree(list.cast(), DnsFreeRecordList) };
        }
        Some(outcome)
    }

    fn kind_name(code: u16) -> String {
        RecordType::from(code).to_string()
    }

    /// SAFETY: `record` must come from `DnsQuery_W`, so that the union member of its type is
    /// the one that was written.
    unsafe fn value(record: &DNS_RECORDW) -> Option<String> {
        let data = &record.Data;
        let host = |p| unsafe { text(p) }.trim_end_matches('.').to_lowercase();
        Some(match record.wType {
            DNS_TYPE_A => Ipv4Addr::from(unsafe { data.A.IpAddress }.to_ne_bytes()).to_string(),
            DNS_TYPE_AAAA => Ipv6Addr::from(unsafe { data.AAAA.Ip6Address.IP6Byte }).to_string(),
            DNS_TYPE_CNAME | DNS_TYPE_NS | DNS_TYPE_PTR => host(unsafe { data.PTR.pNameHost }),
            DNS_TYPE_MX => {
                let mx = unsafe { data.MX };
                format!("{} {}", mx.wPreference, host(mx.pNameExchange))
            }
            DNS_TYPE_SOA => {
                let s = unsafe { data.SOA };
                soa(
                    &host(s.pNamePrimaryServer),
                    &host(s.pNameAdministrator),
                    s.dwSerialNo,
                )
            }
            DNS_TYPE_TEXT => {
                let txt = unsafe { &data.TXT };
                // SAFETY: the array holds `dwStringCount` pointers, declared with length 1.
                let parts = unsafe {
                    std::slice::from_raw_parts(
                        txt.pStringArray.as_ptr(),
                        txt.dwStringCount as usize,
                    )
                };
                parts.iter().map(|p| unsafe { text(*p) }).collect()
            }
            _ => return None,
        })
    }

    /// SAFETY: `p` must be NULL or point at a NUL-terminated UTF-16 string.
    unsafe fn text(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0;
        while unsafe { *p.add(len) } != 0 {
            len += 1;
        }
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) })
    }

    pub fn first_server() -> Option<IpAddr> {
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
        let mut size = 16 * 1024u32;
        // u64 elements keep the buffer aligned for the structures the call writes into it.
        let mut buffer: Vec<u64> = Vec::new();
        for _ in 0..3 {
            buffer.resize((size as usize).div_ceil(8), 0);
            // SAFETY: the buffer is `size` bytes long and aligned.
            let status = unsafe {
                GetAdaptersAddresses(0, flags, null(), buffer.as_mut_ptr().cast(), &mut size)
            };
            match status {
                0 => break,
                ERROR_BUFFER_OVERFLOW => continue,
                _ => return None,
            }
        }
        let mut best: Option<(u32, IpAddr)> = None;
        let mut next = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: on success the buffer holds a NULL-terminated list of adapters.
        while let Some(adapter) = unsafe { next.as_ref() } {
            next = adapter.Next;
            let usable = adapter.OperStatus == IfOperStatusUp
                && adapter.IfType != IF_TYPE_SOFTWARE_LOOPBACK
                && !adapter.FirstGatewayAddress.is_null();
            if !usable || best.is_some_and(|(metric, _)| metric <= adapter.Ipv4Metric) {
                continue;
            }
            let mut server = adapter.FirstDnsServerAddress;
            // SAFETY: the DNS servers of an adapter are a NULL-terminated list in the buffer.
            while let Some(entry) = unsafe { server.as_ref() } {
                server = entry.Next;
                if let Some(addr) = unsafe { socket_address(entry.Address.lpSockaddr.cast()) } {
                    best = Some((adapter.Ipv4Metric, addr));
                    break;
                }
            }
        }
        best.map(|(_, addr)| addr)
    }

    /// SAFETY: `p` must be NULL or point at a `sockaddr_in` or `sockaddr_in6`.
    unsafe fn socket_address(p: *const u8) -> Option<IpAddr> {
        if p.is_null() {
            return None;
        }
        let family = unsafe { p.cast::<u16>().read_unaligned() };
        match family {
            // The address follows the family and the port.
            AF_INET => Some(IpAddr::V4(Ipv4Addr::from(unsafe {
                p.add(4).cast::<[u8; 4]>().read_unaligned()
            }))),
            // The address follows the family, the port and the flow label. Site-local
            // `fec0:0:0:ffff::` servers are Windows' placeholders, not real servers.
            AF_INET6 => {
                let addr = Ipv6Addr::from(unsafe { p.add(8).cast::<[u8; 16]>().read_unaligned() });
                (addr.segments()[0] != 0xfec0).then_some(IpAddr::V6(addr))
            }
            _ => None,
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::super::{Outcome, RecordType};
    use std::net::IpAddr;

    /// There is no resolver API to ask here: every question goes to the first server.
    pub fn query(_name: &str, _kind: RecordType) -> Option<Outcome> {
        None
    }

    pub fn first_server() -> Option<IpAddr> {
        let config = std::fs::read_to_string("/etc/resolv.conf").ok()?;
        config.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next() == Some("nameserver")).then(|| words.next()?.parse().ok())?
        })
    }
}
