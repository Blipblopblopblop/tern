# shellcheck shell=bash disable=SC2034
# Shared helpers for Tern experiments. Sourced, not executed.
# Every experiment takes the Wi-Fi card away from NetworkManager and
# ALWAYS gives it back on exit (Ctrl-C included).

set -euo pipefail

die() { echo "error: $*" >&2; exit 1; }
say() { echo "==> $*"; }

[[ $EUID -eq 0 ]] || die "run with sudo (needs CAP_NET_ADMIN to change interface modes)"

IFACE="${TERN_IFACE:-$(iw dev | awk '/Interface/{print $2; exit}')}"
[[ -n "$IFACE" ]] || die "no Wi-Fi interface found (set TERN_IFACE)"
PHY="phy$(iw dev "$IFACE" info | awk '/wiphy/{print $2}')"
OUT_DIR="${TERN_OUT:-$(dirname "$0")/../captures}"
mkdir -p "$OUT_DIR"
STAMP="$(date +%Y%m%d-%H%M%S)"
CREATED_IFACES=()

restore() {
    set +e
    say "restoring $IFACE"
    for i in "${CREATED_IFACES[@]}"; do iw dev "$i" del 2>/dev/null; done
    iw dev "$IFACE" ibss leave 2>/dev/null
    ip link set "$IFACE" down 2>/dev/null
    iw dev "$IFACE" set type managed 2>/dev/null
    ip link set "$IFACE" up 2>/dev/null
    command -v nmcli >/dev/null && nmcli device set "$IFACE" managed yes 2>/dev/null
    # captures are written as root; hand them back to the invoking user
    [[ -n "${SUDO_USER:-}" ]] && chown -R "$SUDO_USER:" "$OUT_DIR" 2>/dev/null
    if command -v nm-online >/dev/null; then
        if nm-online -q -t 45; then say "network back online"
        else say "network not back yet; NetworkManager will keep trying"; fi
    fi
}

take_card() {
    trap restore EXIT
    trap 'exit 130' INT TERM HUP
    command -v nmcli >/dev/null && nmcli device set "$IFACE" managed no
    ip link set "$IFACE" down
}

need() { command -v "$1" >/dev/null || die "$1 not found; install: sudo pacman -S --needed $2"; }
