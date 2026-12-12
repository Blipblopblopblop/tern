//! Wiphy (physical radio) capability dump and parsing.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use serde::Serialize;

use crate::netlink::{GenlSocket, attr_str, attr_u16, attr_u32, attrs, put_attr};

const ATTR_WIPHY: u16 = 1;
const ATTR_WIPHY_NAME: u16 = 2;
const ATTR_WIPHY_BANDS: u16 = 22;
const ATTR_SUPPORTED_IFTYPES: u16 = 32;
const ATTR_SUPPORTED_COMMANDS: u16 = 50;
const ATTR_TX_FRAME_TYPES: u16 = 99;
const ATTR_RX_FRAME_TYPES: u16 = 100;
const ATTR_FRAME_TYPE: u16 = 101;
const ATTR_SOFTWARE_IFTYPES: u16 = 121;
const ATTR_FEATURE_FLAGS: u16 = 143;
const ATTR_SPLIT_WIPHY_DUMP: u16 = 174;
const ATTR_EXT_FEATURES: u16 = 217;

const BAND_ATTR_FREQS: u16 = 1;
const FREQ_ATTR_FREQ: u16 = 1;
const FREQ_ATTR_DISABLED: u16 = 2;
const FREQ_ATTR_NO_IR: u16 = 3;
const FREQ_ATTR_RADAR: u16 = 5;

/// One channel as the regulatory/driver layer reports it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Channel {
    pub freq_mhz: u32,
    pub disabled: bool,
    /// "No initiating radiation": we may not transmit first on this channel.
    pub no_ir: bool,
    pub radar: bool,
}

impl Channel {
    /// True if we may initiate transmissions here.
    pub fn can_transmit(&self) -> bool {
        !self.disabled && !self.no_ir
    }
}

/// Capabilities of one Wi-Fi radio.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Wiphy {
    pub index: u32,
    pub name: String,
    pub iftypes: BTreeSet<u16>,
    pub software_iftypes: BTreeSet<u16>,
    pub commands: BTreeSet<u32>,
    pub feature_flags: u32,
    pub ext_features: Vec<u8>,
    pub channels: BTreeMap<u32, Channel>,
    /// iftype -> management frame subtypes it may transmit.
    pub tx_frame_types: BTreeMap<u16, BTreeSet<u16>>,
    /// iftype -> management frame subtypes it may register to receive.
    pub rx_frame_types: BTreeMap<u16, BTreeSet<u16>>,
    /// Network interfaces on this radio, from sysfs.
    pub netdevs: Vec<String>,
}

impl Wiphy {
    pub fn supports_iftype(&self, t: u16) -> bool {
        self.iftypes.contains(&t) || self.software_iftypes.contains(&t)
    }

    pub fn has_command(&self, c: u32) -> bool {
        self.commands.contains(&c)
    }

    pub fn has_ext_feature(&self, bit: usize) -> bool {
        self.ext_features
            .get(bit / 8)
            .is_some_and(|b| b & (1 << (bit % 8)) != 0)
    }

    pub fn can_tx_frame(&self, iftype: u16, stype: u16) -> bool {
        self.tx_frame_types
            .get(&iftype)
            .is_some_and(|s| s.contains(&stype))
    }

    pub fn can_rx_frame(&self, iftype: u16, stype: u16) -> bool {
        self.rx_frame_types
            .get(&iftype)
            .is_some_and(|s| s.contains(&stype))
    }

    pub fn channel(&self, freq_mhz: u32) -> Option<&Channel> {
        self.channels.get(&freq_mhz)
    }

    fn merge_attrs(&mut self, payload: &[u8]) {
        for (ty, p) in attrs(payload) {
            match ty {
                ATTR_WIPHY => self.index = attr_u32(p).unwrap_or(self.index),
                ATTR_WIPHY_NAME => self.name = attr_str(p),
                ATTR_SUPPORTED_IFTYPES => self.iftypes.extend(attrs(p).map(|(t, _)| t)),
                ATTR_SOFTWARE_IFTYPES => self.software_iftypes.extend(attrs(p).map(|(t, _)| t)),
                ATTR_SUPPORTED_COMMANDS => self
                    .commands
                    .extend(attrs(p).filter_map(|(_, c)| attr_u32(c))),
                ATTR_FEATURE_FLAGS => self.feature_flags |= attr_u32(p).unwrap_or(0),
                ATTR_EXT_FEATURES => self.ext_features = p.to_vec(),
                ATTR_WIPHY_BANDS => self.merge_bands(p),
                ATTR_TX_FRAME_TYPES => merge_frame_types(&mut self.tx_frame_types, p),
                ATTR_RX_FRAME_TYPES => merge_frame_types(&mut self.rx_frame_types, p),
                _ => {}
            }
        }
    }

    fn merge_bands(&mut self, p: &[u8]) {
        for (_band, band_attrs) in attrs(p) {
            for (bt, bp) in attrs(band_attrs) {
                if bt != BAND_ATTR_FREQS {
                    continue;
                }
                for (_, fattrs) in attrs(bp) {
                    let mut ch = Channel::default();
                    for (ft, fp) in attrs(fattrs) {
                        match ft {
                            FREQ_ATTR_FREQ => ch.freq_mhz = attr_u32(fp).unwrap_or(0),
                            FREQ_ATTR_DISABLED => ch.disabled = true,
                            FREQ_ATTR_NO_IR => ch.no_ir = true,
                            FREQ_ATTR_RADAR => ch.radar = true,
                            _ => {}
                        }
                    }
                    if ch.freq_mhz != 0 {
                        self.channels.insert(ch.freq_mhz, ch);
                    }
                }
            }
        }
    }
}

fn merge_frame_types(map: &mut BTreeMap<u16, BTreeSet<u16>>, p: &[u8]) {
    for (iftype, list) in attrs(p) {
        let set = map.entry(iftype).or_default();
        set.extend(
            attrs(list)
                .filter(|(t, _)| *t == ATTR_FRAME_TYPE)
                .filter_map(|(_, v)| attr_u16(v)),
        );
    }
}

/// Folds a (possibly split) wiphy dump into one [`Wiphy`] per radio.
pub fn parse_wiphy_messages<'a>(msgs: impl IntoIterator<Item = &'a [u8]>) -> Vec<Wiphy> {
    let mut by_index: BTreeMap<u32, Wiphy> = BTreeMap::new();
    for m in msgs {
        let Some(idx) = attrs(m)
            .find(|(t, _)| *t == ATTR_WIPHY)
            .and_then(|(_, p)| attr_u32(p))
        else {
            continue;
        };
        let w = by_index.entry(idx).or_insert_with(|| Wiphy {
            index: idx,
            ..Wiphy::default()
        });
        w.merge_attrs(m);
    }
    by_index.into_values().collect()
}

/// Dumps every Wi-Fi radio on this machine. Needs no privileges.
pub fn list_wiphys() -> io::Result<Vec<Wiphy>> {
    let mut sock = GenlSocket::connect()?;
    let family = sock.resolve_family("nl80211")?;
    let mut a = Vec::new();
    put_attr(&mut a, ATTR_SPLIT_WIPHY_DUMP, &[]);
    let msgs = sock.request(family, crate::cmd::GET_WIPHY as u8, 0, &a, true)?;
    let mut phys = parse_wiphy_messages(msgs.iter().map(Vec::as_slice));
    for w in &mut phys {
        w.netdevs = netdevs_for(&w.name);
    }
    Ok(phys)
}

fn netdevs_for(phy: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/sys/class/net") else {
        return out;
    };
    for e in rd.flatten() {
        let link = e.path().join("phy80211/name");
        if std::fs::read_to_string(link).is_ok_and(|n| n.trim() == phy) {
            out.push(e.file_name().to_string_lossy().into_owned());
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nest(ty: u16, inner: &[u8]) -> Vec<u8> {
        let mut b = Vec::new();
        put_attr(&mut b, ty | 0x8000, inner);
        b
    }

    #[test]
    fn split_dump_is_merged_per_wiphy() {
        let mut m1 = Vec::new();
        put_attr(&mut m1, ATTR_WIPHY, &0u32.to_ne_bytes());
        put_attr(&mut m1, ATTR_WIPHY_NAME, b"phy0\0");
        let mut ift = Vec::new();
        put_attr(&mut ift, crate::iftype::ADHOC, &[]);
        put_attr(&mut ift, crate::iftype::MONITOR, &[]);
        m1.extend(nest(ATTR_SUPPORTED_IFTYPES, &ift));

        let mut m2 = Vec::new();
        put_attr(&mut m2, ATTR_WIPHY, &0u32.to_ne_bytes());
        // bands -> band 1 -> freqs -> freq 0 { freq=5745 } , freq 1 { 5220, no_ir }
        let mut f0 = Vec::new();
        put_attr(&mut f0, FREQ_ATTR_FREQ, &5745u32.to_ne_bytes());
        let mut f1 = Vec::new();
        put_attr(&mut f1, FREQ_ATTR_FREQ, &5220u32.to_ne_bytes());
        put_attr(&mut f1, FREQ_ATTR_NO_IR, &[]);
        let mut freqs = nest(0, &f0);
        freqs.extend(nest(1, &f1));
        let band = nest(BAND_ATTR_FREQS, &freqs);
        m2.extend(nest(ATTR_WIPHY_BANDS, &nest(1, &band)));
        // tx frame types: ibss -> [action]
        let mut ft = Vec::new();
        put_attr(&mut ft, ATTR_FRAME_TYPE, &0xd0u16.to_ne_bytes());
        m2.extend(nest(ATTR_TX_FRAME_TYPES, &nest(crate::iftype::ADHOC, &ft)));

        let phys = parse_wiphy_messages([m1.as_slice(), m2.as_slice()]);
        assert_eq!(phys.len(), 1);
        let w = &phys[0];
        assert_eq!(w.name, "phy0");
        assert!(w.supports_iftype(crate::iftype::ADHOC));
        assert!(!w.supports_iftype(crate::iftype::NAN));
        assert!(w.channel(5745).unwrap().can_transmit());
        assert!(!w.channel(5220).unwrap().can_transmit());
        assert!(w.can_tx_frame(crate::iftype::ADHOC, crate::frame::ACTION));
    }

    #[test]
    fn ext_feature_bitmap() {
        let w = Wiphy {
            ext_features: vec![0, 0b0000_1000],
            ..Wiphy::default()
        };
        assert!(w.has_ext_feature(11));
        assert!(!w.has_ext_feature(10));
        assert!(!w.has_ext_feature(400));
    }
}
