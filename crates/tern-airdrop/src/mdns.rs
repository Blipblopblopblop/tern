//! Minimal mDNS responder logic for the AirDrop service (RFC 6762/6763).
//!
//! It answers exactly what current iOS receivers answer (TN-RES-001 §5.1),
//! and nothing else: PTR for `_airdrop._tcp.local`, SRV (port 8770), an
//! empty TXT, AAAA for our AWDL link-local address, and NSEC.
//!
//! Pure functions over byte slices; the socket loop lives in [`net`]. Input
//! is untrusted: parsing is bounded and never panics.

use std::net::Ipv6Addr;

pub const MDNS_PORT: u16 = 5353;
pub const MDNS_V6_GROUP: Ipv6Addr = Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 0xfb);
/// Port current iOS receivers advertise for the AirDrop HTTPS server.
pub const AIRDROP_PORT: u16 = 8770;
/// TTL observed on every record from iOS receivers.
pub const TTL: u32 = 4500;

const SERVICES: &str = "_services._dns-sd._udp.local";
const AIRDROP: &str = "_airdrop._tcp.local";

pub mod rtype {
    pub const A: u16 = 1;
    pub const PTR: u16 = 12;
    pub const TXT: u16 = 16;
    pub const AAAA: u16 = 28;
    pub const SRV: u16 = 33;
    pub const NSEC: u16 = 47;
    pub const ANY: u16 = 255;
}

const CLASS_IN: u16 = 1;
const CACHE_FLUSH: u16 = 0x8000;
const QU_BIT: u16 = 0x8000;

/// Our AirDrop identity on one link. `host_uuid` must equal the UUID we send
/// in the AWDL Arpa TLV (16).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirDropService {
    /// 12 lowercase hex digits.
    pub instance_id: String,
    /// Lowercase hyphenated UUID, without `.local`.
    pub host_uuid: String,
    pub port: u16,
    pub addr: Ipv6Addr,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl AirDropService {
    /// A fresh random identity, as iOS uses: no stable identifier leaks.
    pub fn random(addr: Ipv6Addr) -> std::io::Result<Self> {
        let mut r = [0u8; 22];
        getrandom::fill(&mut r).map_err(|e| std::io::Error::other(e.to_string()))?;
        let mut u = [0u8; 16];
        u.copy_from_slice(&r[6..]);
        u[6] = (u[6] & 0x0f) | 0x40; // UUID v4
        u[8] = (u[8] & 0x3f) | 0x80;
        let h = hex(&u);
        Ok(Self {
            instance_id: hex(&r[..6]),
            host_uuid: format!(
                "{}-{}-{}-{}-{}",
                &h[0..8],
                &h[8..12],
                &h[12..16],
                &h[16..20],
                &h[20..32]
            ),
            port: AIRDROP_PORT,
            addr,
        })
    }

    pub fn instance_name(&self) -> String {
        format!("{}.{AIRDROP}", self.instance_id)
    }

    pub fn host_name(&self) -> String {
        format!("{}.local", self.host_uuid)
    }
}

/// Link-local IPv6 address from a MAC address (modified EUI-64), as iOS
/// derives its AWDL address.
pub fn link_local_from_mac(mac: [u8; 6]) -> Ipv6Addr {
    let eui = [
        mac[0] ^ 0x02,
        mac[1],
        mac[2],
        0xff,
        0xfe,
        mac[3],
        mac[4],
        mac[5],
    ];
    let mut o = [0u8; 16];
    o[0] = 0xfe;
    o[1] = 0x80;
    o[8..].copy_from_slice(&eui);
    Ipv6Addr::from(o)
}

// ---------------------------------------------------------------- codec ---

/// A question from a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub name: String,
    pub qtype: u16,
    /// The querier asked for a unicast reply (QU bit).
    pub unicast: bool,
}

/// Decodes a possibly compressed domain name at `pos`; returns it and the
/// position after the name in the original (uncompressed) flow.
fn read_name(msg: &[u8], mut pos: usize) -> Option<(String, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let mut end = None;
    let mut jumps = 0;
    loop {
        let len = *msg.get(pos)? as usize;
        match len {
            0 => {
                let after = end.unwrap_or(pos + 1);
                return Some((labels.join("."), after));
            }
            l if l & 0xc0 == 0xc0 => {
                let ptr = ((l & 0x3f) << 8) | *msg.get(pos + 1)? as usize;
                end.get_or_insert(pos + 2);
                jumps += 1;
                if jumps > 32 || ptr >= msg.len() {
                    return None; // loop or out of range
                }
                pos = ptr;
            }
            l if l & 0xc0 == 0 => {
                let label = msg.get(pos + 1..pos + 1 + l)?;
                labels.push(String::from_utf8_lossy(label).into_owned());
                if labels.iter().map(|s| s.len() + 1).sum::<usize>() > 255 {
                    return None;
                }
                pos += 1 + l;
            }
            _ => return None, // reserved label types
        }
    }
}

fn be16(msg: &[u8], pos: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*msg.get(pos)?, *msg.get(pos + 1)?]))
}

/// Parses the questions of a query. Responses and malformed packets give
/// `None`.
pub fn parse_query(msg: &[u8]) -> Option<Vec<Question>> {
    if msg.len() < 12 {
        return None;
    }
    let flags = be16(msg, 2)?;
    if flags & 0x8000 != 0 || (flags >> 11) & 0xf != 0 {
        return None; // a response, or not a standard query
    }
    let qd = be16(msg, 4)? as usize;
    if qd > 64 {
        return None;
    }
    let mut pos = 12;
    let mut out = Vec::with_capacity(qd);
    for _ in 0..qd {
        let (name, p) = read_name(msg, pos)?;
        let qtype = be16(msg, p)?;
        let qclass = be16(msg, p + 2)?;
        pos = p + 4;
        if qclass & 0x7fff == CLASS_IN || qclass & 0x7fff == 255 {
            out.push(Question {
                name,
                qtype,
                unicast: qclass & QU_BIT != 0,
            });
        }
    }
    Some(out)
}

fn put_name(out: &mut Vec<u8>, name: &str) {
    for label in name.split('.').filter(|l| !l.is_empty()) {
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Rdata {
    Ptr(String),
    Srv { port: u16, target: String },
    TxtEmpty,
    Aaaa(Ipv6Addr),
    Nsec { next: String, types: Vec<u16> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Record {
    name: String,
    rtype: u16,
    flush: bool,
    data: Rdata,
}

fn nsec_bitmap(types: &[u16]) -> Vec<u8> {
    // Window 0 only: all our types are < 256.
    let max = types.iter().copied().max().unwrap_or(0) as usize;
    let mut bits = vec![0u8; max / 8 + 1];
    for &t in types {
        bits[t as usize / 8] |= 0x80 >> (t % 8);
    }
    let mut out = vec![0, bits.len() as u8];
    out.extend(bits);
    out
}

fn put_record(out: &mut Vec<u8>, r: &Record) {
    put_name(out, &r.name);
    out.extend_from_slice(&r.rtype.to_be_bytes());
    let class = CLASS_IN | if r.flush { CACHE_FLUSH } else { 0 };
    out.extend_from_slice(&class.to_be_bytes());
    out.extend_from_slice(&TTL.to_be_bytes());
    let mut rd = Vec::new();
    match &r.data {
        Rdata::Ptr(n) => put_name(&mut rd, n),
        Rdata::Srv { port, target } => {
            rd.extend_from_slice(&[0, 0, 0, 0]);
            rd.extend_from_slice(&port.to_be_bytes());
            put_name(&mut rd, target);
        }
        Rdata::TxtEmpty => rd.push(0),
        Rdata::Aaaa(a) => rd.extend_from_slice(&a.octets()),
        Rdata::Nsec { next, types } => {
            put_name(&mut rd, next);
            rd.extend(nsec_bitmap(types));
        }
    }
    out.extend_from_slice(&(rd.len() as u16).to_be_bytes());
    out.extend(rd);
}

fn build(answers: &[Record], additional: &[Record]) -> Vec<u8> {
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(&[0, 0, 0x84, 0]); // id 0; QR + AA
    out.extend_from_slice(&[0, 0]); // no questions
    out.extend_from_slice(&(answers.len() as u16).to_be_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&(additional.len() as u16).to_be_bytes());
    for r in answers.iter().chain(additional) {
        put_record(&mut out, r);
    }
    out
}

impl AirDropService {
    fn rec_services_ptr(&self) -> Record {
        Record {
            name: SERVICES.into(),
            rtype: rtype::PTR,
            flush: false,
            data: Rdata::Ptr(AIRDROP.into()),
        }
    }
    fn rec_ptr(&self) -> Record {
        Record {
            name: AIRDROP.into(),
            rtype: rtype::PTR,
            flush: false,
            data: Rdata::Ptr(self.instance_name()),
        }
    }
    fn rec_srv(&self) -> Record {
        Record {
            name: self.instance_name(),
            rtype: rtype::SRV,
            flush: true,
            data: Rdata::Srv {
                port: self.port,
                target: self.host_name(),
            },
        }
    }
    fn rec_txt(&self) -> Record {
        Record {
            name: self.instance_name(),
            rtype: rtype::TXT,
            flush: true,
            data: Rdata::TxtEmpty,
        }
    }
    fn rec_aaaa(&self) -> Record {
        Record {
            name: self.host_name(),
            rtype: rtype::AAAA,
            flush: true,
            data: Rdata::Aaaa(self.addr),
        }
    }
    fn rec_nsec_instance(&self) -> Record {
        Record {
            name: self.instance_name(),
            rtype: rtype::NSEC,
            flush: true,
            data: Rdata::Nsec {
                next: self.instance_name(),
                types: vec![rtype::TXT, rtype::SRV],
            },
        }
    }
    fn rec_nsec_host(&self) -> Record {
        Record {
            name: self.host_name(),
            rtype: rtype::NSEC,
            flush: true,
            data: Rdata::Nsec {
                next: self.host_name(),
                types: vec![rtype::AAAA],
            },
        }
    }

    /// Unsolicited announcement of every record (sent on start-up, twice,
    /// one second apart, per RFC 6762 §8.3).
    pub fn announcement(&self) -> Vec<u8> {
        build(
            &[
                self.rec_txt(),
                self.rec_services_ptr(),
                self.rec_ptr(),
                self.rec_srv(),
                self.rec_aaaa(),
                self.rec_nsec_instance(),
                self.rec_nsec_host(),
            ],
            &[],
        )
    }

    /// "Goodbye" packet: the same records with TTL 0 would be correct; we
    /// rebuild the announcement and zero every TTL.
    pub fn goodbye(&self) -> Vec<u8> {
        let mut p = self.announcement();
        zero_ttls(&mut p);
        p
    }

    /// Answers a query. Returns the response and whether it may be sent by
    /// unicast (every matching question had the QU bit).
    pub fn respond(&self, query: &[u8]) -> Option<(Vec<u8>, bool)> {
        let qs = parse_query(query)?;
        let inst = self.instance_name();
        let host = self.host_name();
        let mut answers: Vec<Record> = Vec::new();
        let mut additional: Vec<Record> = Vec::new();
        let mut all_unicast = true;
        let mut matched = false;
        let is = |q: &Question, name: &str, t: u16| {
            q.name.eq_ignore_ascii_case(name) && (q.qtype == t || q.qtype == rtype::ANY)
        };
        for q in &qs {
            let before = answers.len();
            if is(q, SERVICES, rtype::PTR) {
                answers.push(self.rec_services_ptr());
            }
            if is(q, AIRDROP, rtype::PTR) {
                answers.push(self.rec_ptr());
                additional.extend([
                    self.rec_srv(),
                    self.rec_txt(),
                    self.rec_aaaa(),
                    self.rec_nsec_instance(),
                    self.rec_nsec_host(),
                ]);
            }
            if is(q, &inst, rtype::SRV) {
                answers.push(self.rec_srv());
                additional.push(self.rec_aaaa());
            }
            if is(q, &inst, rtype::TXT) {
                answers.push(self.rec_txt());
            }
            if is(q, &host, rtype::AAAA) {
                answers.push(self.rec_aaaa());
            }
            // We have no IPv4 address on the AWDL link: say so with NSEC.
            if is(q, &host, rtype::A) {
                answers.push(self.rec_nsec_host());
            }
            if answers.len() > before {
                matched = true;
                all_unicast &= q.unicast;
            }
        }
        if !matched {
            return None;
        }
        answers.dedup();
        additional.retain(|r| !answers.contains(r));
        additional.dedup();
        Some((build(&answers, &additional), all_unicast))
    }
}

/// Sets every record TTL in a response we built to 0 (goodbye).
fn zero_ttls(p: &mut [u8]) {
    let count = |i: usize| u16::from_be_bytes([p[i], p[i + 1]]) as usize;
    let n = count(6) + count(8) + count(10);
    let mut pos = 12;
    for _ in 0..n {
        let Some((_, after)) = read_name(p, pos) else {
            return;
        };
        let ttl = after + 4;
        p[ttl..ttl + 4].copy_from_slice(&[0; 4]);
        let rdlen = u16::from_be_bytes([p[ttl + 4], p[ttl + 5]]) as usize;
        pos = ttl + 6 + rdlen;
    }
}

/// Socket side: one IPv6 multicast socket bound to one interface.
pub mod net {
    use super::*;
    use socket2::{Domain, Protocol, Socket, Type};
    use std::net::{SocketAddr, SocketAddrV6, UdpSocket};
    use std::time::Duration;

    /// Opens the mDNS socket on `ifindex` (the `tern0` AWDL interface).
    /// Coexists with avahi through SO_REUSEPORT.
    pub fn open(ifindex: u32) -> std::io::Result<UdpSocket> {
        let s = Socket::new(Domain::IPV6, Type::DGRAM, Some(Protocol::UDP))?;
        s.set_reuse_address(true)?;
        s.set_reuse_port(true)?;
        s.set_only_v6(true)?;
        s.bind(&SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, MDNS_PORT, 0, 0)).into())?;
        s.join_multicast_v6(&MDNS_V6_GROUP, ifindex)?;
        s.set_multicast_if_v6(ifindex)?;
        s.set_multicast_hops_v6(255)?;
        s.set_multicast_loop_v6(false)?;
        s.set_read_timeout(Some(Duration::from_millis(500)))?;
        Ok(s.into())
    }

    /// Announces, then answers queries until `stop` returns true; sends a
    /// goodbye on the way out.
    pub fn serve(
        sock: &UdpSocket,
        ifindex: u32,
        svc: &AirDropService,
        mut stop: impl FnMut() -> bool,
    ) -> std::io::Result<()> {
        let group = SocketAddrV6::new(MDNS_V6_GROUP, MDNS_PORT, 0, ifindex);
        for i in 0..2 {
            if i > 0 {
                std::thread::sleep(Duration::from_secs(1));
            }
            sock.send_to(&svc.announcement(), group)?;
        }
        let mut buf = [0u8; 9000];
        while !stop() {
            let (n, from) = match sock.recv_from(&mut buf) {
                Ok(v) => v,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(e),
            };
            // Only answer queries that arrived on our link.
            if let SocketAddr::V6(f) = from {
                if f.scope_id() != 0 && f.scope_id() != ifindex {
                    continue;
                }
            }
            if let Some((reply, unicast)) = svc.respond(&buf[..n]) {
                let to: SocketAddr = if unicast { from } else { group.into() };
                sock.send_to(&reply, to)?;
            }
        }
        sock.send_to(&svc.goodbye(), group)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svc() -> AirDropService {
        AirDropService {
            instance_id: "0123456789ab".into(),
            host_uuid: "11111111-2222-4333-8444-555555555555".into(),
            port: AIRDROP_PORT,
            addr: link_local_from_mac([0x02, 0x11, 0x22, 0x33, 0x44, 0x55]),
        }
    }

    /// Parses a response we built into (name, type, flush, ttl, rdata).
    fn records(p: &[u8]) -> Vec<(String, u16, bool, u32, Vec<u8>)> {
        let n = (1..=3)
            .map(|i| u16::from_be_bytes([p[4 + 2 * i], p[5 + 2 * i]]) as usize)
            .sum::<usize>();
        let mut pos = 12;
        let mut out = Vec::new();
        for _ in 0..n {
            let (name, a) = read_name(p, pos).unwrap();
            let t = u16::from_be_bytes([p[a], p[a + 1]]);
            let class = u16::from_be_bytes([p[a + 2], p[a + 3]]);
            let ttl = u32::from_be_bytes(p[a + 4..a + 8].try_into().unwrap());
            let len = u16::from_be_bytes([p[a + 8], p[a + 9]]) as usize;
            out.push((
                name,
                t,
                class & 0x8000 != 0,
                ttl,
                p[a + 10..a + 10 + len].to_vec(),
            ));
            pos = a + 10 + len;
        }
        assert_eq!(pos, p.len(), "no trailing bytes");
        out
    }

    /// A query as iOS sends it: name compression and the QU bit.
    fn query(names: &[(&str, u16)], qu: bool) -> Vec<u8> {
        let mut q = vec![0, 0, 0, 0, 0, names.len() as u8, 0, 0, 0, 0, 0, 0];
        for (n, t) in names {
            put_name(&mut q, n);
            q.extend_from_slice(&t.to_be_bytes());
            q.extend_from_slice(&(1u16 | if qu { 0x8000 } else { 0 }).to_be_bytes());
        }
        q
    }

    #[test]
    fn link_local_matches_ios_eui64() {
        // From E0b: AWDL MAC be:79:04:0b:f9:2f announced fe80::bc79:4ff:fe0b:f92f.
        let a = link_local_from_mac([0xbe, 0x79, 0x04, 0x0b, 0xf9, 0x2f]);
        assert_eq!(a, "fe80::bc79:4ff:fe0b:f92f".parse::<Ipv6Addr>().unwrap());
    }

    #[test]
    fn random_identity_has_ios_shape() {
        let s = AirDropService::random(Ipv6Addr::LOCALHOST).unwrap();
        assert_eq!(s.instance_id.len(), 12);
        assert!(
            s.instance_id
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_eq!(s.host_uuid.len(), 36);
        assert_eq!(&s.host_uuid[14..15], "4");
        assert_ne!(s, AirDropService::random(Ipv6Addr::LOCALHOST).unwrap());
    }

    #[test]
    fn announcement_matches_ios_receivers() {
        let s = svc();
        let r = records(&s.announcement());
        let get = |n: &str, t: u16| r.iter().find(|x| x.0 == n && x.1 == t).unwrap().clone();
        let inst = "0123456789ab._airdrop._tcp.local";
        let host = "11111111-2222-4333-8444-555555555555.local";
        // shared PTRs: no cache-flush; unique records: cache-flush; TTL 4500
        assert!(!get("_airdrop._tcp.local", rtype::PTR).2);
        assert!(!get("_services._dns-sd._udp.local", rtype::PTR).2);
        let srv = get(inst, rtype::SRV);
        assert!(srv.2);
        assert_eq!(srv.3, 4500);
        assert_eq!(&srv.4[4..6], &8770u16.to_be_bytes());
        assert_eq!(get(inst, rtype::TXT).4, vec![0], "empty TXT like iOS");
        assert_eq!(get(host, rtype::AAAA).4, s.addr.octets().to_vec());
        // NSEC bitmaps: instance {TXT, SRV}, host {AAAA}
        let nsec = get(inst, rtype::NSEC).4;
        assert_eq!(&nsec[nsec.len() - 7..], &[0, 5, 0, 0, 0x80, 0, 0x40]);
        let nsec = get(host, rtype::NSEC).4;
        assert_eq!(&nsec[nsec.len() - 6..], &[0, 4, 0, 0, 0, 0x08]);
    }

    #[test]
    fn browse_gets_ptr_plus_everything_needed_to_connect() {
        let s = svc();
        let (p, unicast) = s
            .respond(&query(&[("_airdrop._tcp.local", rtype::PTR)], true))
            .unwrap();
        assert!(unicast);
        let r = records(&p);
        assert_eq!(u16::from_be_bytes([p[6], p[7]]), 1, "one answer");
        for t in [rtype::SRV, rtype::TXT, rtype::AAAA] {
            assert!(r.iter().any(|x| x.1 == t), "additional {t}");
        }
    }

    #[test]
    fn case_insensitive_and_compressed_names() {
        let s = svc();
        // Question 2 uses a pointer back into question 1's "_airdrop._tcp.local".
        let mut q = vec![0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0];
        put_name(&mut q, "_AirDrop._TCP.local");
        q.extend_from_slice(&[0, 12, 0, 1]);
        q.push(12);
        q.extend_from_slice(s.instance_id.as_bytes());
        q.extend_from_slice(&[0xc0, 12]);
        q.extend_from_slice(&[0, 33, 0, 1]);
        let (p, unicast) = s.respond(&q).unwrap();
        assert!(!unicast);
        let r = records(&p);
        assert!(r.iter().any(|x| x.1 == rtype::PTR));
        assert!(r.iter().any(|x| x.1 == rtype::SRV));
    }

    #[test]
    fn ignores_other_services_responses_and_garbage() {
        let s = svc();
        assert!(
            s.respond(&query(&[("_companion-link._tcp.local", rtype::PTR)], false))
                .is_none()
        );
        let mut resp = query(&[("_airdrop._tcp.local", rtype::PTR)], false);
        resp[2] = 0x84;
        assert!(s.respond(&resp).is_none(), "responses are not queries");
        // pointer loop
        let mut lp = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0xc0, 12, 0, 12, 0, 1];
        assert!(s.respond(&lp).is_none());
        lp.truncate(13);
        assert!(s.respond(&lp).is_none());
        for n in 0..40 {
            let _ = s.respond(&vec![0xff; n]);
        }
    }

    #[test]
    fn goodbye_zeroes_every_ttl() {
        let r = records(&svc().goodbye());
        assert!(!r.is_empty());
        assert!(r.iter().all(|x| x.3 == 0));
    }
}
