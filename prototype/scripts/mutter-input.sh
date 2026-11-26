#!/usr/bin/env bash
# Simulates one key press (the letter "a") through GNOME Mutter's remote
# desktop D-Bus API. Used by linux-idle-tests.sh on a headless Mutter.
set -euo pipefail

dest=org.gnome.Mutter.RemoteDesktop
session=$(gdbus call --session --dest $dest --object-path /org/gnome/Mutter/RemoteDesktop \
    --method $dest.CreateSession | grep -oE "/org/gnome/Mutter/RemoteDesktop/Session/[A-Za-z0-9_]+")
call() { gdbus call --session --dest $dest --object-path "$session" --method "$dest.Session.$1" "${@:2}" >/dev/null; }

call Start
call NotifyKeyboardKeysym 97 true  # keysym 97 is "a"
call NotifyKeyboardKeysym 97 false
call Stop
