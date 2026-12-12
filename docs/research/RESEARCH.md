# Research Programme: AirDrop Interoperability on Commodity Linux Hardware

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-RES-001 | 0.3 | Draft | @Blipblopblopblop | 2026-12-13 |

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
| L1 | BLE advertisement | Sender advertises an Apple Continuity "AirDrop" message; receivers in Everyone mode wake AWDL. | Any BLE adapter (BlueZ) | Public (OpenDrop); unconfirmed on iOS 26 |
| L2 | Link: AWDL | Proprietary peer-to-peer Wi-Fi. Peers elect a master, sync time with action frames (PSF/MIF) and hop channels 6/44/149 on a shared schedule. Data frames carry IPv6 under BSSID `00:25:00:ff:94:73`. | **The hard part** (§3) | Public (OWL) |
| L2' | Link: Wi-Fi Aware | iOS 26 implements Wi-Fi Aware 4.0 under the EU DMA. Unknown whether AirDrop itself uses it with non-Apple peers. | NAN-capable driver | **Unknown (Q1)** |
| L3 | Discovery | DNS-SD `_airdrop._tcp` over link-local IPv6 on the AWDL link. | none | Public (OpenDrop) |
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

### 3.1 Design consequence of Q8: stay connected

Apple devices run AWDL *next to* their normal Wi-Fi connection. On Intel,
that is also the only way to keep 5 GHz transmit rights (Q8). So the preferred
Intel layout is:

- `wlan0` stays associated to the user's network (they keep internet access);
- a **concurrent** P2P-device interface carries AWDL action frames on 149 or 6 (H3, Q9);
- the data path uses H2 on channel 6 when disconnected, or whatever
  concurrent mode Q10 finds.

`tern-probe` reads channel permissions *at the moment it runs*. On Intel,
5 GHz results are only representative while associated.

`tern-probe` reports which of these a machine's driver claims to support.
Driver claims are only prerequisites. A strategy is "working" for a chipset
only when experiment E-x below passes, and that is recorded in
[HARDWARE.md](../HARDWARE.md).

## 4. Open questions

| ID | Question | Settled by |
|---|---|---|
| Q1 | Does iOS 26 AirDrop discover or accept a peer over Wi-Fi Aware instead of AWDL? Which link does a Pixel 10 use? | E0 captures (look for NAN service discovery frames during AirDrop) |
| Q2 | Does iOS 26 still accept self-signed TLS and the OpenDrop `/Discover` flow in Everyone mode? | E5 |
| Q3 | Will iOS keep a data session with a peer that advertises a single-channel sequence? | E3 |
| Q4 | Does iwlwifi in IBSS mode pass non-RFC1042 LLC frames (OUI `00:17:f2`) both ways through a packet socket? | E2b |
| Q5 | Do IBSS beacons carrying the AWDL BSSID make iOS ignore or drop us? | E3 |
| Q6 | Does the firmware filter unicast from a transmitter it has no station entry for, before mac80211 can add it? | E2b |
| Q7 | Does the iPhone need our BLE advertisement before it turns on AWDL in Everyone mode? | E1 |
| Q8 | Why does the kernel refuse IBSS on 5745 MHz when the channel allows transmission? **Answered 2026-12-13 (`q8-regdomain.sh`):** on Intel (self-managed regulatory, LAR), 5 GHz channels such as 149 allow transmission only while associated to an AP. Seconds after leaving managed mode they become No-IR. Channel 6 stays usable. This is regulatory behaviour and we respect it. Consequence: see §3.1. | done |
| Q9 | With the normal Wi-Fi connection kept up, can a concurrent P2P-device interface (H3) send and receive AWDL action frames on 149? iwlwifi allows managed + P2P-device on two channels. | E2c |
| Q10 | Is there any concurrent interface type (P2P-GO or P2P-client with a chosen BSSID, …) whose firmware will ACK AWDL unicast while the managed link stays up? | E2c, kernel/driver reading |

## 5. Experiments

Each experiment has a script in `experiments/`, a pass criterion, and an
outcome recorded in this table and the changelog. Captures contain device MAC
addresses and device names. Never commit them (`captures/` is git-ignored).

| ID | Purpose | Script | Pass criterion | Result |
|---|---|---|---|---|
| E0 | Observe iOS 26 AirDrop on air: AWDL vs Wi-Fi Aware, channels, TLVs. Receive-only. | `h0-capture.sh 149` and `h0-capture.sh 6` | AWDL or NAN frames from the iPhone captured while the share sheet is open | pending |
| E1 | BLE: capture the iPhone's AirDrop advertisement; replay ours from BlueZ. | `h0-capture.sh` (btmon) | iPhone's AirDrop sheet wakes AWDL in response to our advertisement | pending |
| E2a | IBSS with AWDL BSSID accepted by the driver on 6/149. | `h2-ibss-join.sh` | `PASS` (firmware reports "Joined IBSS") for at least one AWDL channel | **PASS on Intel AX211 (2026-12-13), channel 6 only** (HT20 and NOHT). Channel 149: `EINVAL` in every width (Q8). |
| E2b | Exchange AWDL action and data frames over the IBSS interface. | `tern-lab` (planned) | Action frame seen by a second capture radio; unicast data to us is ACKed (seen in capture) | planned |
| E2c | AWDL action frames on 149 from a P2P-device interface while `wlan0` stays associated. | `tern-lab` (planned) | Frames seen on air; managed link stays up | planned |
| E3 | Join an iPhone's AWDL cluster: be listed as a peer. | `tern-lab` (planned) | iPhone sends unicast to our MAC | planned |
| E4 | IPv6 ping over `tern0` to the iPhone's link-local address. | planned | ping replies | planned |
| E5 | Full AirDrop send and receive. | `tern` (planned) | File arrives on each side | planned |

## 6. Constraints we will not cross

- **No Contacts Only.** It needs Apple-signed validation records. We will not
  forge, extract or replay Apple credentials.
- **No firmware modification**, and no bypassing the kernel's regulatory
  database. We transmit only where `NL80211_FREQUENCY_ATTR_NO_IR` is clear.
- **No Apple code, binaries or firmware** in the repository. See
  [LEGAL.md](../LEGAL.md) (TN-LEG-001).
- Only devices we own, or whose owners have agreed, are tested.
