//! Decodes every AWDL action and data frame in a classic pcap file (radiotap link
//! type) with `tern-awdl`, and prints statistics. Used to verify the codec
//! against real captures (TN-RES-001 E0). Make the input with:
//!
//!   tshark -r capture.pcapng -Y 'wlan.bssid == 00:25:00:ff:94:73' -F pcap -w awdl.pcap
//!
//! usage: cargo run -p tern-awdl --example decode_pcap -- awdl.pcap

use std::collections::BTreeMap;

use tern_awdl::{AWDL_BSSID, ActionFrame, Arpa, DataFrame, VersionInfo, tlv};

const LINKTYPE_RADIOTAP: u32 = 127;
const RADIOTAP_FLAGS_FCS: u8 = 0x10;

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// Returns (radiotap length, frame has trailing FCS).
fn radiotap(pkt: &[u8]) -> Option<(usize, bool)> {
    if pkt.len() < 8 {
        return None;
    }
    let len = u16le(pkt, 2) as usize;
    if len < 8 || len > pkt.len() {
        return None;
    }
    let first_present = u32le(pkt, 4);
    // Skip extended present words (bit 31 set means another word follows).
    let mut off = 4;
    while u32le(pkt, off) & (1 << 31) != 0 {
        off += 4;
        if off + 4 > len {
            return None;
        }
    }
    off += 4;
    // Field 0 TSFT (u64, 8-aligned) precedes field 1 Flags (u8).
    if first_present & 1 != 0 {
        off = (off + 7) & !7;
        off += 8;
    }
    let fcs = first_present & 2 != 0 && pkt.get(off).is_some_and(|f| f & RADIOTAP_FLAGS_FCS != 0);
    Some((len, fcs))
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: decode_pcap <file.pcap>");
    let data = std::fs::read(&path).expect("read pcap");
    assert!(
        data.len() >= 24 && u32le(&data, 0) == 0xa1b2_c3d4,
        "need little-endian classic pcap"
    );
    assert_eq!(
        u32le(&data, 20),
        LINKTYPE_RADIOTAP,
        "need radiotap link type"
    );

    let (mut total, mut ok, mut not_action) = (0usize, 0usize, 0usize);
    let (mut data_total, mut data_ok, mut mdns) = (0usize, 0usize, 0usize);
    let mut ethertypes: BTreeMap<u16, usize> = BTreeMap::new();
    let mut data_errors: BTreeMap<String, usize> = BTreeMap::new();
    let mut errors: BTreeMap<String, usize> = BTreeMap::new();
    let mut tlv_types: BTreeMap<u8, usize> = BTreeMap::new();
    let mut subtypes: BTreeMap<String, usize> = BTreeMap::new();
    let mut hosts: BTreeMap<String, usize> = BTreeMap::new();
    let mut classes: BTreeMap<u8, usize> = BTreeMap::new();
    // transmitter -> (frames, TLV types seen)
    let mut peers: BTreeMap<String, (usize, std::collections::BTreeSet<u8>)> = BTreeMap::new();

    let mut off = 24;
    while off + 16 <= data.len() {
        let incl = u32le(&data, off + 8) as usize;
        let pkt = &data[off + 16..(off + 16 + incl).min(data.len())];
        off += 16 + incl;
        let Some((rt_len, fcs)) = radiotap(pkt) else {
            continue;
        };
        let mut frame = &pkt[rt_len.min(pkt.len())..];
        if fcs && frame.len() >= 4 {
            frame = &frame[..frame.len() - 4];
        }
        // Data frames (type 2): 24-byte header, +2 for QoS subtypes.
        if frame.len() >= 24 && frame[0] & 0x0c == 0x08 && frame[16..22] == AWDL_BSSID {
            let hdr = if frame[0] & 0x80 != 0 { 26 } else { 24 };
            if frame[0] & 0x40 != 0 || frame.len() <= hdr {
                continue; // null / no payload
            }
            data_total += 1;
            match DataFrame::parse(&frame[hdr..]) {
                Ok(d) => {
                    data_ok += 1;
                    *ethertypes.entry(d.ethertype).or_default() += 1;
                    // IPv6 (next header UDP) to port 5353 is mDNS.
                    let p = d.payload;
                    if d.ethertype == 0x86dd
                        && p.len() >= 44
                        && p[6] == 17
                        && u16::from_be_bytes([p[42], p[43]]) == 5353
                    {
                        mdns += 1;
                    }
                }
                Err(e) => *data_errors.entry(e.to_string()).or_default() += 1,
            }
            continue;
        }
        // 802.11 management header: 24 bytes; frame control 0xd0 = action.
        if frame.len() < 24 || frame[0] != 0xd0 {
            not_action += 1;
            continue;
        }
        total += 1;
        match ActionFrame::parse(&frame[24..]) {
            Ok(f) => {
                ok += 1;
                let ta = frame[10..16]
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<Vec<_>>()
                    .join(":");
                let peer = peers.entry(ta).or_default();
                peer.0 += 1;
                peer.1.extend(f.tlvs.iter().map(|t| t.ty));
                *subtypes.entry(format!("{:?}", f.subtype)).or_default() += 1;
                for t in &f.tlvs {
                    *tlv_types.entry(t.ty).or_default() += 1;
                }
                if let Some(a) = f.tlv(tlv::ARPA).and_then(|t| Arpa::parse(t).ok()) {
                    *hosts.entry(a.labels.join(".")).or_default() += 1;
                }
                if let Some(v) = f.tlv(tlv::VERSION).and_then(|t| VersionInfo::parse(t).ok()) {
                    *classes.entry(v.device_class).or_default() += 1;
                }
            }
            Err(e) => *errors.entry(e.to_string()).or_default() += 1,
        }
    }

    println!("action frames: {total}, decoded: {ok}, other frames skipped: {not_action}");
    println!(
        "data frames: {data_total}, decoded: {data_ok}, ethertypes: {:?}, mDNS: {mdns}",
        ethertypes
            .iter()
            .map(|(t, n)| format!("{t:#06x}: {n}"))
            .collect::<Vec<_>>()
    );
    if !data_errors.is_empty() {
        println!("data errors: {data_errors:?}");
    }
    println!("subtypes: {subtypes:?}");
    println!("TLV types (type: count): {tlv_types:?}");
    println!("device classes: {classes:?}");
    println!("hosts (ARPA): {hosts:?}");
    for (ta, (n, types)) in &peers {
        println!("peer {ta}: {n} frames, TLV types {types:?}");
    }
    if !errors.is_empty() {
        println!("errors: {errors:?}");
    }
}
