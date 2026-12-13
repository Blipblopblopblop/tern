# Project Plan

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-PLN-001 | 0.2 | Draft | @Blipblopblopblop | 2026-12-13 |

Milestones are gated by TN-RES-001 experiments, not by dates. Hardware
reality decides the order.

Receiving comes first (TN-ADR-0004): iPhone → Linux is the first
user-visible goal. Sending (Linux → iPhone) follows.

| Milestone | Scope | Exit criterion |
|---|---|---|
| M0 Foundations | Repo, docs, CI, `tern-probe`, AWDL codec, E0/E2a scripts | **Done (v0.1.0)** |
| M1 Observe | E0/E0b against the test iPhone (iOS 27.2.1); decode captures; answer Q1 and Q7 | **Mostly done**: iPhone identified, codec verified on 5,501 frames. AWDL data frames (18/18) and mDNS verified |
| M2 Receive core (no radio) | `tern-airdrop`: HTTPS receiver (`/Discover`, `/Ask`, `/Upload`), binary plists, safe gzip+CPIO extraction, mDNS `_airdrop._tcp` responder. Tested against a simulated sender on loopback | Simulated sender transfers a file end to end in CI. **Done 2026-12-14**: messages, extraction, mDNS responder, HTTPS receiver; e2e test with a simulated sender in CI |
| M3 Link lab | `tern-lab`: AWDL action TX/RX over a concurrent P2P-device interface (H3) and IBSS (H2); E2b, E2c | The test iPhone lists us as an AWDL peer (E3). *Status: E2b/E2c done (TN-RES-001 §3.2). The AWDL announcer (sync and election frames) is not implemented; open for contributors* |
| M4 Join | AWDL sync to the sender's schedule, `tern0` TUN carrying IPv6; E4 | IPv6 ping to the iPhone |
| **M5 First receive** | M2 on top of M4 | **A photo sent from the test iPhone arrives on Linux (E5-receive)** |
| M6 Send | BLE AirDrop advert (v3), browsing, HTTPS client | A file sent from Linux arrives on the iPhone |
| M7 Product | `ternd` (systemd, least privilege), KDE Kirigami app, Share menu, tray receiver, packaging | Signed release, user guide |
| M8 Wi-Fi Aware | H4 backend if Q1 ever shows AirDrop over NAN | E5 over Wi-Fi Aware |

## Needs from the project owner

| Item | For | Status |
|---|---|---|
| Test iPhone (iOS 27.2.1), owned by the tester; short A/B sessions | M1, M3–M6 | available |
| sudo to run `experiments/*.sh` | M1, M2 | owner runs them |
| Second capture radio (any monitor-capable USB adapter) | E2b (seeing our own frames on air) | not available; the iPhone serves as the observer |
| Mac, Pixel 10 | Cross-checks | not available |
