# Public Sources Register

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-RES-002 | 0.2 | Draft | @Blipblopblopblop | 2026-12-13 |

Every fact about Apple protocols used in Tern must trace to a source listed
here or to our own captures. Code may be *informed by* these sources. It may
not be *copied* from incompatibly licensed code.

| Ref | Source | Used for | Licence of any code |
|---|---|---|---|
| S1 | M. Stute, D. Kreitschmann, M. Hollick. "One Billion Apples' Secret Sauce: Recipe for the Apple Wireless Direct Link Ad hoc Protocol." ACM MobiCom 2018. | AWDL frame formats, synchronisation, election, channel sequence | n/a (paper) |
| S2 | M. Stute et al. "A Billion Open Interfaces for Eve and Mallory: MitM, DoS, and Tracking Attacks on iOS and macOS Through Apple Wireless Direct Link." USENIX Security 2019. | AirDrop protocol flow, BLE advertisement, security pitfalls | n/a (paper) |
| S3 | SEEMOO OWL, github.com/seemoo-lab/owl | Reference behaviour for H1 | GPL-3.0 (compatible) |
| S4 | SEEMOO OpenDrop, github.com/seemoo-lab/opendrop | L3 to L5 flow (`/Discover`, `/Ask`, `/Upload`, CPIO) | GPL-3.0 (compatible) |
| S5 | Wireshark AWDL dissector (`epan/dissectors/packet-awdl.c`) | TLV type numbers and field names | GPL-2.0-or-later (facts only) |
| S6 | Linux UAPI `<linux/nl80211.h>` | nl80211 constants (verified by `tests/uapi_constants.rs`) | syscall-note |
| S7 | Google Security Blog, "Android Quick Share Support for AirDrop" (Nov 2025) | Evidence that Everyone-mode interop is achievable | n/a |
| S8 | European Commission DMA interoperability specification decisions for Apple (Mar 2025); Heise reporting on Wi-Fi Aware in iOS 26 | H4 and Q1 | n/a |
| S9 | LWN, "Add NAN Data Path support" (Jan 2026); FreeBSD LinuxKPI notes on iwlwifi NAN in Linux 7.0 | H4 hardware outlook | n/a |
| S10 | G. Celosia, M. Cunche. "Discontinued Privacy: Personal Data Leaks in Apple Bluetooth-Low-Energy Continuity Protocols." PoPETs 2020(1). | BLE Continuity message types (0x05 AirDrop, 0x10 Nearby Info, 0x12 Find My, …) | n/a (paper) |
