# Project Plan

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-PLN-001 | 0.1 | Draft | @Blipblopblopblop | 2026-12-13 |

Milestones are gated by TN-RES-001 experiments, not by dates. Hardware
reality decides the order.

| Milestone | Scope | Exit criterion |
|---|---|---|
| M0 Foundations | Repo, docs, CI, `tern-probe`, AWDL codec, E0/E2a scripts | **Done (v0.1.0)** |
| M1 Observe | Run E0 and E1 against an iOS 26 iPhone; decode captures with `tern-awdl`; answer Q1 and Q7 | Captures decoded, codec fields verified, RESEARCH.md updated |
| M2 Link lab | `tern-lab`: AWDL action-frame TX/RX over IBSS (H2) and monitor (H1); E2a and E2b | Unicast to us ACKed on at least one Intel and one mt76 card |
| M3 Join | AWDL sync and election, single-channel sequence; `tern0` TUN device; E3 and E4 | IPv6 ping to an iPhone |
| M4 AirDrop core | BLE advertisement (BlueZ), DNS-SD, HTTPS `/Discover` `/Ask` `/Upload`, CPIO; E5 | Send and receive a photo both ways |
| M5 Product | `ternd` daemon (systemd, least privilege), KDE Kirigami app, Share menu entry, tray receiver, packaging | Signed release, user guide |
| M6 Wi-Fi Aware | H4 backend once Q1 is answered and a NAN-capable driver is available | E5 passes over Wi-Fi Aware |

## Needs from the project owner

| Item | For | Status |
|---|---|---|
| iPhone, ideally on iOS 26, owned by the tester | M1 onwards | to confirm |
| sudo to run `experiments/*.sh` | M1, M2 | owner runs them |
| Second capture radio (any monitor-capable USB adapter) | E2b (seeing our own frames on air) | optional, recommended |
| Mac | Cross-checks | optional |
