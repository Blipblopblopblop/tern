# ADR-0002: Pluggable link strategies; no non-AirDrop fallback

| Document ID | Status | Date | Deciders |
|---|---|---|---|
| TN-ADR-0002 | Accepted | 2026-12-13 | @Blipblopblopblop |

## Context
The only layer that depends on hardware is the Wi-Fi link (TN-RES-001 §3).
The known working method (monitor mode plus injection with active monitor)
excludes most laptop cards, including Intel's. The goal is to work on the
Wi-Fi card users already have.

## Decision
1. Split Tern into a hardware-independent **core** (BLE, DNS-SD, HTTPS,
   CPIO) and interchangeable **link strategies** (`awdl-monitor`,
   `awdl-ibss`, `awdl-p2p`, `wifi-aware`). Each strategy exposes the same
   interface to the core: a `tern0` network device carrying IPv6 to peers.
2. `tern-probe` picks candidate strategies from the driver's advertised
   capabilities. A per-chipset compatibility list (TN-HW-001), filled in by
   experiments, records which ones actually work.
3. **No non-AirDrop fallback** (for example a browser upload page or an iOS
   Shortcut). The project only delivers native AirDrop from the iPhone's
   share sheet.

## Alternatives considered
- **Support only cards that do active monitor:** proven, but excludes most users.
- **Fallback over same-LAN HTTP:** works on every machine, but it is not
  AirDrop. Rejected by the project owner on 2026-12-13.
- **Patch the card's firmware:** impossible on signed firmware, and it would
  risk breaking regulatory compliance.

## Consequences
Hardware coverage is an open research result, not a promise. The README must
say which chipsets are confirmed. New strategies (for example once
Wi-Fi Aware data path support lands for more drivers) slot in without
touching the core.
