# Glossary

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-REF-002 | 1.0 | Approved | @Blipblopblopblop | 2026-12-13 |

| Term | Meaning |
|---|---|
| Active monitor | Monitor mode in which the card still ACKs frames sent to its own MAC (`NL80211_FEATURE_ACTIVE_MONITOR`). |
| AWDL | Apple Wireless Direct Link: Apple's proprietary peer-to-peer Wi-Fi protocol. |
| BSSID | 48-bit network identifier in every 802.11 frame. AWDL always uses `00:25:00:ff:94:73`. |
| Channel sequence | AWDL's schedule of which channel a peer is on in each time slot. |
| IBSS | Independent BSS ("ad-hoc" mode): a standard 802.11 peer-to-peer mode. |
| Injection | Sending raw 802.11 frames from a monitor interface. |
| MIF / PSF | Master Indication Frame / Periodic Synchronisation Frame: AWDL action frame subtypes. |
| NAN / Wi-Fi Aware | Wi-Fi Alliance standard for peer-to-peer discovery and data. |
| No-IR | "No initiating radiation": a channel where we may only listen until permitted. |
| nl80211 | Linux netlink API for configuring Wi-Fi. |
| TLV | Type-Length-Value element. |
