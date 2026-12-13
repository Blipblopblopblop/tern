//! Checks our hard-coded nl80211 constants against the installed kernel UAPI
//! header by compiling a tiny C program. Skips if no C compiler/header exists.

use std::process::Command;

const CHECKS: &[(&str, i64)] = &[
    ("NL80211_CMD_GET_WIPHY", tern_nl80211::cmd::GET_WIPHY as i64),
    ("NL80211_CMD_JOIN_IBSS", tern_nl80211::cmd::JOIN_IBSS as i64),
    (
        "NL80211_CMD_REMAIN_ON_CHANNEL",
        tern_nl80211::cmd::REMAIN_ON_CHANNEL as i64,
    ),
    ("NL80211_CMD_FRAME", tern_nl80211::cmd::FRAME as i64),
    (
        "NL80211_CMD_START_P2P_DEVICE",
        tern_nl80211::cmd::START_P2P_DEVICE as i64,
    ),
    ("NL80211_CMD_START_NAN", tern_nl80211::cmd::START_NAN as i64),
    ("NL80211_IFTYPE_ADHOC", tern_nl80211::iftype::ADHOC as i64),
    (
        "NL80211_IFTYPE_MONITOR",
        tern_nl80211::iftype::MONITOR as i64,
    ),
    (
        "NL80211_IFTYPE_P2P_DEVICE",
        tern_nl80211::iftype::P2P_DEVICE as i64,
    ),
    ("NL80211_IFTYPE_NAN", tern_nl80211::iftype::NAN as i64),
    (
        "NL80211_IFTYPE_NAN_DATA",
        tern_nl80211::iftype::NAN_DATA as i64,
    ),
    (
        "NL80211_FEATURE_ACTIVE_MONITOR",
        tern_nl80211::feature::ACTIVE_MONITOR as i64,
    ),
    ("NL80211_ATTR_WIPHY_BANDS", 22),
    ("NL80211_ATTR_SUPPORTED_IFTYPES", 32),
    ("NL80211_ATTR_SUPPORTED_COMMANDS", 50),
    ("NL80211_ATTR_TX_FRAME_TYPES", 99),
    ("NL80211_ATTR_RX_FRAME_TYPES", 100),
    ("NL80211_ATTR_FRAME_TYPE", 101),
    ("NL80211_ATTR_SOFTWARE_IFTYPES", 121),
    ("NL80211_ATTR_FEATURE_FLAGS", 143),
    ("NL80211_ATTR_SPLIT_WIPHY_DUMP", 174),
    ("NL80211_ATTR_EXT_FEATURES", 217),
    ("NL80211_FREQUENCY_ATTR_NO_IR", 3),
    ("NL80211_FREQUENCY_ATTR_RADAR", 5),
    (
        "NL80211_CMD_GET_INTERFACE",
        tern_nl80211::frames::cmd::GET_INTERFACE as i64,
    ),
    (
        "NL80211_CMD_REGISTER_FRAME",
        tern_nl80211::frames::cmd::REGISTER_FRAME as i64,
    ),
    (
        "NL80211_CMD_FRAME_TX_STATUS",
        tern_nl80211::frames::cmd::FRAME_TX_STATUS as i64,
    ),
    (
        "NL80211_CMD_CANCEL_REMAIN_ON_CHANNEL",
        tern_nl80211::frames::cmd::CANCEL_REMAIN_ON_CHANNEL as i64,
    ),
    (
        "NL80211_ATTR_IFINDEX",
        tern_nl80211::frames::attr::IFINDEX as i64,
    ),
    (
        "NL80211_ATTR_IFNAME",
        tern_nl80211::frames::attr::IFNAME as i64,
    ),
    (
        "NL80211_ATTR_IFTYPE",
        tern_nl80211::frames::attr::IFTYPE as i64,
    ),
    ("NL80211_ATTR_MAC", tern_nl80211::frames::attr::MAC as i64),
    (
        "NL80211_ATTR_WIPHY_FREQ",
        tern_nl80211::frames::attr::WIPHY_FREQ as i64,
    ),
    (
        "NL80211_ATTR_FRAME",
        tern_nl80211::frames::attr::FRAME as i64,
    ),
    (
        "NL80211_ATTR_FRAME_MATCH",
        tern_nl80211::frames::attr::FRAME_MATCH as i64,
    ),
    ("NL80211_ATTR_ACK", tern_nl80211::frames::attr::ACK as i64),
    (
        "NL80211_ATTR_DURATION",
        tern_nl80211::frames::attr::DURATION as i64,
    ),
    (
        "NL80211_ATTR_COOKIE",
        tern_nl80211::frames::attr::COOKIE as i64,
    ),
    (
        "NL80211_ATTR_OFFCHANNEL_TX_OK",
        tern_nl80211::frames::attr::OFFCHANNEL_TX_OK as i64,
    ),
    (
        "NL80211_ATTR_DONT_WAIT_FOR_ACK",
        tern_nl80211::frames::attr::DONT_WAIT_FOR_ACK as i64,
    ),
    (
        "NL80211_ATTR_RX_SIGNAL_DBM",
        tern_nl80211::frames::attr::RX_SIGNAL_DBM as i64,
    ),
    ("NL80211_ATTR_WDEV", tern_nl80211::frames::attr::WDEV as i64),
    (
        "NL80211_ATTR_RECEIVE_MULTICAST",
        tern_nl80211::frames::attr::RECEIVE_MULTICAST as i64,
    ),
];

/// Compiles and runs a C program printing `names`; `None` if it won't compile.
fn values(dir: &std::path::Path, names: &[&str]) -> Option<Vec<i64>> {
    let mut src = String::from("#include <stdio.h>\n#include <linux/nl80211.h>\nint main(void){\n");
    for name in names {
        src.push_str(&format!("printf(\"%lld\\n\", (long long)({name}));\n"));
    }
    src.push_str("return 0;}\n");
    let c = dir.join("c.c");
    let exe = dir.join("c");
    std::fs::write(&c, src).unwrap();
    let ok = Command::new("cc")
        .arg(&c)
        .arg("-o")
        .arg(&exe)
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?
        .success();
    if !ok {
        return None;
    }
    let out = Command::new(&exe).output().unwrap();
    Some(
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|l| l.parse().unwrap())
            .collect(),
    )
}

#[test]
fn constants_match_kernel_header() {
    let header = std::path::Path::new("/usr/include/linux/nl80211.h");
    if !header.exists() {
        eprintln!("skipping: {} not found", header.display());
        return;
    }
    if Command::new("cc").arg("--version").output().is_err() {
        eprintln!("skipping: no C compiler");
        return;
    }
    let dir = std::env::temp_dir().join(format!("tern-uapi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let names: Vec<&str> = CHECKS.iter().map(|(n, _)| *n).collect();
    // Fast path: one program. If an older header lacks a newer constant,
    // fall back to one program per constant and skip the missing ones.
    let got: Vec<Option<i64>> = match values(&dir, &names) {
        Some(v) => v.into_iter().map(Some).collect(),
        None => names
            .iter()
            .map(|n| values(&dir, &[n]).map(|v| v[0]))
            .collect(),
    };
    let mut checked = 0;
    for ((name, want), got) in CHECKS.iter().zip(got) {
        match got {
            Some(g) => {
                assert_eq!(*want, g, "{name}");
                checked += 1;
            }
            None => eprintln!("skipping {name}: not in this kernel's header"),
        }
    }
    assert!(checked > CHECKS.len() / 2, "header too old to be useful");
    let _ = std::fs::remove_dir_all(&dir);
}
