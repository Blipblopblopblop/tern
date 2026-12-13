# Research Programme: AirDrop Interoperability on Commodity Linux Hardware

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-RES-001 | 0.9 | Draft | @Blipblopblopblop | 2026-12-13 |

## 1. Goal

Let an unmodified iPhone, with AirDrop receiving set to **Everyone for 10
Minutes**, send files to and receive files from a Linux machine, using the
Wi-Fi card the machine **already has** wherever that is physically possible.

"Contacts Only" is out of scope: it depends on Apple-signed identity records
tied to an Apple ID, which no third party can produce (see §6).

## 2. What AirDrop is made of

Each layer must work. Status column: what is known from public research and
what we have confirmed ourselves.

| # | Layer | What happens | Linux hardware needed | Status |
|---|---|---|---|---|
| L1 | BLE advertisement | Sender advertises an Apple Continuity "AirDrop" message; receivers in Everyone mode wake AWDL. | Any BLE adapter (BlueZ) | **Observed E0b:** type 0x05, 18-byte payload, **version byte 3** (published research: 1), first 4 bytes now non-zero |
| L2 | Link: AWDL | Proprietary peer-to-peer Wi-Fi. Peers elect a master, sync time with action frames (PSF/MIF) and hop channels 6/44/149 on a shared schedule. Data frames carry IPv6 under BSSID `00:25:00:ff:94:73`. | **The hard part** (§3) | Public (OWL) |
| L2' | Link: Wi-Fi Aware | iOS 26 implements Wi-Fi Aware 4.0 under the EU DMA. In E0 (2026-12-13) nearby iOS devices sent only AWDL, no NAN; the target iPhone is not yet identified in the captures. | NAN-capable driver | No NAN seen yet (Q1) |
| L3 | Discovery | DNS-SD `_airdrop._tcp` over link-local IPv6 on the AWDL link. | none | **Observed E0b:** `<12-hex-id>._airdrop._tcp.local` plus `_companion-link._tcp` over mDNS (ff02::fb) inside AWDL data frames. `tern-awdl` decodes 18/18 captured data frames (IPv6; 16 mDNS, matching Wireshark) |
| L4 | Handshake | HTTPS `POST /Discover`, `/Ask`, `/Upload`. TLS with a self-signed certificate in Everyone mode. | none | Public; unconfirmed on iOS 26 |
| L5 | Payload | `/Upload` body is a gzip-compressed CPIO archive. | none | Public (OpenDrop) |

L3 to L5 are ordinary user-space networking and run on any machine. L1 runs on
almost any Bluetooth adapter. **L2 decides which hardware works**, so it is
what this programme is about.

## 3. Why L2 is hard, and the strategies we will try

AWDL needs four things from a Wi-Fi card:

1. sending and receiving vendor **action frames** with a chosen BSSID;
2. **ACKing unicast data** sent to our MAC address (otherwise iOS retries,
   lowers its rate and gives up);
3. being on the **right channel at the right time**;
4. sending **data frames** with AWDL's LLC header.

Monitor mode with frame injection (what OWL used) does 1, 3 and 4. It only
does 2 when the card supports *active monitor*, and many cards (Intel
iwlwifi among them) do not. Firmware on modern cards is signed, so we cannot
patch it (§6). We look instead for **standard driver modes whose firmware
already does what we need**, and supply the AWDL behaviour around them in
user space.

| ID | Strategy | Idea | Gives 1 / 2 / 3 / 4 | Status |
|---|---|---|---|---|
| H1 | `awdl-monitor` | OWL approach: monitor interface plus injection. | yes / only with active monitor / yes / yes | Proven on ath9k and mt76 by OWL; untested on iwlwifi |
| H2 | `awdl-ibss` | **New.** IBSS interface with *fixed BSSID `00:25:00:ff:94:73`* on channel 149 or 6. IBSS firmware ACKs unicast addressed to us under that BSSID and delivers it. AWDL action frames go through the standard `NL80211_CMD_FRAME` path, and data frames are raw 802.3 frames with AWDL's LLC header on a packet socket. We advertise a channel sequence that keeps us on one channel, which AWDL allows. | expected yes / yes / one channel / to test | E2a passed on Intel AX211, channel 6 only (2026-12-13); E2b next |
| H3 | `awdl-p2p` | P2P-device interface: remain-on-channel plus management frames. Control plane only. Useful for discovery, and as a fallback if IBSS beacons upset iOS. | yes / no / yes / no | Prerequisites present on AX211; untested |
| H4 | `wifi-aware` | Wi-Fi Aware (NAN) through the kernel's standard API. The long-term route for most hardware, since Intel is adding NAN to iwlwifi (Linux 7.0+). | n/a (standard) | Not on AX211 + iwlmvm today; depends on Q1 |

### 3.1 Design consequence of Q8: stay connected (superseded by §3.2 for Intel)

Apple devices run AWDL *next to* their normal Wi-Fi connection. On Intel,
that is also the only way to keep 5 GHz transmit rights (Q8). So the preferred
Intel layout is:

- `wlan0` stays associated to the user's network (they keep internet access);
- a **concurrent** P2P-device interface carries AWDL action frames on 149 or 6 (H3, Q9);
- the data path uses H2 on channel 6 when disconnected, or whatever
  concurrent mode Q10 finds.

`tern-probe` reads channel permissions *at the moment it runs*. On Intel,
5 GHz results are only representative while associated.

### 3.2 Kernel policy for AWDL frames (read from mainline source, 2026-12-14)

Non-public action frames (AWDL is vendor category 127) through
`NL80211_CMD_FRAME` (`net/wireless/mlme.c`, `cfg80211_mgmt_tx_check`;
`net/mac80211/offchannel.c`, `ieee80211_mgmt_tx`):

| Interface | Rule | AWDL consequence |
|---|---|---|
| managed / P2P-client | BSSID and DA must be the connected AP | blocked |
| P2P-device | public action only (`EOPNOTSUPP`) | blocked |
| IBSS | BSSID must be the joined IBSS's, **and** mac80211 needs a known station for DA (`ENOLINK`); broadcast DA never has one | broadcast PSF/MIF blocked; unicast only to stations that already sent to us |
| monitor (injection) | no such policy | **works on iwlwifi** (E2b) |

**Resulting Intel design ("ibss+inject"):** IBSS with the AWDL BSSID for
receiving, hardware ACKs and data frames, plus monitor injection for the
broadcast AWDL action frames. Both run on channel 6 (Q8). The Wi-Fi
connection is down while AirDrop is active. A design that keeps it up
would need injection on a second channel while associated, which iwlwifi
does not offer.

`tern-probe` reports which of these a machine's driver claims to support.
Driver claims are only prerequisites. A strategy is "working" for a chipset
only when experiment E-x below passes, and that is recorded in
[HARDWARE.md](../HARDWARE.md).

## 4. Open questions

| ID | Question | Settled by |
|---|---|---|
| Q1 | Does current iOS (26+) AirDrop discover or accept a peer over Wi-Fi Aware instead of AWDL? Which link does a Pixel 10 use? **Evidence so far (E0):** 0 NAN frames among 4,000+ AWDL frames on channels 6 and 149 from nearby iOS devices. Not conclusive: we have not yet shown that the test iPhone was among the senders (see E0). Whether iOS would *answer* a NAN peer is still open, and so is the Pixel's link. | E0 done; Pixel capture if one is available |
| Q11 | What is AWDL TLV type 33 (14 bytes)? It is not in TN-RES-002. It is sent by the test iPhone (iOS 27.2.1) and by one other peer, not by the rest, so it is probably a newer-iOS feature. Needed for E3? | more captures; compare across iOS versions |
| Q2 | Does current iOS (27.x) still accept self-signed TLS and the OpenDrop `/Discover` flow in Everyone mode? | E5 |
| Q3 | Will iOS keep a data session with a peer that advertises a single-channel sequence? | E3 |
| Q4 | Does iwlwifi in IBSS mode pass non-RFC1042 LLC frames (OUI `00:17:f2`) both ways through a packet socket? | E2b |
| Q5 | Do IBSS beacons carrying the AWDL BSSID make iOS ignore or drop us? | E3 |
| Q6 | Does the firmware filter unicast from a transmitter it has no station entry for, before mac80211 can add it? | E2b |
| Q7 | Does the iPhone need our BLE advertisement before it turns on AWDL in Everyone mode? **Progress (E0b):** a *sending* iPhone advertises 0x05 (v3) about every 17 s while the sheet is open, and nearby receivers then become active on AWDL. Still to test: does a receiving iPhone wake for *our* advert? | E1 |
| Q8 | Why does the kernel refuse IBSS on 5745 MHz when the channel allows transmission? **Answered 2026-12-13 (`q8-regdomain.sh`):** on Intel (self-managed regulatory, LAR), 5 GHz channels such as 149 allow transmission only while associated to an AP. Seconds after leaving managed mode they become No-IR. Channel 6 stays usable. This is regulatory behaviour and we respect it. Consequence: see §3.1. | done |
| Q9 | With the normal Wi-Fi connection kept up, can a concurrent P2P-device interface (H3) send and receive AWDL action frames on 149? **Answered no (E2c, §3.2).** | done |
| Q10 | Is there any concurrent interface type (P2P-GO or P2P-client with a chosen BSSID, …) whose firmware will ACK AWDL unicast while the managed link stays up? | E2c, kernel/driver reading |

## 5. Experiments

Each experiment has a script in `experiments/`, a pass criterion, and an
outcome recorded in this table and the changelog. Captures contain device MAC
addresses and device names. Never commit them (`captures/` is git-ignored).

| ID | Purpose | Script | Pass criterion | Result |
|---|---|---|---|---|
| E0 | Observe current iOS AirDrop on air: AWDL vs Wi-Fi Aware, channels, TLVs. Receive-only. | `h0-capture.sh 149` and `h0-capture.sh 6` | AWDL or NAN frames from the iPhone captured while the share sheet is open | **PASS 2026-12-14 (E0b, below).** Earlier runs, 2026-12-13: PARTIAL (Intel AX211 monitor). Ch 149: 1,605 AWDL frames; ch 6: 1,209; NAN: 0. Three iOS peers (class 2), random MACs, UUID host names. The same three peers appear in every run (2 iPhones tested, share sheet open or not), so they are likely background devices nearby, **not** the test iPhone. BLE re-run: about 20 Apple advertisers (Find My, Nearby Info, Proximity Pairing) but no AirDrop (type 0x05) advert. Next: a differential run (test iPhone in airplane mode vs. share sheet open) to identify it. `tern-awdl` decoded 2,814/2,814 frames (`examples/decode_pcap.rs`). TLVs seen: 2, 4, 5, 6, 7, 12, 16, 17, 18, 21, 24, 33. The BLE part recorded nothing (adapter not scanning); fixed. |
| E0b | Differential capture, ch 149, 90 s each: (A) test iPhone in airplane mode, (B) test iPhone 1 m away with the AirDrop share sheet open. | `h0-capture.sh 149 90` twice | A device present only in B, matching on Wi-Fi and BLE | **PASS 2026-12-14.** Test iPhone (**iOS 27.2.1**) found: AWDL peer at **-32 dBm** average (other peers -69 to -75), present only in B, schedule includes the home AP's channel 36; BLE address at -43 to -66 dBm sending the AirDrop advert. Its 220 action frames end with **8 zero bytes of padding**, which the strict codec rejected; fixed, and 5,501/5,501 frames in all captures now decode. Two other peers woke in B and answered with `_airdrop._tcp` mDNS (AirDrop discovery working as designed). AWDL: 1,789 frames in B vs 898 in A. NAN: 0. |
| E1 | BLE: capture the iPhone's AirDrop advertisement; replay ours from BlueZ. | `h0-capture.sh` (btmon) | iPhone's AirDrop sheet wakes AWDL in response to our advertisement | pending |
| E2a | IBSS with AWDL BSSID accepted by the driver on 6/149. | `h2-ibss-join.sh` | `PASS` (firmware reports "Joined IBSS") for at least one AWDL channel | **PASS on Intel AX211 (2026-12-13), channel 6 only** (HT20 and NOHT). Channel 149: `EINVAL` in every width (Q8). |
| E2b | Exchange AWDL action and data frames over the IBSS interface. | `h2-awdl-link.sh` + `tern-lab` | Our AWDL frames seen on air; AWDL frames from peers delivered to us | **Partial, 2026-12-14 (AX211, ch 6):** IBSS with the AWDL BSSID plus a concurrent monitor interface works. **TX through nl80211 is impossible by kernel policy** (see §3.2): `ENOTCONN`/`ENOLINK`. **TX by monitor injection works**: 5/5 injected AWDL PSFs seen on air, while the IBSS stays joined. No IBSS beacons were transmitted. RX: registration works, but no AWDL peers were active on ch 6 during the run (the monitor saw none either), so RX is **untested**; it needs the iPhone. |
| E2c | AWDL action frames on 149 from a P2P-device interface while `wlan0` stays associated. | `tern-lab` | Frames seen on air; managed link stays up | **FAIL by design, 2026-12-14:** P2P-device TX of vendor action frames is `EOPNOTSUPP` in cfg80211 (P2P-device sends public action only). RX registration works and remain-on-channel on 149/6 works (29/29), but 0 AWDL frames arrived, consistent with mac80211 accepting only public action frames on P2P-device. Managed `wlan0` TX: `ENOTCONN`/`EINVAL` (only to its own AP). Multicast registrations: `EOPNOTSUPP` on iwlwifi. **H3 is dead; Q9 answered no.** |
| E3 | Join an iPhone's AWDL cluster: be listed as a peer. | `tern-lab` (planned) | iPhone sends unicast to our MAC | planned |
| E4 | IPv6 ping over `tern0` to the iPhone's link-local address. | planned | ping replies | planned |
| E5 | Full AirDrop send and receive. | `tern` (planned) | File arrives on each side | planned |

## 5.1 What an iOS AirDrop receiver announces (E0b, ground truth for Tern)

Three nearby receivers answered the test iPhone's browse. Their records
were identical in structure:

| Record | Value |
|---|---|
| PTR `_services._dns-sd._udp.local` | `_airdrop._tcp.local` |
| PTR `_airdrop._tcp.local` | `<id>._airdrop._tcp.local`, where `<id>` is 12 lowercase hex digits, random per device |
| SRV `<id>._airdrop._tcp.local` | priority 0, weight 0, **port 8770**, target `<uuid>.local` |
| TXT `<id>._airdrop._tcp.local` | **empty** (one zero-length string). OpenDrop's `flags=` key is no longer sent |
| AAAA `<uuid>.local` | link-local `fe80::` address, EUI-64 from the AWDL MAC |
| NSEC | for the instance and the host |

- The SRV target `<uuid>` is **the same UUID the device sends in the AWDL
  Arpa TLV (16)**, so Tern must use one random UUID for both.
- All records have TTL 4500 s. Unique records (SRV, TXT, AAAA, NSEC) carry the
  cache-flush bit; shared PTRs do not.
- The same hosts also announce `_companion-link._tcp` with `rp*` TXT keys
  (Apple Continuity). AirDrop does not need it, so Tern does not announce it.

## 5.2 E0 observations worth acting on

- **iOS hides identities.** AWDL host names are random UUIDs and MACs are
  random, so Tern must do the same (TN-SEC-001).
- **Channel sequences seen:** one peer stayed almost entirely on 149, one
  alternated 6 and 149 (80 MHz, centre 151), and one used 36/38 with 6 and
  149. The last is consistent with also being associated to an AP on channel
  36, which supports the stay-connected design (§3.1).
- **Idle iOS devices keep AWDL running.** The three peers were active in
  every run whatever the test phone did, so AWDL is not only an
  AirDrop-session link.
- **No AirDrop BLE advert in the first runs** was down to the test phone
  not being active or close by, not to iOS hiding it: the differential run
  (E0b) caught it straight away.
- **Recent iOS pads AWDL action frames** with trailing zeros. Tern's codec
  accepts zero-only tails and keeps their length so encoding is lossless. A
  peer implementation should probably pad the same way (to test in E3).
- **AirDrop's sender advert changed** (version 3; layout differs from
  TN-RES-002 S10). Its hashed contact identifiers are personal data. Tern
  will never record or publish them (TN-SEC-001), and they are not written
  in this document.
- **Monitor-mode reception works on iwlwifi**, so the AX211 can serve as a
  capture radio for E2b on another machine.

## 6. Constraints we will not cross

- **No Contacts Only.** It needs Apple-signed validation records. We will not
  forge, extract or replay Apple credentials.
- **No firmware modification**, and no bypassing the kernel's regulatory
  database. We transmit only where `NL80211_FREQUENCY_ATTR_NO_IR` is clear.
- **No Apple code, binaries or firmware** in the repository. See
  [LEGAL.md](../LEGAL.md) (TN-LEG-001).
- Only devices we own, or whose owners have agreed, are tested.
