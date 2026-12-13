# ADR-0004: Receive first

| Document ID | Status | Date | Deciders |
|---|---|---|---|
| TN-ADR-0004 | Accepted | 2026-12-14 | @Blipblopblopblop |

## Context
AirDrop is asymmetric. The **sender** sends the BLE advertisement, wakes
AWDL and browses with mDNS. The **receiver** only has to join the AWDL link,
answer mDNS and serve HTTPS. E0b showed all of the sender's side working
on the test iPhone (iOS 27.2.1).

## Decision
Make "iPhone → Linux" the first end-to-end goal (TN-PLN-001 M5). Build the
radio-independent receive core (M2) in parallel with the link lab (M3).

## Alternatives considered
- **Send first:** needs everything receive needs, plus a BLE advert in an
  undocumented new format (version 3, E0b) that must wake the iPhone.
  Strictly more unknowns.
- **Both at once:** splits effort before any end-to-end result.

## Consequences
The BLE advert work (L1 transmit) moves to M6. The first release can be a
receiver only.
