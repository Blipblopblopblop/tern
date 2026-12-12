#!/usr/bin/env bash
# Q8 (TN-RES-001): record what the card's own (self-managed) regulatory
# domain becomes once it is no longer associated to an access point. Intel
# LAR learns the country from the AP; unassociated it may fall back to the
# world domain, where 5 GHz is passive-only. Transmits nothing.
# usage: sudo experiments/q8-regdomain.sh
# shellcheck source=experiments/lib.sh
source "$(dirname "$0")/lib.sh"

LOG="$OUT_DIR/q8-$STAMP.log"
dump() {
    { echo "### $1"; iw reg get | sed -n "/${PHY/phy/phy#}/,/^$/p"
      iw phy "$PHY" channels | grep -A2 -E '\[(6|44|149)\] ' | grep -v '^--'; } >>"$LOG"
}
dump "associated (before)"
take_card
iw dev "$IFACE" set type ibss
ip link set "$IFACE" up
sleep 5
dump "unassociated, IBSS mode, after 5 s"
say "results in $LOG"
