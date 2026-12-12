#!/usr/bin/env bash
# H0 (TN-RES-001): passively record what an iPhone sends when AirDrop is
# open with receiving set to "Everyone for 10 Minutes". Receive-only: this
# transmits nothing. Records BLE (btmon) and Wi-Fi (monitor mode) together.
#
# usage: sudo experiments/h0-capture.sh [channel] [seconds]
#   channel: 6 or 149 (default 149), seconds: default 60
#
# While it runs: on the iPhone open Photos -> Share -> AirDrop and leave the
# sheet open. Then repeat with the iPhone *receiving* (Control Centre ->
# AirDrop -> Everyone for 10 Minutes) and the Mac/other phone sending, if
# you have one.
# shellcheck source=experiments/lib.sh
source "$(dirname "$0")/lib.sh"
need dumpcap wireshark-cli
need btmon bluez-utils

CH="${1:-149}"; SECS="${2:-60}"
case "$CH" in
    6)   FREQ_ARGS=(2437 HT20) ;;
    44)  FREQ_ARGS=(5220 80 5210) ;;
    149) FREQ_ARGS=(5745 80 5775) ;;
    *)   die "channel must be 6, 44 or 149" ;;
esac

MON=ternmon0
take_card
iw phy "$PHY" interface add "$MON" type monitor flags otherbss control
CREATED_IFACES+=("$MON")
ip link set "$MON" up
iw dev "$MON" set freq "${FREQ_ARGS[@]}" || iw dev "$MON" set freq "${FREQ_ARGS[0]}" HT20

WIFI="$OUT_DIR/h0-$STAMP-ch$CH.pcapng"
BLE="$OUT_DIR/h0-$STAMP-ble.btsnoop"
say "capturing ${SECS}s: Wi-Fi ch$CH -> $WIFI, BLE -> $BLE"
say "now open the AirDrop share sheet on the iPhone"
btmon -w "$BLE" >/dev/null 2>&1 & BTMON=$!
# btmon only records HCI traffic; LE advertisements reach it only while
# the adapter is scanning. Note: this records every BLE device nearby.
bluetoothctl --timeout "$SECS" scan on >/dev/null 2>&1 & SCAN=$!
# dumpcap drops privileges before opening its output file, so stream to
# stdout and let this (root) shell write the file.
dumpcap -q -i "$MON" -a "duration:$SECS" -w - >"$WIFI" 2>"$WIFI.err" || true
[[ -s "$WIFI" ]] || die "Wi-Fi capture is empty: $(cat "$WIFI.err")"
rm -f "$WIFI.err"
kill "$SCAN" "$BTMON" 2>/dev/null || true; wait "$SCAN" "$BTMON" 2>/dev/null || true

if command -v tshark >/dev/null; then
    n_awdl=$(tshark -r "$WIFI" -Y awdl 2>/dev/null | wc -l)
    n_nan=$(tshark -r "$WIFI" -Y 'wifi_nan || wlan.fixed.publicact == 0x09' 2>/dev/null | wc -l)
    say "summary: AWDL frames=$n_awdl  Wi-Fi Aware/NAN frames=$n_nan"
fi
say "attach $WIFI and $BLE to the H0 issue (they contain device MACs and the phone's name)"
