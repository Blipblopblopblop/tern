//! Management-frame I/O through nl80211: list interfaces, register for
//! action frames, remain on a channel, transmit frames, and receive the
//! resulting events. Used by `tern-lab` (TN-RES-001 E2b/E2c).
//!
//! Frames registered on a socket are delivered only to that socket, so
//! keep one [`Nl80211`] for registrations and events, and another for
//! requests (`remain_on_channel`, `send_frame`), whose replies would
//! otherwise interleave with frame events.

use std::io;
use std::time::Duration;

use crate::netlink::{GenlSocket, attr_str, attr_u32, attrs, put_attr};

pub mod cmd {
    pub const GET_INTERFACE: u8 = 5;
    pub const REMAIN_ON_CHANNEL: u8 = 55;
    pub const CANCEL_REMAIN_ON_CHANNEL: u8 = 56;
    pub const REGISTER_FRAME: u8 = 58;
    pub const FRAME: u8 = 59;
    pub const FRAME_TX_STATUS: u8 = 60;
}

pub mod attr {
    pub const WIPHY: u16 = 1;
    pub const IFINDEX: u16 = 3;
    pub const IFNAME: u16 = 4;
    pub const IFTYPE: u16 = 5;
    pub const MAC: u16 = 6;
    pub const WIPHY_FREQ: u16 = 38;
    pub const FRAME: u16 = 51;
    pub const FRAME_MATCH: u16 = 91;
    pub const ACK: u16 = 92;
    pub const DURATION: u16 = 87;
    pub const COOKIE: u16 = 88;
    pub const FRAME_TYPE: u16 = 101;
    pub const OFFCHANNEL_TX_OK: u16 = 108;
    pub const DONT_WAIT_FOR_ACK: u16 = 142;
    pub const RX_SIGNAL_DBM: u16 = 151;
    pub const WDEV: u16 = 153;
    pub const RECEIVE_MULTICAST: u16 = 289;
}

/// Which interface a command targets: a netdev, or a wdev without one
/// (P2P-device).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Ifindex(u32),
    Wdev(u64),
}

impl Target {
    fn put(self, buf: &mut Vec<u8>) {
        match self {
            Self::Ifindex(i) => put_attr(buf, attr::IFINDEX, &i.to_ne_bytes()),
            Self::Wdev(w) => put_attr(buf, attr::WDEV, &w.to_ne_bytes()),
        }
    }
}

/// One wireless interface (netdev or wdev-only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    pub wiphy: u32,
    pub wdev: u64,
    pub ifindex: Option<u32>,
    pub name: Option<String>,
    pub iftype: u32,
    pub mac: [u8; 6],
}

impl Interface {
    /// Netdev if there is one, else the wdev.
    pub fn target(&self) -> Target {
        self.ifindex
            .map_or(Target::Wdev(self.wdev), Target::Ifindex)
    }
}

/// Events delivered to the registering socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A received management frame (full 802.11 frame, no FCS).
    Frame {
        freq: Option<u32>,
        signal_dbm: Option<i32>,
        frame: Vec<u8>,
    },
    TxStatus {
        cookie: u64,
        acked: bool,
    },
    RemainOnChannel {
        cookie: u64,
        freq: Option<u32>,
        duration: Option<u32>,
    },
    RemainOnChannelEnded {
        cookie: u64,
    },
    Other {
        cmd: u8,
    },
}

fn u64_attr(p: &[u8]) -> Option<u64> {
    Some(u64::from_ne_bytes(p.get(..8)?.try_into().ok()?))
}

/// Parses one nl80211 message into an [`Event`].
pub fn parse_event(cmd_id: u8, payload: &[u8]) -> Event {
    let find = |t: u16| attrs(payload).find(|(a, _)| *a == t).map(|(_, p)| p);
    let cookie = find(attr::COOKIE).and_then(u64_attr).unwrap_or(0);
    match cmd_id {
        cmd::FRAME => Event::Frame {
            freq: find(attr::WIPHY_FREQ).and_then(attr_u32),
            signal_dbm: find(attr::RX_SIGNAL_DBM)
                .and_then(attr_u32)
                .map(|v| v as i32),
            frame: find(attr::FRAME).unwrap_or_default().to_vec(),
        },
        cmd::FRAME_TX_STATUS => Event::TxStatus {
            cookie,
            acked: find(attr::ACK).is_some(),
        },
        cmd::REMAIN_ON_CHANNEL => Event::RemainOnChannel {
            cookie,
            freq: find(attr::WIPHY_FREQ).and_then(attr_u32),
            duration: find(attr::DURATION).and_then(attr_u32),
        },
        cmd::CANCEL_REMAIN_ON_CHANNEL => Event::RemainOnChannelEnded { cookie },
        other => Event::Other { cmd: other },
    }
}

/// An nl80211 socket.
#[derive(Debug)]
pub struct Nl80211 {
    sock: GenlSocket,
    family: u16,
}

impl Nl80211 {
    pub fn connect() -> io::Result<Self> {
        let mut sock = GenlSocket::connect()?;
        let family = sock.resolve_family("nl80211")?;
        Ok(Self { sock, family })
    }

    pub fn interfaces(&mut self) -> io::Result<Vec<Interface>> {
        let msgs = self
            .sock
            .request(self.family, cmd::GET_INTERFACE, 0, &[], true)?;
        let mut out = Vec::new();
        for m in &msgs {
            let mut i = Interface {
                wiphy: 0,
                wdev: 0,
                ifindex: None,
                name: None,
                iftype: 0,
                mac: [0; 6],
            };
            for (t, p) in attrs(m) {
                match t {
                    attr::WIPHY => i.wiphy = attr_u32(p).unwrap_or(0),
                    attr::WDEV => i.wdev = u64_attr(p).unwrap_or(0),
                    attr::IFINDEX => i.ifindex = attr_u32(p),
                    attr::IFNAME => i.name = Some(attr_str(p)),
                    attr::IFTYPE => i.iftype = attr_u32(p).unwrap_or(0),
                    attr::MAC if p.len() >= 6 => i.mac.copy_from_slice(&p[..6]),
                    _ => {}
                }
            }
            out.push(i);
        }
        Ok(out)
    }

    /// Asks for management frames of `frame_type` (e.g. 0x00d0 action)
    /// whose body starts with `pattern`. `multicast` also asks for
    /// broadcast/multicast frames where the driver supports it.
    pub fn register_frame(
        &mut self,
        target: Target,
        frame_type: u16,
        pattern: &[u8],
        multicast: bool,
    ) -> io::Result<()> {
        let mut a = Vec::new();
        target.put(&mut a);
        put_attr(&mut a, attr::FRAME_TYPE, &frame_type.to_ne_bytes());
        put_attr(&mut a, attr::FRAME_MATCH, pattern);
        if multicast {
            put_attr(&mut a, attr::RECEIVE_MULTICAST, &[]);
        }
        self.sock
            .request(self.family, cmd::REGISTER_FRAME, 0, &a, false)
            .map(|_| ())
    }

    /// Stays on `freq` for `ms` milliseconds. Returns the cookie.
    pub fn remain_on_channel(&mut self, target: Target, freq: u32, ms: u32) -> io::Result<u64> {
        let mut a = Vec::new();
        target.put(&mut a);
        put_attr(&mut a, attr::WIPHY_FREQ, &freq.to_ne_bytes());
        put_attr(&mut a, attr::DURATION, &ms.to_ne_bytes());
        let r = self
            .sock
            .request(self.family, cmd::REMAIN_ON_CHANNEL, 0, &a, false)?;
        Ok(cookie_of(&r))
    }

    /// Transmits a full 802.11 management frame. Returns the cookie used in
    /// the matching [`Event::TxStatus`] (0 if none was requested).
    pub fn send_frame(
        &mut self,
        target: Target,
        freq: Option<u32>,
        frame: &[u8],
        offchannel_ok: bool,
        no_ack: bool,
    ) -> io::Result<u64> {
        let mut a = Vec::new();
        target.put(&mut a);
        if let Some(f) = freq {
            put_attr(&mut a, attr::WIPHY_FREQ, &f.to_ne_bytes());
        }
        put_attr(&mut a, attr::FRAME, frame);
        if offchannel_ok {
            put_attr(&mut a, attr::OFFCHANNEL_TX_OK, &[]);
        }
        if no_ack {
            put_attr(&mut a, attr::DONT_WAIT_FOR_ACK, &[]);
        }
        let r = self.sock.request(self.family, cmd::FRAME, 0, &a, false)?;
        Ok(cookie_of(&r))
    }

    /// Waits up to `timeout` for events (frames, TX status, ROC).
    pub fn recv_events(&mut self, timeout: Duration) -> io::Result<Vec<Event>> {
        let msgs = self.sock.recv_unsolicited(self.family, timeout)?;
        Ok(msgs.into_iter().map(|(c, p)| parse_event(c, &p)).collect())
    }
}

fn cookie_of(replies: &[Vec<u8>]) -> u64 {
    replies
        .iter()
        .flat_map(|r| attrs(r))
        .find(|(t, _)| *t == attr::COOKIE)
        .and_then(|(_, p)| u64_attr(p))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frame_and_tx_status_events() {
        let mut p = Vec::new();
        put_attr(&mut p, attr::WIPHY_FREQ, &5745u32.to_ne_bytes());
        put_attr(&mut p, attr::RX_SIGNAL_DBM, &(-42i32).to_ne_bytes());
        put_attr(&mut p, attr::FRAME, &[0xd0, 0, 1, 2]);
        assert_eq!(
            parse_event(cmd::FRAME, &p),
            Event::Frame {
                freq: Some(5745),
                signal_dbm: Some(-42),
                frame: vec![0xd0, 0, 1, 2]
            }
        );
        let mut p = Vec::new();
        put_attr(&mut p, attr::COOKIE, &7u64.to_ne_bytes());
        put_attr(&mut p, attr::ACK, &[]);
        assert_eq!(
            parse_event(cmd::FRAME_TX_STATUS, &p),
            Event::TxStatus {
                cookie: 7,
                acked: true
            }
        );
    }
}
