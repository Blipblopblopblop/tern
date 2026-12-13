//! `tern-lab`: AWDL link experiments on real hardware (root only).
//!
//! - `ifaces`: list wireless interfaces and wdevs
//! - `listen`: register for AWDL action frames on an interface and decode
//!   what arrives (optionally holding a channel with remain-on-channel)
//! - `tx-probe`: try to transmit an AWDL action frame through nl80211 and
//!   report exactly what the kernel says
//! - `inject`: transmit the same frame by injection on a monitor interface
//!
//! Results feed TN-RES-001 (E2b, E2c). Nothing here is product code.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use tern_awdl::{AWDL_BSSID, ActionFrame, Subtype, Tlv, VERSION_1_0, tlv};
use tern_nl80211::frames::{Event, Interface, Nl80211};

/// Body prefix of every AWDL action frame: vendor category, WFA OUI, AWDL.
const AWDL_MATCH: [u8; 5] = [0x7f, 0x00, 0x17, 0xf2, 0x08];
const ACTION: u16 = 0x00d0;

#[derive(Debug, Parser)]
#[command(version, about = "AWDL link experiments (root only)")]
struct Args {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// List wireless interfaces and wdevs.
    Ifaces,
    /// Receive and decode AWDL action frames.
    Listen {
        /// Interface name, or wdev:<id> for a P2P-device.
        #[arg(long)]
        on: String,
        #[arg(long, default_value_t = 20)]
        secs: u64,
        /// Hold this frequency with remain-on-channel (MHz).
        #[arg(long)]
        freq: Option<u32>,
        #[arg(long, default_value_t = 500)]
        roc_ms: u32,
        /// Also ask for broadcast/multicast frames.
        #[arg(long)]
        multicast: bool,
    },
    /// Transmit AWDL action frames through NL80211_CMD_FRAME.
    TxProbe {
        #[arg(long)]
        on: String,
        #[arg(long)]
        freq: Option<u32>,
        #[arg(long, default_value_t = 5)]
        count: u32,
        /// Unicast to this MAC instead of broadcast.
        #[arg(long)]
        to: Option<String>,
        /// Ask for TX status even for broadcast (omit DONT_WAIT_FOR_ACK).
        #[arg(long)]
        wait_ack: bool,
    },
    /// Transmit AWDL action frames by injection on a monitor interface.
    Inject {
        /// Monitor interface name.
        #[arg(long)]
        on: String,
        /// Source MAC to put in the frame (defaults to the interface's).
        #[arg(long)]
        src: Option<String>,
        #[arg(long, default_value_t = 5)]
        count: u32,
    },
}

fn mac_str(m: &[u8]) -> String {
    m.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn parse_mac(s: &str) -> Result<[u8; 6], String> {
    let v: Vec<u8> = s
        .split(':')
        .map(|p| u8::from_str_radix(p, 16))
        .collect::<Result<_, _>>()
        .map_err(|e| format!("bad MAC {s}: {e}"))?;
    v.try_into().map_err(|_| format!("bad MAC {s}"))
}

fn iftype_name(t: u32) -> &'static str {
    tern_nl80211::iftype::name(t as u16)
}

fn find(nl: &mut Nl80211, on: &str) -> Result<Interface, String> {
    let all = nl
        .interfaces()
        .map_err(|e| format!("list interfaces: {e}"))?;
    if let Some(w) = on.strip_prefix("wdev:") {
        let id: u64 = w.parse().map_err(|_| format!("bad wdev id {w}"))?;
        return all
            .into_iter()
            .find(|i| i.wdev == id)
            .ok_or(format!("no wdev {id}"));
    }
    all.into_iter()
        .find(|i| i.name.as_deref() == Some(on))
        .ok_or(format!("no interface {on}"))
}

/// A minimal AWDL PSF: Version (21) and Arpa (16) TLVs only. Enough to test
/// whether the kernel and firmware will send it; not enough to join a
/// cluster (that needs sync and election parameters, E3).
fn probe_frame(src: [u8; 6], dst: [u8; 6]) -> Vec<u8> {
    // flags, "tern-lab-prob", pointer to the ".local" suffix (as iOS does)
    const ARPA: [u8; 17] = [
        0x03, 13, b't', b'e', b'r', b'n', b'-', b'l', b'a', b'b', b'-', b'p', b'r', b'o', b'b',
        0xc0, 0x0c,
    ];
    let mut f = vec![0xd0, 0x00, 0x00, 0x00];
    f.extend_from_slice(&dst);
    f.extend_from_slice(&src);
    f.extend_from_slice(&AWDL_BSSID);
    f.extend_from_slice(&[0, 0]); // sequence control (filled in by the stack)
    let body = ActionFrame {
        version: VERSION_1_0,
        subtype: Subtype::Psf,
        phy_tx_time: 0,
        target_tx_time: 0,
        tlvs: vec![
            Tlv {
                ty: tlv::VERSION,
                value: &[0x3e, 0x01],
            },
            Tlv {
                ty: tlv::ARPA,
                value: &ARPA,
            },
        ],
        padding: 0,
    };
    body.encode(&mut f);
    f
}

fn ifaces() -> Result<(), String> {
    let mut nl = Nl80211::connect().map_err(|e| e.to_string())?;
    for i in nl.interfaces().map_err(|e| e.to_string())? {
        println!(
            "phy{} wdev:{} {:<14} {:<11} {}",
            i.wiphy,
            i.wdev,
            i.name.as_deref().unwrap_or("(no netdev)"),
            iftype_name(i.iftype),
            mac_str(&i.mac)
        );
    }
    Ok(())
}

#[derive(Default)]
struct PeerStats {
    frames: usize,
    psf: usize,
    mif: usize,
    rssi_sum: i64,
    freqs: BTreeMap<u32, usize>,
    host: Option<String>,
}

fn listen(
    on: &str,
    secs: u64,
    freq: Option<u32>,
    roc_ms: u32,
    multicast: bool,
) -> Result<(), String> {
    let mut events = Nl80211::connect().map_err(|e| e.to_string())?;
    let mut control = Nl80211::connect().map_err(|e| e.to_string())?;
    let iface = find(&mut events, on)?;
    let target = iface.target();
    println!(
        "listening on {} ({}, {}) for {secs}s{}",
        on,
        iftype_name(iface.iftype),
        mac_str(&iface.mac),
        freq.map(|f| format!(", holding {f} MHz"))
            .unwrap_or_default()
    );
    match events.register_frame(target, ACTION, &AWDL_MATCH, multicast) {
        Ok(()) => println!(
            "register_frame(action, AWDL prefix{}): ok",
            if multicast { ", multicast" } else { "" }
        ),
        Err(e) => return Err(format!("register_frame failed: {e}")),
    }

    let end = Instant::now() + Duration::from_secs(secs);
    let mut roc_until = Instant::now();
    let mut peers: BTreeMap<String, PeerStats> = BTreeMap::new();
    let (mut total, mut bad, mut roc_ok, mut roc_err) = (0usize, 0usize, 0usize, None);
    while Instant::now() < end {
        if let Some(f) = freq {
            if Instant::now() >= roc_until {
                match control.remain_on_channel(target, f, roc_ms) {
                    Ok(_) => roc_ok += 1,
                    Err(e) => {
                        roc_err.get_or_insert(e.to_string());
                    }
                }
                roc_until = Instant::now() + Duration::from_millis(u64::from(roc_ms));
            }
        }
        for ev in events
            .recv_events(Duration::from_millis(100))
            .map_err(|e| e.to_string())?
        {
            let Event::Frame {
                freq,
                signal_dbm,
                frame,
            } = ev
            else {
                continue;
            };
            if frame.len() < 24 {
                continue;
            }
            total += 1;
            let ta = mac_str(&frame[10..16]);
            let p = peers.entry(ta).or_default();
            p.frames += 1;
            p.rssi_sum += i64::from(signal_dbm.unwrap_or(0));
            if let Some(f) = freq {
                *p.freqs.entry(f).or_default() += 1;
            }
            match ActionFrame::parse(&frame[24..]) {
                Ok(a) => {
                    match a.subtype {
                        Subtype::Psf => p.psf += 1,
                        Subtype::Mif => p.mif += 1,
                        Subtype::Other(_) => {}
                    }
                    if let Some(h) = a
                        .tlv(tlv::ARPA)
                        .and_then(|t| tern_awdl::Arpa::parse(t).ok())
                    {
                        p.host = Some(h.labels.join("."));
                    }
                }
                Err(_) => bad += 1,
            }
        }
    }
    if freq.is_some() {
        println!(
            "remain_on_channel: {roc_ok} ok{}",
            roc_err
                .map(|e| format!(", first error: {e}"))
                .unwrap_or_default()
        );
    }
    println!("AWDL action frames received: {total} (undecodable: {bad})");
    for (ta, p) in &peers {
        println!(
            "  {ta}: {} frames (PSF {}, MIF {}), avg {} dBm, freqs {:?}, host {}",
            p.frames,
            p.psf,
            p.mif,
            p.rssi_sum / p.frames.max(1) as i64,
            p.freqs,
            p.host
                .as_deref()
                .map(|h| &h[..h.len().min(8)])
                .unwrap_or("-")
        );
    }
    Ok(())
}

fn tx_probe(
    on: &str,
    freq: Option<u32>,
    count: u32,
    to: Option<String>,
    wait_ack: bool,
) -> Result<(), String> {
    // TX status events come back on the socket that sent the frame.
    let mut nl = Nl80211::connect().map_err(|e| e.to_string())?;
    let iface = find(&mut nl, on)?;
    let dst = to
        .as_deref()
        .map(parse_mac)
        .transpose()?
        .unwrap_or([0xff; 6]);
    let frame = probe_frame(iface.mac, dst);
    println!(
        "tx-probe on {on} ({}), {} -> {}, {} bytes",
        iftype_name(iface.iftype),
        mac_str(&iface.mac),
        mac_str(&dst),
        frame.len()
    );
    let no_ack = dst == [0xff; 6] && !wait_ack;
    let mut results: BTreeMap<String, u32> = BTreeMap::new();
    let mut cookies = Vec::new();
    for _ in 0..count {
        match // OFFCHANNEL_TX_OK without a frequency is EINVAL in nl80211.
        nl.send_frame(iface.target(), freq, &frame, freq.is_some(), no_ack) {
            Ok(c) => {
                *results.entry("accepted".into()).or_default() += 1;
                cookies.push(c);
            }
            Err(e) => *results.entry(format!("error: {e}")).or_default() += 1,
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let (mut acked, mut unacked) = (0, 0);
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end {
        for ev in nl
            .recv_events(Duration::from_millis(100))
            .map_err(|e| e.to_string())?
        {
            if let Event::TxStatus { acked: a, .. } = ev {
                if a { acked += 1 } else { unacked += 1 }
            }
        }
    }
    println!("send_frame results: {results:?}");
    println!(
        "tx status events: acked {acked}, not acked {unacked} (broadcast frames are never acked)"
    );
    Ok(())
}

fn inject(on: &str, src: Option<String>, count: u32) -> Result<(), String> {
    let mut nl = Nl80211::connect().map_err(|e| e.to_string())?;
    let iface = find(&mut nl, on)?;
    let ifindex = iface.ifindex.ok_or("monitor interface has no netdev")?;
    let src = src
        .as_deref()
        .map(parse_mac)
        .transpose()?
        .unwrap_or(iface.mac);
    let mut pkt = vec![0u8, 0, 8, 0, 0, 0, 0, 0]; // minimal radiotap header
    pkt.extend(probe_frame(src, [0xff; 6]));

    // SAFETY: plain socket(2); checked before use.
    let fd = unsafe {
        libc::socket(
            libc::AF_PACKET,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            (libc::ETH_P_ALL as u16).to_be() as i32,
        )
    };
    if fd < 0 {
        return Err(format!("socket: {}", std::io::Error::last_os_error()));
    }
    // SAFETY: zeroed sockaddr_ll is valid; fields set below.
    let mut sll: libc::sockaddr_ll = unsafe { std::mem::zeroed() };
    sll.sll_family = libc::AF_PACKET as u16;
    sll.sll_ifindex = ifindex as i32;
    sll.sll_protocol = (libc::ETH_P_ALL as u16).to_be();
    let mut ok = 0;
    let mut err = None;
    for _ in 0..count {
        // SAFETY: valid fd, buffer and sockaddr_ll of the given length.
        let n = unsafe {
            libc::sendto(
                fd,
                pkt.as_ptr().cast(),
                pkt.len(),
                0,
                (&raw const sll).cast(),
                std::mem::size_of::<libc::sockaddr_ll>() as u32,
            )
        };
        if n < 0 {
            err.get_or_insert(std::io::Error::last_os_error().to_string());
        } else {
            ok += 1;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // SAFETY: closing the fd we opened.
    unsafe { libc::close(fd) };
    println!(
        "inject on {on}: {ok}/{count} sent by the kernel{}",
        err.map(|e| format!(", first error: {e}"))
            .unwrap_or_default()
    );
    Ok(())
}

fn main() -> ExitCode {
    let r = match Args::parse().cmd {
        Cmd::Ifaces => ifaces(),
        Cmd::Listen {
            on,
            secs,
            freq,
            roc_ms,
            multicast,
        } => listen(&on, secs, freq, roc_ms, multicast),
        Cmd::TxProbe {
            on,
            freq,
            count,
            to,
            wait_ack,
        } => tx_probe(&on, freq, count, to, wait_ack),
        Cmd::Inject { on, src, count } => inject(&on, src, count),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tern-lab: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_frame_is_a_valid_awdl_action_frame() {
        let f = probe_frame([2, 0, 0, 0, 0, 1], [0xff; 6]);
        assert_eq!(f[0], 0xd0);
        assert_eq!(&f[16..22], &AWDL_BSSID);
        assert_eq!(&f[24..29], &AWDL_MATCH);
        let a = ActionFrame::parse(&f[24..]).unwrap();
        let h = tern_awdl::Arpa::parse(a.tlv(tlv::ARPA).unwrap()).unwrap();
        assert_eq!(h.labels, ["tern-lab-prob"]);
    }

    #[test]
    fn mac_parsing() {
        assert_eq!(
            parse_mac("02:00:00:00:00:ff").unwrap(),
            [2, 0, 0, 0, 0, 0xff]
        );
        assert!(parse_mac("02:00").is_err());
        assert!(parse_mac("zz:00:00:00:00:00").is_err());
    }
}
