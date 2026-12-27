//! One question to one server: UDP first, TCP when the answer was cut.

use super::{Outcome, Record};
use hickory_proto::op::{Edns, Message, Query, ResponseCode};
use hickory_proto::rr::{Name, RData, RecordType};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(3);
/// The payload size that passes every common path without fragmenting.
const PAYLOAD: u16 = 1232;

pub fn query(server: IpAddr, name: &str, kind: RecordType) -> Outcome {
    let (id, request) = match request(name, kind) {
        Ok(request) => request,
        Err(e) => return Outcome::Failed(e),
    };
    let reply = udp(server, id, &request).and_then(|message| {
        if message.metadata.truncation {
            tcp(server, &request)
        } else {
            Ok(message)
        }
    });
    let message = match reply {
        Ok(message) => message,
        Err(e) => return Outcome::Failed(e),
    };
    match message.metadata.response_code {
        ResponseCode::NoError if message.answers.is_empty() => Outcome::NoData,
        ResponseCode::NoError => Outcome::Records(message.answers.iter().map(record).collect()),
        ResponseCode::NXDomain => Outcome::NoName,
        code => Outcome::Failed(format!("{server} answered {code}")),
    }
}

fn request(name: &str, kind: RecordType) -> Result<(u16, Vec<u8>), String> {
    let mut owner = Name::from_utf8(name).map_err(|e| format!("`{name}`: {e}"))?;
    owner.set_fqdn(true);
    let mut message = Message::query();
    message.metadata.recursion_desired = true;
    message.add_query(Query::query(owner, kind));
    let mut edns = Edns::new();
    edns.set_max_payload(PAYLOAD);
    message.set_edns(edns);
    let bytes = message.to_vec().map_err(|e| e.to_string())?;
    Ok((message.metadata.id, bytes))
}

fn udp(server: IpAddr, id: u16, request: &[u8]) -> Result<Message, String> {
    let local: SocketAddr = match server {
        IpAddr::V4(_) => ([0, 0, 0, 0], 0).into(),
        IpAddr::V6(_) => ([0u16; 8], 0).into(),
    };
    let io = |e: std::io::Error| format!("{server}: {e}");
    let socket = UdpSocket::bind(local).map_err(io)?;
    socket.connect((server, 53)).map_err(io)?;
    socket.set_read_timeout(Some(TIMEOUT)).map_err(io)?;
    let mut buffer = [0u8; 4096];
    for _ in 0..2 {
        socket.send(request).map_err(io)?;
        // Anything that is not the answer to this question is skipped: a late answer to the
        // first send, or a packet from somebody else.
        while let Ok(n) = socket.recv(&mut buffer) {
            if let Ok(message) = Message::from_vec(&buffer[..n])
                && message.metadata.id == id
            {
                return Ok(message);
            }
        }
    }
    Err(format!("no answer from {server}"))
}

fn tcp(server: IpAddr, request: &[u8]) -> Result<Message, String> {
    let io = |e: std::io::Error| format!("{server} over TCP: {e}");
    let mut stream = TcpStream::connect_timeout(&(server, 53).into(), TIMEOUT).map_err(io)?;
    stream.set_read_timeout(Some(TIMEOUT)).map_err(io)?;
    stream.set_write_timeout(Some(TIMEOUT)).map_err(io)?;
    let length = u16::try_from(request.len()).map_err(|_| "the question is too long")?;
    stream.write_all(&length.to_be_bytes()).map_err(io)?;
    stream.write_all(request).map_err(io)?;
    let mut length = [0u8; 2];
    stream.read_exact(&mut length).map_err(io)?;
    let mut reply = vec![0u8; usize::from(u16::from_be_bytes(length))];
    stream.read_exact(&mut reply).map_err(io)?;
    Message::from_vec(&reply).map_err(|e| format!("{server} over TCP: {e}"))
}

fn record(record: &hickory_proto::rr::Record) -> Record {
    Record {
        name: host(&record.name),
        kind: record.record_type().to_string(),
        ttl: record.ttl,
        value: value(&record.data),
    }
}

fn host(name: &Name) -> String {
    name.to_utf8().trim_end_matches('.').to_lowercase()
}

fn value(data: &RData) -> String {
    match data {
        RData::A(a) => a.0.to_string(),
        RData::AAAA(a) => a.0.to_string(),
        RData::CNAME(name) => host(&name.0),
        RData::NS(name) => host(&name.0),
        RData::PTR(name) => host(&name.0),
        RData::MX(mx) => format!("{} {}", mx.preference, host(&mx.exchange)),
        RData::SOA(soa) => super::soa(&host(&soa.mname), &host(&soa.rname), soa.serial),
        RData::TXT(txt) => txt
            .txt_data
            .iter()
            .map(|part| String::from_utf8_lossy(part))
            .collect(),
        RData::CAA(caa) => format!(
            "{} {} \"{}\"",
            caa.flags(),
            caa.tag,
            String::from_utf8_lossy(&caa.value)
        ),
        RData::Unknown { code, rdata } if *code == RecordType::DS => ds(&rdata.anything),
        other => other.to_string(),
    }
}

/// A DS record: key tag, algorithm, digest type, digest.
fn ds(bytes: &[u8]) -> String {
    match bytes {
        [tag_high, tag_low, algorithm, digest_type, ..] => format!(
            "key tag {} · algorithm {algorithm} · digest type {digest_type}",
            u16::from_be_bytes([*tag_high, *tag_low])
        ),
        _ => "malformed".into(),
    }
}
