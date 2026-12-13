# Hardware Compatibility

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| TN-HW-001 | 0.3 | Living | @Blipblopblopblop | 2026-12-13 |

"Probe" means what `tern-probe` reports from driver capabilities.
"Confirmed" means a TN-RES-001 experiment passed on that hardware. Only
confirmed results count as support.

| Chipset | Driver | Kernel | awdl-ibss | awdl-monitor | awdl-p2p | wifi-aware | Experiments passed | Reporter |
|---|---|---|---|---|---|---|---|---|
| Intel Wi-Fi 6E AX211 (Raptor Lake CNVi), fw 89 | iwlwifi / iwlmvm | 7.3.8 | **E2a pass (ch 6 only)**; E2b: nl80211 TX blocked by kernel policy, RX untested | **injection works (E2b, ch 6, concurrent with IBSS)** | **E2c fail by design** (kernel policy) | probe: unavailable | E0 (monitor RX), E2a, E2b partial, E2c | @Blipblopblopblop |

Regulatory note: whether you may transmit on channels 44 and 149 depends on
your country and on the card's own regulatory rules. On the AX211 above
(country AU), channels 6 and 149 allow transmission; 44 is passive-only.
