//! Maps a radio's nl80211 capabilities to Tern's candidate link strategies.
//!
//! Each strategy is a hypothesis from `docs/research/RESEARCH.md` (TN-RES-001).
//! The probe only checks *prerequisites the driver advertises*. Whether the
//! strategy actually interoperates with an Apple device is decided by the
//! experiments in `experiments/`, and recorded in `docs/HARDWARE.md`.

use serde::Serialize;
use tern_nl80211::{Wiphy, cmd, feature, frame, iftype};

/// AWDL social/data channels: 6 (2.4 GHz), 44 and 149 (5 GHz).
pub const AWDL_CHANNELS: [(u8, u32); 3] = [(6, 2437), (44, 5220), (149, 5745)];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// Prerequisites present and the method is known to work elsewhere.
    Likely,
    /// Prerequisites present; the method itself is unproven (research).
    Experimental,
    /// A hard prerequisite is missing from the driver.
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub what: String,
    pub ok: bool,
    /// Hard checks decide availability; soft checks only lower confidence.
    pub hard: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StrategyReport {
    pub id: &'static str,
    pub hypothesis: &'static str,
    pub summary: &'static str,
    pub verdict: Verdict,
    pub checks: Vec<Check>,
}

fn check(what: impl Into<String>, ok: bool, hard: bool) -> Check {
    Check {
        what: what.into(),
        ok,
        hard,
    }
}

fn awdl_tx_channels(w: &Wiphy) -> Vec<u8> {
    AWDL_CHANNELS
        .iter()
        .filter(|(_, f)| w.channel(*f).is_some_and(|c| c.can_transmit()))
        .map(|(n, _)| *n)
        .collect()
}

fn channel_check(w: &Wiphy) -> Check {
    let tx = awdl_tx_channels(w);
    let list = if tx.is_empty() {
        "none".to_string()
    } else {
        tx.iter().map(u8::to_string).collect::<Vec<_>>().join(", ")
    };
    // Channel 6 alone works for discovery; 149 is where iOS moves bulk data.
    check(
        format!("may transmit on an AWDL channel (6/44/149): {list}"),
        !tx.is_empty(),
        true,
    )
}

fn finish(
    id: &'static str,
    hypothesis: &'static str,
    summary: &'static str,
    proven: bool,
    checks: Vec<Check>,
) -> StrategyReport {
    let hard_ok = checks.iter().filter(|c| c.hard).all(|c| c.ok);
    let soft_ok = checks.iter().filter(|c| !c.hard).all(|c| c.ok);
    let verdict = match (hard_ok, proven && soft_ok) {
        (false, _) => Verdict::Unavailable,
        (true, true) => Verdict::Likely,
        (true, false) => Verdict::Experimental,
    };
    StrategyReport {
        id,
        hypothesis,
        summary,
        verdict,
        checks,
    }
}

/// H1: AWDL in user space over a monitor interface with frame injection (the
/// approach SEEMOO's OWL proved). Needs the card to ACK unicast frames while
/// in monitor mode, which `NL80211_FEATURE_ACTIVE_MONITOR` advertises.
pub fn awdl_monitor(w: &Wiphy) -> StrategyReport {
    let checks = vec![
        check(
            "monitor interface",
            w.supports_iftype(iftype::MONITOR),
            true,
        ),
        channel_check(w),
        check(
            "active monitor (hardware ACKs in monitor mode)",
            w.feature_flags & feature::ACTIVE_MONITOR != 0,
            false,
        ),
    ];
    finish(
        "awdl-monitor",
        "H1",
        "AWDL via monitor mode + injection (OWL-style; injection needs a runtime test)",
        true,
        checks,
    )
}

/// H2: run an IBSS ("ad-hoc") interface whose fixed BSSID is AWDL's
/// `00:25:00:ff:94:73`, so the card's firmware ACKs and delivers AWDL unicast
/// data like ordinary IBSS data, while AWDL action frames go through the
/// standard nl80211 management-frame path. No monitor mode or injection.
pub fn awdl_ibss(w: &Wiphy) -> StrategyReport {
    let checks = vec![
        check("IBSS interface", w.supports_iftype(iftype::ADHOC), true),
        check("join_ibss command", w.has_command(cmd::JOIN_IBSS), true),
        check(
            "IBSS may transmit action frames",
            w.can_tx_frame(iftype::ADHOC, frame::ACTION),
            true,
        ),
        check(
            "IBSS may receive action frames",
            w.can_rx_frame(iftype::ADHOC, frame::ACTION),
            true,
        ),
        channel_check(w),
    ];
    finish(
        "awdl-ibss",
        "H2",
        "AWDL carried on an IBSS interface with the AWDL BSSID (new)",
        false,
        checks,
    )
}

/// H3: AWDL control plane on a P2P-device interface (remain-on-channel +
/// management frames). Discovery only; the data path needs H1 or H2.
pub fn awdl_p2p(w: &Wiphy) -> StrategyReport {
    let checks = vec![
        check(
            "P2P-device interface",
            w.supports_iftype(iftype::P2P_DEVICE),
            true,
        ),
        check(
            "remain_on_channel command",
            w.has_command(cmd::REMAIN_ON_CHANNEL),
            true,
        ),
        check("frame command", w.has_command(cmd::FRAME), true),
        check(
            "P2P-device may transmit action frames",
            w.can_tx_frame(iftype::P2P_DEVICE, frame::ACTION),
            true,
        ),
        check(
            "P2P-device may receive action frames",
            w.can_rx_frame(iftype::P2P_DEVICE, frame::ACTION),
            true,
        ),
        channel_check(w),
    ];
    finish(
        "awdl-p2p",
        "H3",
        "AWDL control frames via P2P-device (discovery only)",
        false,
        checks,
    )
}

/// H4: Wi-Fi Aware (NAN), which iOS 26 supports under the EU DMA. Whether
/// AirDrop accepts a NAN peer is itself an open question (TN-RES-001 Q1).
pub fn wifi_aware(w: &Wiphy) -> StrategyReport {
    let checks = vec![
        check("NAN interface", w.supports_iftype(iftype::NAN), true),
        check("start_nan command", w.has_command(cmd::START_NAN), true),
        check(
            "NAN data interface",
            w.supports_iftype(iftype::NAN_DATA),
            true,
        ),
    ];
    finish(
        "wifi-aware",
        "H4",
        "Wi-Fi Aware (NAN) standard link",
        false,
        checks,
    )
}

pub fn evaluate(w: &Wiphy) -> Vec<StrategyReport> {
    vec![awdl_monitor(w), awdl_ibss(w), awdl_p2p(w), wifi_aware(w)]
}

#[derive(Debug, Clone, Serialize)]
pub struct RadioReport {
    pub phy: String,
    pub netdevs: Vec<String>,
    pub driver: Option<String>,
    pub strategies: Vec<StrategyReport>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub kernel: Option<String>,
    pub bluetooth_adapters: Vec<String>,
    pub radios: Vec<RadioReport>,
}

pub fn driver_for(phy: &str) -> Option<String> {
    let link = std::fs::read_link(format!("/sys/class/ieee80211/{phy}/device/driver")).ok()?;
    Some(link.file_name()?.to_string_lossy().into_owned())
}

pub fn bluetooth_adapters() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir("/sys/class/bluetooth")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("hci") && !n.contains(':'))
        .collect();
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use tern_nl80211::Channel;

    fn base() -> Wiphy {
        let mut w = Wiphy::default();
        for (_, f) in AWDL_CHANNELS {
            w.channels.insert(
                f,
                Channel {
                    freq_mhz: f,
                    ..Channel::default()
                },
            );
        }
        w
    }

    #[test]
    fn no_capabilities_means_unavailable() {
        let w = Wiphy::default();
        assert!(
            evaluate(&w)
                .iter()
                .all(|s| s.verdict == Verdict::Unavailable)
        );
    }

    #[test]
    fn monitor_without_active_flag_is_experimental() {
        let mut w = base();
        w.software_iftypes.insert(iftype::MONITOR);
        assert_eq!(awdl_monitor(&w).verdict, Verdict::Experimental);
        w.feature_flags |= feature::ACTIVE_MONITOR;
        assert_eq!(awdl_monitor(&w).verdict, Verdict::Likely);
    }

    #[test]
    fn ibss_needs_action_frames_and_a_channel() {
        let mut w = base();
        w.iftypes.insert(iftype::ADHOC);
        w.commands.insert(cmd::JOIN_IBSS);
        w.rx_frame_types
            .entry(iftype::ADHOC)
            .or_default()
            .insert(frame::ACTION);
        assert_eq!(awdl_ibss(&w).verdict, Verdict::Unavailable, "no tx yet");
        w.tx_frame_types
            .entry(iftype::ADHOC)
            .or_default()
            .insert(frame::ACTION);
        assert_eq!(awdl_ibss(&w).verdict, Verdict::Experimental);
        for c in w.channels.values_mut() {
            c.no_ir = true;
        }
        assert_eq!(awdl_ibss(&w).verdict, Verdict::Unavailable, "no tx channel");
    }

    #[test]
    fn nan_needs_data_path() {
        let mut w = base();
        w.iftypes.insert(iftype::NAN);
        w.commands.insert(cmd::START_NAN);
        assert_eq!(wifi_aware(&w).verdict, Verdict::Unavailable);
        w.iftypes.insert(iftype::NAN_DATA);
        assert_eq!(wifi_aware(&w).verdict, Verdict::Experimental);
    }
}
