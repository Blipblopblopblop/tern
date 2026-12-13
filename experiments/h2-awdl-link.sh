#!/usr/bin/env bash
# E2b (TN-RES-001): can an IBSS interface with the AWDL BSSID receive and
# transmit AWDL action frames through the standard nl80211 API? A monitor
# interface on the same radio records what really goes on air, including
# our own frames, as a check.
#
# usage: sudo experiments/h2-awdl-link.sh   (build tern-lab --release first)
# Channel 6 only: Intel LAR forbids initiating on 5 GHz when unassociated (Q8).
# shellcheck source=experiments/lib.sh
source "$(dirname "$0")/lib.sh"
need dumpcap wireshark-cli

LAB="$(dirname "$0")/../target/release/tern-lab"
[[ -x "$LAB" ]] || die "build first: cargo build --release -p tern-lab"
BSSID=00:25:00:ff:94:73
LOG="$OUT_DIR/e2b-$STAMP.log"
CAP="$OUT_DIR/e2b-$STAMP-ch6.pcapng"
MON=ternmon0
MAC=$(cat "/sys/class/net/$IFACE/address")

take_card
iw dev "$IFACE" set type ibss
ip link set "$IFACE" up
iw dev "$IFACE" ibss join tern-e2b 2437 HT20 fixed-freq "$BSSID"
for _ in $(seq 1 30); do grep -q "Joined IBSS" <<<"$(iw dev "$IFACE" link)" && break; sleep 1; done
iw dev "$IFACE" link | tee -a "$LOG"

iw phy "$PHY" interface add "$MON" type monitor flags otherbss control
CREATED_IFACES+=("$MON")
ip link set "$MON" up
dumpcap -q -i "$MON" -a duration:50 -w - >"$CAP" 2>/dev/null & DUMP=$!
sleep 2

{
  echo "### listen on IBSS (20 s)";     "$LAB" listen --on "$IFACE" --secs 20 2>&1
  echo "### tx-probe broadcast";         "$LAB" tx-probe --on "$IFACE" --count 5 2>&1
  echo "### tx-probe broadcast, status"; "$LAB" tx-probe --on "$IFACE" --count 5 --wait-ack 2>&1
  echo "### tx-probe unicast";           "$LAB" tx-probe --on "$IFACE" --count 3 --to 02:11:22:33:44:55 2>&1
  echo "### tx-probe broadcast, freq 2437"; "$LAB" tx-probe --on "$IFACE" --freq 2437 --count 5 2>&1
  echo "### inject on monitor, src=$MAC"; "$LAB" inject --on "$MON" --src "$MAC" --count 5 2>&1
} | tee -a "$LOG"
wait "$DUMP" || true

if command -v tshark >/dev/null; then
  {
    echo "### on-air check ($CAP)"
    echo "AWDL action frames by transmitter:"
    tshark -r "$CAP" -Y awdl -T fields -e wlan.sa 2>/dev/null | sort | uniq -c
    echo "our own AWDL frames (sa=$MAC): $(tshark -r "$CAP" -Y "awdl && wlan.sa==$MAC" 2>/dev/null | wc -l)"
    echo "our IBSS beacons: $(tshark -r "$CAP" -Y "wlan.fc.type_subtype==8 && wlan.sa==$MAC" 2>/dev/null | wc -l)"
  } | tee -a "$LOG"
fi
say "log: $LOG"
