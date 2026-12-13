# Changelog

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-GOV-007 | 0.1 | Living | @Blipblopblopblop | 2026-12-13 |

All notable changes. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versioning: [SemVer](https://semver.org/).

## [Unreleased]
### Added
- `ternd`: runs the receiver and `_airdrop._tcp` responder on one network interface and asks on the terminal before accepting files. Sender-supplied text is cleaned before display. Smoke-tested on a dummy interface. It has no AWDL link, so Apple devices cannot reach it yet.
- `tern-nl80211::frames`: interface listing, frame registration, remain-on-channel, management-frame TX and event receive.
- `tern-lab`: root-only lab tool (`ifaces`, `listen`, `tx-probe`, `inject`) and `experiments/h2-awdl-link.sh` (E2b).
- `tern-airdrop::server`: HTTPS AirDrop receiver (`/Discover`, `/Ask`, `/Upload`) with a self-signed TLS certificate per run. Uploads are accepted only after a user-approved `/Ask` from the same address, once, within a time window. Streaming extraction goes into private staging, then files move to the download directory without overwriting. Bounded bodies, connections and handshakes. End-to-end tests with a simulated sender over TLS on loopback.
- `tern-airdrop::mdns`: `_airdrop._tcp` responder reproducing iOS receivers record for record (port 8770, empty TXT, NSEC, TTL 4500, random 12-hex instance and UUID host); checked with Wireshark. Example `mdns_packet` for that check.
- `tern-airdrop` (receive core, M2): `/Discover` and `/Ask` plist messages that tolerate unknown keys; streaming gzip+CPIO (odc and newc) extraction hardened against traversal, symlinks, devices, hard links, overwrites and size bombs.
### Changed
- Experiments now restore Wi-Fi on SIGTERM/SIGHUP too, and wait for the network to come back.
- `h2-ibss-join.sh` checks that the firmware actually joined the IBSS, not only that it accepted the request, and also tries NOHT.
### Added
- `tern-awdl` example `decode_pcap`: decodes AWDL action and data frames from a radiotap pcap, with a per-transmitter breakdown and an mDNS count.
### Fixed
- `tern-awdl`: accept trailing zero padding on action frames (recent iOS adds 8 bytes) and keep it for lossless re-encoding. Non-zero trailing bytes are still rejected.
- UAPI constant test skips constants missing from older kernel headers (CI runs on Ubuntu) and still fails on mismatches.
- `h0-capture.sh`: dumpcap drops privileges and could not write its output, so it now streams to stdout. BLE capture now scans while recording.
### Changed
- Plan reordered to receive first (TN-ADR-0004).
### Research
- E2b/E2c on Intel AX211: kernel policy blocks AWDL action-frame TX through nl80211 on every interface type (read from mainline source); monitor injection works alongside an IBSS joined with the AWDL BSSID. The Intel design is now "ibss+inject" on channel 6 (TN-RES-001 §3.2). H3 (P2P-device) is ruled out.
- Recorded the exact mDNS records current iOS AirDrop receivers announce (TN-RES-001 §5.1): port 8770, empty TXT, SRV target equal to the AWDL Arpa UUID.
- E0b PASS: differential capture identified the test iPhone on AWDL (-32 dBm) and BLE (AirDrop advert type 0x05, version 3). `_airdrop._tcp` discovery seen over AWDL. All 5,501 captured frames decode.
- E0 PARTIAL: nearby iOS devices use AWDL (4,000+ frames), with no Wi-Fi Aware (0). The codec decodes every captured frame. The test iPhone is not yet identified among the senders, and no AirDrop BLE advert was seen. New unknown TLV 33 (Q11).
- Q8 answered: Intel LAR makes 5 GHz No-IR once unassociated (`experiments/q8-regdomain.sh`). The preferred Intel design is now AWDL next to the normal Wi-Fi connection (TN-RES-001 §3.1).
- E2a PASS on Intel AX211 (iwlwifi): IBSS with the AWDL BSSID on channel 6. Channel 149 refused (new open question Q8).

## [0.1.0] - 2026-12-13
### Added
- `tern-probe`: reports which link strategies (awdl-monitor, awdl-ibss, awdl-p2p, wifi-aware) the Wi-Fi driver supports; `--json` for reports.
- `tern-nl80211`: minimal nl80211 client with split wiphy dump; constants checked against kernel UAPI headers.
- `tern-awdl`: AWDL action-frame, TLV and data-frame codec (unverified against captures).
- Experiments E0 (`h0-capture.sh`: passive Wi-Fi plus BLE capture) and E2a (`h2-ibss-join.sh`: IBSS with the AWDL BSSID).
- Controlled document set: research programme, sources, ADRs 0001–0003, legal policy, threat model, hardware list.
