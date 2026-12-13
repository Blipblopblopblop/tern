//! Writes our mDNS announcement and a browse reply to files, so they can be
//! checked with an independent dissector:
//!
//!   cargo run -p tern-airdrop --example mdns_packet -- /tmp/out
//!   od -Ax -tx1 -v /tmp/out.announce | text2pcap -6 fe80::1,ff02::fb -u 5353,5353 - a.pcap
//!   tshark -r a.pcap -V -Y mdns

use tern_airdrop::mdns::{AirDropService, link_local_from_mac};

fn main() {
    let base = std::env::args()
        .nth(1)
        .expect("usage: mdns_packet <output-prefix>");
    let svc = AirDropService::random(link_local_from_mac([0x02, 0, 0, 0, 0, 1])).unwrap();
    std::fs::write(format!("{base}.announce"), svc.announcement()).unwrap();
    // A browse query: _airdrop._tcp.local PTR, QU bit set.
    let mut q = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for l in ["_airdrop", "_tcp", "local"] {
        q.push(l.len() as u8);
        q.extend_from_slice(l.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 12, 0x80, 1]);
    std::fs::write(format!("{base}.reply"), svc.respond(&q).unwrap().0).unwrap();
}
