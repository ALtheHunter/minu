# Minu tech stack prototype

A small, throwaway app to test the planned tech stack before building the real
Minu: **Tauri 2** (a Rust core with a web page for the UI). It answers one
question: is this stack light, fast, and capable enough for a break app that
runs all day on Windows, Linux, and macOS?

This is not the app. The real app will get its own architecture and code.

## What it does

- **Tray icon** with a menu: status ("Next break in 4:32"), take a break now,
  don't wait for an app, pause for 30 minutes or 1 hour, resume, language
  (English or فارسی), quit. The icon shows the minutes to the next break, and
  the seconds in the last minute (amber); the tooltip shows the exact time.
- **Break timer:** a micro break every 20 minutes, 20 seconds long.
- **Notice before a break:** 10 seconds before, a small see-through card in a
  corner of the main screen counts down. It never takes the keyboard focus,
  and clicks pass through it.
- **Break windows on every monitor:** borderless and always on top, with a
  countdown, "In 5 minutes", "Skip", and Esc to skip. They load hidden during
  the notice and appear at once. The countdown starts only when every window
  is on screen, so a slow start never shortens the break.
- **Idle detection:** after 1 minute without keyboard or mouse input the timer
  stops; 5 minutes away counts as a break; so does sleep.
- **Quiet-time signals (Windows):** a due break waits while any app uses the
  microphone or camera (you are probably in a call), or while a full-screen app
  or presentation is running. It asks Windows live: the running recording
  sessions in the audio system for the microphone, and the Media Foundation
  sensor activity monitor for the camera. Any app counts, not only a list of
  known call apps. When the call ends, the break comes 1 minute later, so you
  can finish your notes. If an app keeps the microphone open after a call
  (Teams does), "Don't wait for …" in the tray menu ignores that app until
  you quit.
- **Translations:** all text lives in [`app/ui/i18n`](app/ui/i18n), shared by the
  tray menu and the break window. Persian is right-to-left, with Persian digits.

## Layout

| Folder | What |
|---|---|
| [`crates/minu-platform`](crates/minu-platform) | No UI. Idle time and quiet-time signals for each system, with two probe programs in `examples/` |
| [`app`](app) | The Tauri app: tray, timer engine, break windows |
| [`app/ui`](app/ui) | The break page and the notice (HTML, CSS, JavaScript), and the language files |
| [`scripts`](scripts) | Measurement and test scripts |

## Build and run

You need [Rust](https://www.rust-lang.org/tools/install) and the system
packages listed in [Tauri's prerequisites](https://v2.tauri.app/start/prerequisites/).
On Windows 10 and 11, the WebView2 runtime is usually installed already.

```sh
cd prototype
cargo run -p minu-prototype          # debug build, logs in the console
cargo test --workspace               # unit tests
```

To build the optimized app and the installer, install the Tauri CLI
(`cargo install tauri-cli --version "^2.12" --locked`), then:

```sh
cd prototype/app
cargo tauri build --bundles nsis     # Windows; on Linux: deb,appimage; on macOS: app,dmg
```

### Settings for testing

The prototype reads these environment variables:

| Variable | Default | Meaning |
|---|---|---|
| `MINU_LANG` | `en` | `en` or `fa` |
| `MINU_WORK_SECS` | `1200` | Work time between breaks |
| `MINU_BREAK_SECS` | `20` | Break length |
| `MINU_POSTPONE_SECS` | `300` | How far "In 5 minutes" moves the break |
| `MINU_IDLE_PAUSE_SECS` | `60` | Idle this long: the timer stops |
| `MINU_IDLE_RESET_SECS` | `300` | Idle this long: counts as a break |
| `MINU_NOTICE_SECS` | `10` | The notice appears this long before a break; `0`: no notice |
| `MINU_NOTICE_CORNER` | `top-right` | `top-right`, `top-left`, `bottom-right`, or `bottom-left` |
| `MINU_NOTICE_OPACITY` | `0.88` | How solid the notice is, from `0.2` to `1` |
| `MINU_AFTER_QUIET_SECS` | `60` | After a call or full-screen app ends, the break waits this long |
| `MINU_TRAY_COUNTER` | `1` | `0`: keep the plain icon, without the minutes |
| `MINU_IGNORE_QUIET` | | `1`: break even during a call or a full-screen app |
| `MINU_EXIT_AFTER_SECS` | | Quit by itself after this long |
| `MINU_TEST_HIDDEN` | | `1`: create and close break windows, but never show them (leak tests) |
| `MINU_LOG` | temp folder | Where to write the event log |
| `MINU_IDLE_BACKEND` | automatic | Force an idle backend, such as `x11` or `gnome-mutter` |

For example, a break every 30 seconds in Persian (PowerShell):

```powershell
$env:MINU_WORK_SECS = 30; $env:MINU_LANG = "fa"; cargo run -p minu-prototype
```

## Idle detection

| System | How |
|---|---|
| Windows | `GetLastInputInfo` |
| macOS | `CGEventSourceSecondsSinceLastEventType`, no permission needed |
| Linux, Wayland | The `ext-idle-notify-v1` protocol (KDE Plasma, Sway, Hyprland, COSMIC, and other wlroots compositors), then GNOME's `org.gnome.Mutter.IdleMonitor` over D-Bus, then `org.freedesktop.ScreenSaver` |
| Linux, X11 | The MIT-SCREEN-SAVER extension, over a pure-Rust X11 connection |

On Wayland it never asks X11 (through XWayland) for the idle time: XWayland
only sees input sent to X11 windows, which is why idle detection is broken in
many apps on Wayland.

Try it with the probe:

```sh
cargo run -p minu-platform --example idle_probe                  # print the idle time
cargo run -p minu-platform --example idle_probe -- check --inject  # Windows self test
cargo run -p minu-platform --example signals_probe -- --seconds 60 # watch the quiet-time signals
cargo run -p minu-platform --example signals_probe -- record 10    # open the microphone for 10 s (run it next to the watcher)
cargo run -p minu-platform --example signals_probe -- audio 120    # apps recording and playing sound, with their levels
```

[`scripts/linux-idle-tests.sh`](scripts/linux-idle-tests.sh) tests the Linux
backends on virtual displays (Xvfb, a headless Sway, a headless GNOME Mutter,
and KDE's KWin), with simulated input. The [Prototype workflow](../.github/workflows/prototype.yml)
runs it, builds the app on all three systems, and runs a short smoke test with
memory numbers on each.

## Measuring

On Windows, after a release build:

```powershell
./scripts/measure.ps1
```

It starts the app several times to time the startup, leaves it in the tray to
measure memory and CPU, then lets it open three short breaks (8 seconds each,
on every monitor) to measure memory during and after a break. Memory is summed
over the app and the WebView2 processes it starts.

`./scripts/leak-test.ps1` runs 30 break cycles with hidden windows and checks
that memory, handles, and threads stay flat.

## Results on Windows

Release build, on a 4-core laptop with 8 GB of RAM, Windows 11, and three
monitors at 125%, 150%, and 125% scaling (one in portrait).

| Measure | Result | Target |
|---|---|---|
| Installer (NSIS) | 1.1 MB | about 15 MB or less |
| App (exe) | 3.1 MB | |
| Start to tray icon | 50 ms (median of 5); a cold start: about 200 to 250 ms | about 1 s |
| CPU while waiting in the tray | none measurable in 60 s | about 0% |
| Memory while waiting in the tray | 2 MB private memory at start, about 7 MB after many breaks; Task Manager shows under 3 MB | about 80 MB or less |
| Memory during a break, 3 monitors | 60 to 270 MB (Task Manager's measure, summed over 9 processes) | |
| Memory after a break | back to 1 process: WebView2 exits | |
| Break windows on screen | about 1.0 to 1.4 s after the break starts (once 2.8 s) | |
| Leak test, 30 breaks | memory flat after about 8 breaks; threads and window objects flat; 3 more kernel handles per break | |

The main design choice behind these numbers: **no web page stays open between
breaks.** The app waits as one small Rust process, and WebView2 runs only while
a break is on screen. Most of the memory during a break is WebView2's graphics
process drawing three large monitors. Ideas if that matters later: one web
page on the main monitor and plain dimmed windows on the others, or software
rendering. If one second ever feels slow, the windows can be created hidden a
few seconds before the break.
