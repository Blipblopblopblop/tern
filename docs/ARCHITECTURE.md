# Architecture

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-ARC-001 | 0.2 | Draft | @Blipblopblopblop | 2026-12-13 |

```
            ┌───────────── tern (KDE app, Share menu, tray) ─────────────┐
            │                          D-Bus                             │
            └──────────────────────────────┬─────────────────────────────┘
                                           │
┌───────────────────────────── ternd (daemon) ─────────────────────────────┐
│ core: BLE advert (BlueZ D-Bus) · DNS-SD · HTTPS /Discover /Ask /Upload ·  │
│       CPIO · policy (who may send, where files go)                       │
│                              │ IPv6 over tern0 (TUN)                      │
│ link strategy (one active):  ▼                                           │
│   awdl-ibss │ awdl-monitor │ awdl-p2p (discovery) │ wifi-aware           │
│        └─ tern-awdl (codec) + AWDL state machine (sync, election, seq)   │
│        └─ tern-nl80211 (frames, interfaces, channels)                    │
└──────────────────────────────────────────────────────────────────────────┘
```

## Principles

- **Hardware independence above the link.** The core only sees a `tern0`
  IPv6 interface and a BLE handle (TN-ADR-0002).
- **Untrusted input everywhere.** Radio frames, mDNS and HTTPS come from
  strangers in radio range. Parsers are pure, bounds-checked and fuzzed
  (TN-SEC-001).
- **Least privilege.** Only the link layer needs `CAP_NET_ADMIN` and
  `CAP_NET_RAW`. The HTTPS server and file handling run without privileges.
- **Off by default.** The radio leaves managed mode only while the user has
  sharing open, or has receiving switched on for a time limit (Apple's
  "Everyone for 10 Minutes" model).

## Crates (current)

| Crate | Role | Privilege |
|---|---|---|
| `tern-nl80211` | Netlink client: capabilities now; frame TX/RX, interface and channel control next | none for queries |
| `tern-awdl` | AWDL action/data frame codec | none (pure) |
| `tern-probe` | Capability report | none |
| `ternd` | Service: receiver and mDNS responder on one interface, terminal prompts | binds port 8770 and 5353 on the given interface |
| `tern-airdrop` | Receive core: `/Discover`, `/Ask`, `/Upload` HTTPS receiver; safe extraction; `_airdrop._tcp` mDNS responder | binds port 8770 on `tern0`; no other privilege |
