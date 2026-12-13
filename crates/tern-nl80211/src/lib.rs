//! Minimal nl80211 client used by Tern for Wi-Fi capability discovery.
//!
//! Constants are taken from `<linux/nl80211.h>` (UAPI, stable ABI) and checked
//! against the installed header by `tests/uapi_constants.rs`.

pub mod frames;
pub mod netlink;
mod wiphy;

pub use wiphy::{Channel, Wiphy, list_wiphys, parse_wiphy_messages};

/// nl80211 command ids (subset).
pub mod cmd {
    pub const GET_WIPHY: u32 = 1;
    pub const JOIN_IBSS: u32 = 43;
    pub const REMAIN_ON_CHANNEL: u32 = 55;
    pub const FRAME: u32 = 59;
    pub const START_P2P_DEVICE: u32 = 89;
    pub const START_NAN: u32 = 115;
}

/// nl80211 interface types (subset).
pub mod iftype {
    pub const ADHOC: u16 = 1;
    pub const STATION: u16 = 2;
    pub const AP: u16 = 3;
    pub const MONITOR: u16 = 6;
    pub const MESH_POINT: u16 = 7;
    pub const P2P_CLIENT: u16 = 8;
    pub const P2P_GO: u16 = 9;
    pub const P2P_DEVICE: u16 = 10;
    pub const OCB: u16 = 11;
    pub const NAN: u16 = 12;
    pub const NAN_DATA: u16 = 13;

    pub fn name(t: u16) -> &'static str {
        match t {
            ADHOC => "ibss",
            STATION => "managed",
            AP => "ap",
            4 => "ap-vlan",
            5 => "wds",
            MONITOR => "monitor",
            MESH_POINT => "mesh",
            P2P_CLIENT => "p2p-client",
            P2P_GO => "p2p-go",
            P2P_DEVICE => "p2p-device",
            OCB => "ocb",
            NAN => "nan",
            NAN_DATA => "nan-data",
            _ => "unknown",
        }
    }
}

/// nl80211 `NL80211_FEATURE_*` flags (subset).
pub mod feature {
    pub const ACTIVE_MONITOR: u32 = 1 << 17;
}

/// 802.11 management frame subtype values as nl80211 reports them (`stype << 4`).
pub mod frame {
    pub const ACTION: u16 = 0xd0;
}
