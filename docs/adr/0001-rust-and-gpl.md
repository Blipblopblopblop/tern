# ADR-0001: Rust, GPL-3.0-only

| Document ID | Status | Date | Deciders |
|---|---|---|---|
| TN-ADR-0001 | Accepted | 2026-12-13 | @Blipblopblopblop |

## Context
Tern parses untrusted radio frames and network input from nearby strangers.
The closest prior art (OWL, OpenDrop) is GPL-3.0, and we may want to port
behaviour or code from it.

## Decision
Write Tern in Rust (no `unsafe` outside the small netlink and socket layers),
licensed GPL-3.0-only.

## Alternatives considered
- **C (like OWL):** direct reuse, but memory-unsafe parsing of attacker-controlled frames. AirDrop and AWDL have a history of exactly these bugs (TN-RES-002 S2).
- **Python (like OpenDrop):** fast to prototype, but too slow and loosely timed for AWDL's ~16 ms availability windows.
- **MIT/Apache:** wider reuse, but rules out porting GPL code from OWL and OpenDrop.

## Consequences
Downstream users must comply with the GPL. Frame parsers are fuzzable pure
functions (`tern-awdl`).
