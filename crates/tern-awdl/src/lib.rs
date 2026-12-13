//! Apple Wireless Direct Link (AWDL) wire format.
//!
//! Clean-room implementation from public sources only (see
//! `docs/research/SOURCES.md`, TN-RES-002): Stute et al., "One Billion Apples'
//! Secret Sauce" (MobiCom 2018), the SEEMOO OWL project's documentation and
//! the Wireshark AWDL dissector's field definitions. No Apple code or firmware
//! is used. Layouts are checked against our own captures: E0 (2026-12-13)
//! decoded 2,814/2,814 iOS action frames, and E0b (2026-12-14) all 5,501
//! after zero padding was handled, plus 18/18 data frames (IPv6, mDNS) (`examples/decode_pcap.rs`). Typed
//! decoders beyond Version and Arpa are still unverified.
//!
//! Pure, allocation-light, no I/O: safe to fuzz and to use from any transport.

#![forbid(unsafe_code)]

use core::fmt;

/// Fixed BSSID that every AWDL frame carries.
pub const AWDL_BSSID: [u8; 6] = [0x00, 0x25, 0x00, 0xff, 0x94, 0x73];
/// Wi-Fi Alliance OUI used by AWDL action frames and data LLC headers.
pub const AWDL_OUI: [u8; 3] = [0x00, 0x17, 0xf2];
/// 802.11 action category "vendor specific".
pub const CATEGORY_VENDOR: u8 = 127;
/// OUI type identifying AWDL.
pub const OUI_TYPE_AWDL: u8 = 0x08;
/// AWDL action frame version 1.0.
pub const VERSION_1_0: u8 = 0x10;

/// Errors from decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Truncated {
        need: usize,
        have: usize,
    },
    NotAwdl,
    BadTlvLength {
        ty: u8,
        len: usize,
        remaining: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { need, have } => write!(f, "truncated: need {need}, have {have}"),
            Self::NotAwdl => f.write_str("not an AWDL frame"),
            Self::BadTlvLength { ty, len, remaining } => {
                write!(f, "TLV {ty} claims {len} bytes, {remaining} remain")
            }
        }
    }
}

impl std::error::Error for Error {}

fn need(buf: &[u8], n: usize) -> Result<(), Error> {
    if buf.len() < n {
        Err(Error::Truncated {
            need: n,
            have: buf.len(),
        })
    } else {
        Ok(())
    }
}

/// AWDL action frame subtype.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subtype {
    /// Periodic Synchronization Frame.
    Psf,
    /// Master Indication Frame.
    Mif,
    Other(u8),
}

impl From<u8> for Subtype {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Psf,
            3 => Self::Mif,
            o => Self::Other(o),
        }
    }
}

impl From<Subtype> for u8 {
    fn from(s: Subtype) -> u8 {
        match s {
            Subtype::Psf => 0,
            Subtype::Mif => 3,
            Subtype::Other(o) => o,
        }
    }
}

/// TLV type codes (names follow the Wireshark dissector).
pub mod tlv {
    pub const SSTH_REQUEST: u8 = 0;
    pub const SERVICE_REQUEST: u8 = 1;
    pub const SERVICE_RESPONSE: u8 = 2;
    pub const SYNC_PARAMETERS: u8 = 4;
    pub const ELECTION_PARAMETERS: u8 = 5;
    pub const SERVICE_PARAMETERS: u8 = 6;
    pub const HT_CAPABILITIES: u8 = 7;
    pub const DATA_RATE_OPERATION: u8 = 8;
    pub const DATA_PATH_STATE: u8 = 12;
    pub const ARPA: u8 = 16;
    pub const VHT_CAPABILITIES: u8 = 17;
    pub const CHANNEL_SEQUENCE: u8 = 18;
    pub const SYNC_TREE: u8 = 20;
    pub const VERSION: u8 = 21;
    pub const ELECTION_PARAMETERS_V2: u8 = 24;
}

/// One type-length-value element (length is little-endian u16 on the wire).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tlv<'a> {
    pub ty: u8,
    pub value: &'a [u8],
}

/// A decoded AWDL action frame body (everything after the 24-byte 802.11
/// management header).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionFrame<'a> {
    pub version: u8,
    pub subtype: Subtype,
    /// Time the PHY sent the frame (µs, sender clock).
    pub phy_tx_time: u32,
    /// Time the sender's software scheduled the frame (µs).
    pub target_tx_time: u32,
    pub tlvs: Vec<Tlv<'a>>,
    /// Trailing zero bytes after the last TLV. Recent iOS pads action frames
    /// (E0, 2026-12-14: 8 bytes); older devices send none.
    pub padding: usize,
}

const ACTION_FIXED_LEN: usize = 1 + 3 + 1 + 1 + 1 + 1 + 4 + 4;

impl<'a> ActionFrame<'a> {
    /// Decodes an action frame body. Returns [`Error::NotAwdl`] for any other
    /// vendor action frame, so callers can feed every action frame through.
    pub fn parse(body: &'a [u8]) -> Result<Self, Error> {
        need(body, ACTION_FIXED_LEN)?;
        if body[0] != CATEGORY_VENDOR || body[1..4] != AWDL_OUI || body[4] != OUI_TYPE_AWDL {
            return Err(Error::NotAwdl);
        }
        let version = body[5];
        let subtype = Subtype::from(body[6]);
        // body[7] reserved
        let phy_tx_time = u32::from_le_bytes(body[8..12].try_into().unwrap());
        let target_tx_time = u32::from_le_bytes(body[12..16].try_into().unwrap());
        let (tlvs, padding) = parse_tlvs_padded(&body[ACTION_FIXED_LEN..])?;
        Ok(Self {
            version,
            subtype,
            phy_tx_time,
            target_tx_time,
            tlvs,
            padding,
        })
    }

    pub fn tlv(&self, ty: u8) -> Option<&Tlv<'a>> {
        self.tlvs.iter().find(|t| t.ty == ty)
    }

    /// Encodes the frame body (inverse of [`ActionFrame::parse`]).
    pub fn encode(&self, out: &mut Vec<u8>) {
        out.push(CATEGORY_VENDOR);
        out.extend_from_slice(&AWDL_OUI);
        out.push(OUI_TYPE_AWDL);
        out.push(self.version);
        out.push(self.subtype.into());
        out.push(0);
        out.extend_from_slice(&self.phy_tx_time.to_le_bytes());
        out.extend_from_slice(&self.target_tx_time.to_le_bytes());
        for t in &self.tlvs {
            out.push(t.ty);
            out.extend_from_slice(&(t.value.len() as u16).to_le_bytes());
            out.extend_from_slice(t.value);
        }
        out.resize(out.len() + self.padding, 0);
    }
}

/// Decodes a TLV list. Strict: a TLV that overruns the buffer is an error,
/// and so is any trailing data (see [`parse_tlvs_padded`] for action frames).
pub fn parse_tlvs(buf: &[u8]) -> Result<Vec<Tlv<'_>>, Error> {
    parse_tlvs_inner(buf, false).map(|(t, _)| t)
}

/// Like [`parse_tlvs`], but a tail made only of zero bytes is padding, not
/// TLVs; returns its length. A real all-zero TLV (type 0, length 0) at the
/// very end would be read as padding. Type 0 is SSTH request, which never
/// has an empty value in practice.
pub fn parse_tlvs_padded(buf: &[u8]) -> Result<(Vec<Tlv<'_>>, usize), Error> {
    parse_tlvs_inner(buf, true)
}

fn parse_tlvs_inner(mut buf: &[u8], allow_padding: bool) -> Result<(Vec<Tlv<'_>>, usize), Error> {
    let mut out = Vec::new();
    while !buf.is_empty() {
        if allow_padding && buf.iter().all(|&b| b == 0) {
            return Ok((out, buf.len()));
        }
        need(buf, 3)?;
        let ty = buf[0];
        let len = u16::from_le_bytes([buf[1], buf[2]]) as usize;
        let rest = &buf[3..];
        if len > rest.len() {
            return Err(Error::BadTlvLength {
                ty,
                len,
                remaining: rest.len(),
            });
        }
        out.push(Tlv {
            ty,
            value: &rest[..len],
        });
        buf = &rest[len..];
    }
    Ok((out, 0))
}

/// Version TLV (21): protocol version and device class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionInfo {
    pub version: u8,
    /// 1 = macOS, 2 = iOS/watchOS, 8 = tvOS (per published research).
    pub device_class: u8,
}

impl VersionInfo {
    pub fn parse(t: &Tlv<'_>) -> Result<Self, Error> {
        need(t.value, 2)?;
        Ok(Self {
            version: t.value[0],
            device_class: t.value[1],
        })
    }
}

/// Decodes a DNS-style name: length-prefixed labels, optionally ending with
/// a 2-byte compression pointer (`0xc0 xx`) to a well-known suffix such as
/// `.local`, which AWDL uses in place of a full name.
pub fn parse_dns_name(mut buf: &[u8]) -> Result<(Vec<String>, Option<u8>), Error> {
    let mut labels = Vec::new();
    while let Some(&len) = buf.first() {
        if len == 0 {
            return Ok((labels, None));
        }
        if len & 0xc0 == 0xc0 {
            need(buf, 2)?;
            return Ok((labels, Some(buf[1])));
        }
        let len = len as usize;
        need(buf, 1 + len)?;
        labels.push(String::from_utf8_lossy(&buf[1..1 + len]).into_owned());
        buf = &buf[1 + len..];
    }
    Ok((labels, None))
}

/// Arpa TLV (16): the peer's host name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arpa {
    pub flags: u8,
    pub labels: Vec<String>,
    pub suffix_pointer: Option<u8>,
}

impl Arpa {
    pub fn parse(t: &Tlv<'_>) -> Result<Self, Error> {
        need(t.value, 1)?;
        let (labels, suffix_pointer) = parse_dns_name(&t.value[1..])?;
        Ok(Self {
            flags: t.value[0],
            labels,
            suffix_pointer,
        })
    }
}

/// LLC/SNAP prefix of an AWDL data frame: `aa aa 03` + OUI + protocol 0x0800.
pub const DATA_LLC: [u8; 8] = [0xaa, 0xaa, 0x03, 0x00, 0x17, 0xf2, 0x08, 0x00];
/// Magic bytes at the start of the AWDL data header.
pub const DATA_MAGIC: [u8; 2] = [0x03, 0x04];

/// The AWDL encapsulation inside an 802.11 data frame payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFrame<'a> {
    pub seq: u16,
    /// Big-endian EtherType of the carried packet (0x86dd for IPv6).
    pub ethertype: u16,
    pub payload: &'a [u8],
}

const DATA_HDR_LEN: usize = DATA_LLC.len() + 2 + 2 + 2 + 2;

impl<'a> DataFrame<'a> {
    /// Decodes an 802.11 data payload (starting at the LLC header).
    pub fn parse(buf: &'a [u8]) -> Result<Self, Error> {
        need(buf, DATA_HDR_LEN)?;
        if buf[..8] != DATA_LLC || buf[8..10] != DATA_MAGIC {
            return Err(Error::NotAwdl);
        }
        Ok(Self {
            seq: u16::from_le_bytes([buf[10], buf[11]]),
            // buf[12..14] reserved
            ethertype: u16::from_be_bytes([buf[14], buf[15]]),
            payload: &buf[DATA_HDR_LEN..],
        })
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&DATA_LLC);
        out.extend_from_slice(&DATA_MAGIC);
        out.extend_from_slice(&self.seq.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&self.ethertype.to_be_bytes());
        out.extend_from_slice(self.payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_action() -> Vec<u8> {
        // flags, then "ali-x" and a pointer to the ".local" suffix.
        const ARPA: [u8; 9] = [0x03, 5, b'a', b'l', b'i', b'-', b'x', 0xc0, 0x0c];
        let f = ActionFrame {
            version: VERSION_1_0,
            subtype: Subtype::Mif,
            phy_tx_time: 0x0102_0304,
            target_tx_time: 0x0a0b_0c0d,
            tlvs: vec![
                Tlv {
                    ty: tlv::VERSION,
                    value: &[0x3e, 0x02],
                },
                Tlv {
                    ty: tlv::ARPA,
                    value: &ARPA,
                },
            ],
            padding: 0,
        };
        let mut out = Vec::new();
        f.encode(&mut out);
        out
    }

    #[test]
    fn action_roundtrip() {
        let bytes = sample_action();
        let f = ActionFrame::parse(&bytes).unwrap();
        assert_eq!(f.subtype, Subtype::Mif);
        assert_eq!(f.phy_tx_time, 0x0102_0304);
        let mut again = Vec::new();
        f.encode(&mut again);
        assert_eq!(bytes, again);
    }

    #[test]
    fn typed_tlvs() {
        let bytes = sample_action();
        let f = ActionFrame::parse(&bytes).unwrap();
        let v = VersionInfo::parse(f.tlv(tlv::VERSION).unwrap()).unwrap();
        assert_eq!(v.device_class, 2);
        let a = Arpa::parse(f.tlv(tlv::ARPA).unwrap()).unwrap();
        assert_eq!(a.labels, vec!["ali-x"]);
        assert_eq!(a.suffix_pointer, Some(0x0c));
    }

    #[test]
    fn trailing_zero_padding_is_accepted_and_kept() {
        // Recent iOS ends action frames with 8 zero bytes (E0, 2026-12-14).
        let mut b = sample_action();
        let tlvs_before = ActionFrame::parse(&b).unwrap().tlvs.len();
        b.extend_from_slice(&[0; 8]);
        let f = ActionFrame::parse(&b).unwrap();
        assert_eq!(f.padding, 8);
        assert_eq!(f.tlvs.len(), tlvs_before);
        let mut again = Vec::new();
        f.encode(&mut again);
        assert_eq!(again, b);
    }

    #[test]
    fn nonzero_trailing_garbage_is_still_an_error() {
        let mut b = sample_action();
        b.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
        assert!(ActionFrame::parse(&b).is_err());
    }

    #[test]
    fn rejects_other_vendor_frames() {
        let mut b = sample_action();
        b[3] = 0x99;
        assert_eq!(ActionFrame::parse(&b), Err(Error::NotAwdl));
    }

    #[test]
    fn overrunning_tlv_is_an_error() {
        let mut b = sample_action();
        let last = b.len();
        b.truncate(last - 1);
        assert!(matches!(
            ActionFrame::parse(&b),
            Err(Error::BadTlvLength { .. })
        ));
    }

    #[test]
    fn truncated_never_panics() {
        let b = sample_action();
        for n in 0..b.len() {
            let _ = ActionFrame::parse(&b[..n]);
        }
    }

    #[test]
    fn data_roundtrip() {
        let d = DataFrame {
            seq: 42,
            ethertype: 0x86dd,
            payload: b"\x60\x00\x00\x00",
        };
        let mut out = Vec::new();
        d.encode(&mut out);
        assert_eq!(&out[..8], &DATA_LLC);
        assert_eq!(DataFrame::parse(&out).unwrap(), d);
    }
}
