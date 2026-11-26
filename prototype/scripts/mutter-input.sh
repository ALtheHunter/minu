#!/usr/bin/env bash
# Simulates one key press (the letter "a") through GNOME Mutter's remote
# desktop D-Bus API. Used by linux-idle-tests.sh on a headless Mutter.
#
# Mutter closes a remote desktop session as soon as the D-Bus connection
# that created it goes away, so every call must use the same connection.
# One gdbus process per call does not work; one Python process does.
set -euo pipefail

exec python3 - <<'EOF'
from gi.repository import Gio, GLib

NAME = "org.gnome.Mutter.RemoteDesktop"
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)


def call(path, interface, method, args=None):
    return bus.call_sync(NAME, path, interface, method, args, None,
                         Gio.DBusCallFlags.NONE, 5000, None)


session = call("/org/gnome/Mutter/RemoteDesktop", NAME, "CreateSession").unpack()[0]
s = NAME + ".Session"
call(session, s, "Start")
call(session, s, "NotifyKeyboardKeysym", GLib.Variant("(ub)", (97, True)))  # 97 is "a"
call(session, s, "NotifyKeyboardKeysym", GLib.Variant("(ub)", (97, False)))
call(session, s, "Stop")
EOF
