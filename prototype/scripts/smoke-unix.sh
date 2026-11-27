#!/usr/bin/env bash
# Smoke test for Linux and macOS (for CI): runs the prototype with short
# timers (two 6-second breaks, each after a 3-second notice, then it quits by
# itself) and prints memory use while it waits in the tray, during a break,
# and after the break.
#
# Linux: run it inside a display and a D-Bus session, for example
#   xvfb-run -a dbus-run-session -- scripts/smoke-unix.sh target/release/minu-prototype
# Memory is PSS (shared pages split fairly) of the app and its child
# processes (WebKitGTK's web and network processes).
#
# macOS: memory is RSS of the app plus the WebKit XPC services, which macOS
# starts outside the app's process tree.
#
# The break screen look comes from the caller's environment (MINU_BREAK_*).

set -euo pipefail

APP=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
LOG=$(mktemp)
export MINU_LOG=$LOG MINU_WORK_SECS=8 MINU_BREAK_SECS=6 MINU_NOTICE_SECS=3 \
    MINU_IDLE_PAUSE_SECS=1000000 MINU_IDLE_RESET_SECS=1000000 MINU_IGNORE_QUIET=1 \
    MINU_EXIT_AFTER_SECS=45

wait_for() { # pattern, occurrence (1-based)
    for _ in $(seq 1 600); do
        if [[ $(grep -c -- "$1" "$LOG" || true) -ge $2 ]]; then return 0; fi
        sleep 0.1
    done
    echo "Timed out waiting for '$1' #$2. Log so far:"
    cat "$LOG"
    exit 1
}

tree_pids() {
    echo "$1"
    for child in $(pgrep -P "$1" || true); do tree_pids "$child"; done
}

memory() { # label
    local total=0 kb name
    echo "== $1 =="
    if [[ $(uname) == Linux ]]; then
        for pid in $(tree_pids "$PID"); do
            kb=$(awk '/^Pss:/ {print $2}' "/proc/$pid/smaps_rollup" 2>/dev/null || echo 0)
            name=$(cat "/proc/$pid/comm" 2>/dev/null || echo "?")
            echo "  $name: $((kb / 1024)) MB"
            total=$((total + kb))
        done
    else
        for pid in $(tree_pids "$PID") $(pgrep -f 'com.apple.WebKit' || true); do
            kb=$(ps -o rss= -p "$pid" 2>/dev/null | tr -d ' ' || true)
            [[ -z $kb ]] && continue
            name=$(ps -o comm= -p "$pid" | xargs basename)
            echo "  $name: $((kb / 1024)) MB"
            total=$((total + kb))
        done
    fi
    echo "  total: $((total / 1024)) MB"
}

"$APP" &
PID=$!
wait_for 'tray-ready' 1
sleep 3
memory "In the tray"
wait_for 'break-shown' 1
sleep 1
memory "During break 1"
wait_for 'break-end' 1
sleep 4
memory "After break 1"
wait_for 'break-end' 2
wait "$PID" || true

echo "== Event log =="
cat "$LOG"
grep -q 'break-shown n=2' "$LOG" || { echo "FAIL: the second break never showed"; exit 1; }
if [[ -n ${MINU_BREAK_SCENE:-} ]]; then
    grep -q "page scene=$MINU_BREAK_SCENE" "$LOG" || { echo "FAIL: the break page never started its scene"; exit 1; }
fi
echo "PASS"
