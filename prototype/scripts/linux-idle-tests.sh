#!/usr/bin/env bash
# Linux idle detection tests on virtual displays (for CI, no desktop needed):
#   - X11:            Xvfb, input simulated with xdotool
#   - Wayland:        Sway (wlroots) headless, input simulated with wtype
#   - GNOME:          Mutter headless, input through Mutter's remote desktop API
#   - KDE (optional): KWin virtual, when kwin_wayland is installed
#
# Needs: xvfb xdotool sway wtype mutter dbus libglib2.0-bin
# Usage: scripts/linux-idle-tests.sh path/to/idle_probe
# Writes a Markdown table to $GITHUB_STEP_SUMMARY when it is set.

set -uo pipefail

PROBE=$(realpath "${1:?usage: linux-idle-tests.sh path/to/idle_probe}")
SCRIPTS=$(dirname "$(realpath "$0")")
SUMMARY=()
FAILED=0
PIDS=()

cleanup() {
    for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null; done
}
trap cleanup EXIT

record() { # name, PASS|FAIL|SKIP, detail
    SUMMARY+=("| $1 | $2 | ${3//|/\\|} |")
    echo "==> $1: $2 ($3)"
    if [[ $2 == FAIL ]]; then FAILED=1; fi
}

# Runs the probe with extra environment variables and records the result.
# A failure of a test that is not required is recorded as SKIP.
probe() { # name, required (yes|no), VAR=value... -- probe arguments...
    local name=$1 required=$2 out status
    shift 2
    local vars=()
    while [[ $1 != -- ]]; do vars+=("$1"); shift; done
    shift
    out=$(env "${vars[@]}" "$PROBE" "$@" 2>&1)
    status=$?
    echo "$out"
    local backend
    backend=$(grep -m1 '^backend:' <<<"$out" | sed 's/^backend: //')
    if [[ $status -eq 0 ]]; then
        record "$name" PASS "$backend; $(tail -n 1 <<<"$out")"
    elif [[ $required == yes ]]; then
        record "$name" FAIL "$(tail -n 1 <<<"$out")"
    else
        record "$name" SKIP "$(tail -n 1 <<<"$out")"
    fi
}

# Starts a Wayland compositor in a fresh runtime folder.
# Sets RUNTIME and SOCKET for the tests that follow.
start_wayland() { # log name, command...
    RUNTIME=$(mktemp -d)
    chmod 700 "$RUNTIME"
    local log=$RUNTIME/$1.log
    shift
    XDG_RUNTIME_DIR=$RUNTIME "$@" >"$log" 2>&1 &
    PIDS+=($!)
    for _ in $(seq 1 150); do
        SOCKET=$(find "$RUNTIME" -maxdepth 1 -name 'wayland-[0-9]*' ! -name '*.lock' -printf '%f\n' | head -n 1)
        if [[ -n $SOCKET ]]; then
            sleep 1
            return 0
        fi
        sleep 0.1
    done
    echo "The compositor did not start. Its log:"
    cat "$log"
    return 1
}

show_idle_globals() {
    echo "Idle-related Wayland globals:"
    XDG_RUNTIME_DIR=$RUNTIME WAYLAND_DISPLAY=$SOCKET "$PROBE" globals | grep -iE 'idle' || echo "  (none)"
}

echo "### X11: Xvfb"
Xvfb :99 -screen 0 1280x800x24 -nolisten tcp >/dev/null 2>&1 &
PIDS+=($!)
sleep 2
probe "X11 (Xvfb): idle grows, input resets it" yes \
    DISPLAY=:99 -- check --threshold-ms 1000 --input-cmd "xdotool mousemove_relative -- 5 5"

echo "### Wayland: Sway (wlroots), headless"
if start_wayland sway env WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    sway --config /dev/null; then
    show_idle_globals
    probe "Wayland, Sway: idle grows, input resets it" yes \
        XDG_RUNTIME_DIR="$RUNTIME" WAYLAND_DISPLAY="$SOCKET" -- \
        check --threshold-ms 1000 --input-cmd "wtype a"
else
    record "Wayland, Sway" FAIL "the compositor did not start"
fi

echo "### GNOME: Mutter, headless (with its own D-Bus session)"
DBUS_SESSION_BUS_ADDRESS=$(dbus-daemon --session --fork --print-address)
export DBUS_SESSION_BUS_ADDRESS
if start_wayland mutter mutter --headless --wayland --no-x11 --virtual-monitor 1280x800; then
    show_idle_globals
    probe "GNOME, Mutter: automatic backend choice, idle grows" yes \
        XDG_RUNTIME_DIR="$RUNTIME" WAYLAND_DISPLAY="$SOCKET" -- \
        check --threshold-ms 1000 --grow-only
    probe "GNOME, Mutter: input resets idle (remote desktop API)" no \
        XDG_RUNTIME_DIR="$RUNTIME" WAYLAND_DISPLAY="$SOCKET" -- \
        check --backend gnome-mutter --threshold-ms 1000 --input-cmd "$SCRIPTS/mutter-input.sh"
    # Stop Mutter, so the KDE test cannot fall back to Mutter's D-Bus idle monitor.
    kill "${PIDS[-1]}" 2>/dev/null
    sleep 1
else
    record "GNOME, Mutter" FAIL "the compositor did not start"
fi

echo "### KDE: KWin, virtual (optional)"
if command -v kwin_wayland >/dev/null; then
    if start_wayland kwin env KWIN_COMPOSE=Q kwin_wayland --virtual --no-lockscreen --width 1280 --height 800; then
        show_idle_globals
        probe "KDE, KWin: automatic backend choice, idle grows" no \
            XDG_RUNTIME_DIR="$RUNTIME" WAYLAND_DISPLAY="$SOCKET" -- \
            check --threshold-ms 1000 --grow-only
        probe "KDE, KWin: input resets idle" no \
            XDG_RUNTIME_DIR="$RUNTIME" WAYLAND_DISPLAY="$SOCKET" -- \
            check --threshold-ms 1000 --input-cmd "wtype a"
    else
        record "KDE, KWin" SKIP "the compositor did not start"
    fi
else
    record "KDE, KWin" SKIP "kwin_wayland is not installed"
fi

{
    echo "### Linux idle detection"
    echo
    echo "| Test | Result | Detail |"
    echo "|---|---|---|"
    printf '%s\n' "${SUMMARY[@]}"
} | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"

exit $FAILED
