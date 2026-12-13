# Tern

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-GOV-001 | 0.1 | Draft | @Blipblopblopblop | 2026-12-13 |

**Open-source AirDrop interoperability for Linux, aiming at the Wi-Fi card
you already have.**

> **Status: research preview.** Nothing transfers files from Apple devices yet: the AWDL link layer is not implemented. The receive core above it (`tern-airdrop`, `ternd`) works and is tested. We are working
> out which Wi-Fi chipsets can speak Apple's peer-to-peer link (AWDL). The
> research programme is in [TN-RES-001](docs/research/RESEARCH.md).

Tern is not affiliated with or endorsed by Apple Inc. AirDrop and AWDL are
trademarks of Apple Inc. and are used here only to describe compatibility.

## What will work

- iPhone, iPad and Mac with AirDrop receiving set to **Everyone for 10 Minutes**.
- **Contacts Only will not work.** It requires Apple-signed identity
  records that only Apple devices signed in to an Apple ID have. This is the
  same limit as Google's Pixel 10 AirDrop support.

## Will my laptop work?

Run the probe. It is read-only and needs no root:

```sh
cargo run --release -p tern-probe
```

It lists four link strategies (see [TN-RES-001 §3](docs/research/RESEARCH.md))
and whether your driver advertises what each one needs:

| Strategy | Typical hardware |
|---|---|
| `awdl-monitor` | Atheros ath9k, MediaTek mt76 (proven by OWL) |
| `awdl-ibss` (new) | Most cards with IBSS support, **including Intel** (under test) |
| `awdl-p2p` | Most cards; discovery only |
| `wifi-aware` | Cards with kernel Wi-Fi Aware/NAN support (arriving for Intel) |

Confirmed results per chipset are in [HARDWARE.md](docs/HARDWARE.md).
Please send yours with the *Hardware report* issue form.

## Repository layout

| Path | Contents |
|---|---|
| `crates/tern-nl80211` | Minimal nl80211 client (capabilities, later frame I/O) |
| `crates/tern-awdl` | AWDL frame codec (pure, fuzzable) |
| `crates/tern-probe` | `tern-probe` hardware capability report |
| `experiments/` | Root-only lab scripts for TN-RES-001 experiments |
| `docs/` | Controlled documents; start at [INDEX.md](docs/INDEX.md) |

## Licence

GPL-3.0-only. See [LICENSE](LICENSE).
