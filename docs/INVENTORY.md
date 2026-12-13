# Inventory

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-INV-001 | 0.1 | Living | @Blipblopblopblop | 2026-12-13 |

## Software components

| Component | Path | Type | Version | Status |
|---|---|---|---|---|
| tern-nl80211 | crates/tern-nl80211 | library | 0.1.0 | capabilities dump working |
| tern-awdl | crates/tern-awdl | library | 0.1.0 | codec; frame/TLV framing verified on 5,501 iOS frames (E0, E0b) |
| decode_pcap | crates/tern-awdl/examples/decode_pcap.rs | dev tool | n/a | working |
| tern-probe | crates/tern-probe | binary | 0.1.0 | working |
| tern-lab | crates/tern-lab | binary (root) | 0.1.0 | lab tool: listen, tx-probe, inject |
| ternd | crates/ternd | binary | 0.1.0 | receiver service on one interface; terminal prompts; no AWDL link |
| tern-airdrop | crates/tern-airdrop | library | 0.1.0 | receive core: plist messages, safe gzip+CPIO extraction, mDNS responder, HTTPS receiver; e2e-tested on loopback (M2) |
| E0 capture | experiments/h0-capture.sh | lab script (root) | n/a | ready |
| E2a IBSS join | experiments/h2-ibss-join.sh | lab script (root) | n/a | ready; run |
| Q8 regdomain | experiments/q8-regdomain.sh | lab script (root) | n/a | ready; run |
| E2b link | experiments/h2-awdl-link.sh | lab script (root) | n/a | ready; run |

## Third-party runtime dependencies

| Crate | Used by | Licence |
|---|---|---|
| libc | tern-nl80211 | MIT/Apache-2.0 |
| serde, serde_json | tern-nl80211, tern-probe | MIT/Apache-2.0 |
| clap | tern-probe | MIT/Apache-2.0 |
| plist | tern-airdrop | MIT |
| serde_bytes | tern-airdrop | MIT/Apache-2.0 |
| flate2 | tern-airdrop | MIT/Apache-2.0 |
| tempfile (dev) | tern-airdrop tests | MIT/Apache-2.0 |
| getrandom | tern-airdrop | MIT/Apache-2.0 |
| socket2 | tern-airdrop | MIT/Apache-2.0 |
| tokio, tokio-util | tern-airdrop | MIT |
| hyper, hyper-util, http-body-util | tern-airdrop | MIT |
| bytes, futures-util | tern-airdrop | MIT, MIT/Apache-2.0 |
| tokio-rustls, rustls (ring provider) | tern-airdrop | MIT/Apache-2.0/ISC |
| rcgen | tern-airdrop | MIT/Apache-2.0 |

## System tools (experiments only)

| Tool | Arch package | Purpose |
|---|---|---|
| iw | iw | interface and channel control |
| dumpcap, tshark | wireshark-cli | Wi-Fi capture and AWDL dissection |
| btmon | bluez-utils | BLE capture |

## Test hardware

| Item | Owner | Use |
|---|---|---|
| Dell Latitude, Intel AX211, kernel 7.3 | @Blipblopblopblop | primary Intel target (H2, H3) |
| iPhone, iOS 27.2.1 | @Blipblopblopblop | peer for every experiment (test iPhone in E0b) |
