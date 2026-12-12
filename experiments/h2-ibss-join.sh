#!/usr/bin/env bash
# H2 step 1 (TN-RES-001): does the driver/firmware let us run an IBSS with
# AWDL's fixed BSSID on AWDL channels? If yes, the card will ACK unicast
# frames addressed to it under that BSSID, which is what monitor mode lacks.
#
# usage: sudo experiments/h2-ibss-join.sh
# Transmits IBSS beacons for ~10 s per channel. Records results to a log.
# shellcheck source=experiments/lib.sh
source "$(dirname "$0")/lib.sh"

BSSID=00:25:00:ff:94:73
LOG="$OUT_DIR/h2-$STAMP.log"
take_card
iw dev "$IFACE" set type ibss
ip link set "$IFACE" up

for spec in "2437 HT20" "2437 NOHT" "5745 NOHT" "5745 HT20" "5745 80MHz"; do
    read -r freq width <<<"$spec"
    say "join IBSS freq=$freq width=$width bssid=$BSSID"
    if out=$(iw dev "$IFACE" ibss join tern-h2 "$freq" "$width" fixed-freq "$BSSID" 2>&1); then
        # Accepting the request is not joining: poll for the firmware to
        # actually start the IBSS (iw reports "Joined IBSS <bssid>").
        joined=""
        for _ in $(seq 1 30); do
            link=$(iw dev "$IFACE" link 2>&1 || true)
            if grep -q "Joined IBSS" <<<"$link"; then joined=yes; break; fi
            sleep 1
        done
        if [[ -n "$joined" ]]; then
            echo "PASS freq=$freq width=$width: $(head -1 <<<"$link")" | tee -a "$LOG"
        else
            echo "ACCEPTED-NOT-JOINED freq=$freq width=$width (no IBSS after 30 s)" | tee -a "$LOG"
        fi
        { iw dev "$IFACE" info; echo "$link"; } >>"$LOG"
        iw dev "$IFACE" ibss leave || true
    else
        echo "FAIL freq=$freq width=$width: $out" | tee -a "$LOG"
    fi
done
journalctl -k --since "-2 min" --no-pager 2>/dev/null | grep -i iwl >>"$LOG" || true
say "results in $LOG"
