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
- **Break screen looks** (to test what the stack can do): full screen or a
  movable, resizable window on each monitor; an adjustable see-through
  background, so things behind stay visible (text and buttons stay solid);
  a fade or a zoom in and out; an optional animated scene, soft rising
  bubbles, that runs only while a break is on screen and turns off when the
  system asks for reduced motion; and on Windows an optional blur of what is
  behind. See [Break screen looks](#break-screen-looks).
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
| `MINU_BREAK_STYLE` | `fullscreen` | `fullscreen`, or `window`: a movable, resizable window in the middle of each monitor |
| `MINU_BREAK_OPACITY` | `1` | How solid the break screen's background is, from `0` (only the text) to `1` |
| `MINU_BREAK_FADE` | `none` | `none`, `fade`, or `zoom` (a fade while settling from slightly larger) |
| `MINU_BREAK_FADE_MS` | `600` | How long a fade takes, from `100` to `3000` ms |
| `MINU_BREAK_SCENE` | `none` | `none`, or `bubbles`: soft bubbles rising behind the text |
| `MINU_BREAK_SCENE_MONITORS` | `all` | `all`, or `main`: the scene only on the main monitor, the others plain (uses less power) |
| `MINU_BREAK_BLUR` | | `1`: blur what is behind the break screen (Windows only; use it with `MINU_BREAK_OPACITY` below `1`) |
| `MINU_IGNORE_QUIET` | | `1`: break even during a call or a full-screen app |
| `MINU_EXIT_AFTER_SECS` | | Quit by itself after this long |
| `MINU_TEST_HIDDEN` | | `1`: create and close break windows, but never show them (leak tests) |
| `MINU_LOG` | temp folder | Where to write the event log |
| `MINU_IDLE_BACKEND` | automatic | Force an idle backend, such as `x11` or `gnome-mutter` |

For example, a break every 30 seconds in Persian (PowerShell):

```powershell
$env:MINU_WORK_SECS = 30; $env:MINU_LANG = "fa"; cargo run -p minu-prototype
```

Or a see-through break with a fade and the bubbles scene:

```powershell
$env:MINU_WORK_SECS = 30; $env:MINU_BREAK_OPACITY = 0.6; $env:MINU_BREAK_FADE = "fade"; $env:MINU_BREAK_SCENE = "bubbles"; cargo run -p minu-prototype
```

## Break screen looks

- **Cheapest first:** a plain, solid, full-screen break uses an opaque
  window. A see-through background, a fade, the window style, or blur need a
  transparent window, and the page draws its own background.
- **A fade never shortens a break.** The countdown holds at the full time
  while the windows fade in, and the fade out comes after the full break.
  While a window fades out, clicks already pass through it.
- **Window style:** drag the window by its background; resize it from its
  edges. It stays on top, and the next break opens where you left it, on
  each monitor (until you quit; the real app will save it). It never takes
  the keyboard focus, so you can keep typing; click it to use Esc.
- **Keyboard focus:** no break window takes the focus while it loads hidden
  during the notice. A full-screen break gives the focus to the main
  monitor's window when it appears, so Esc works; the other monitors' windows
  never take it.
- **The bubbles scene** is plain CSS: only `transform` and `opacity` change,
  which the browser engine's compositor moves on the graphics chip without
  redrawing the page. It is paused until the window is on screen, and it
  ends with the window, so nothing runs between breaks.
- **Reduced motion:** when the system asks for less motion
  (`prefers-reduced-motion`: on Windows, Settings › Accessibility › Visual
  effects › Animation effects off; on macOS, Reduce motion; on GNOME,
  Animations off), the scene and the zoom are off. A plain fade stays, as it
  moves nothing. To try it without changing the setting on Windows, start the
  app with `$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--force-prefers-reduced-motion"`.
- **macOS:** a see-through web page needs Tauri's `macos-private-api` option,
  which the Mac App Store does not allow. The prototype leaves it off, so on
  macOS the break screen stays solid and appears at once; the window style
  and the scene work.
- **Linux:** see-through windows need a compositing desktop (GNOME, KDE, and
  the common Wayland desktops are). Blur is not supported.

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

`./scripts/measure-looks.ps1` shows one 25-second break for each look (plain,
see-through, animated, both, the scene on the main monitor only, window
style, blur) and measures CPU, graphics (GPU), and memory during the break,
and in the tray before and after it.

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

### Break screen looks on Windows

Same laptop (Intel Iris Xe graphics), three monitors: 2560×1440 at 125%,
1920×1200 at 150%, and 1440×2560 at 125%. Release build,
`./scripts/measure-looks.ps1`, 10 seconds measured in the middle of a
25-second break. CPU is in % of one core (the laptop has 8 logical cores);
dwm.exe is Windows' compositor, which uses about 7% of one core anyway; GPU is
the 3D engine's use by all processes, as Task Manager counts it.

| Look | App CPU | dwm.exe CPU | GPU | Memory during the break |
|---|---|---|---|---|
| Plain (today's look) | 4.5% | 7% | 0% | 39 MB |
| See-through (0.6), with a fade | 12% | 7% | 0% | 205 MB |
| Blur (see-through 0.35), with a fade | 5% | 7% | 4% | 62 MB |
| Bubbles, all monitors | 36% | 12% | 35% | 295 MB |
| Bubbles, main monitor only | 19% | 9% | 12% | 162 MB |
| See-through and bubbles, all monitors | 47 to 70% | 37 to 51% | 84 to 94% | 225 to 373 MB |
| See-through and bubbles, main monitor only | 26% | 22% | 42% | 79 MB |
| Window style (0.9, zoom, bubbles) | 37% | 24% | 40% | 236 MB |

- **In the tray, before and after every look:** 0 to 0.3% CPU, about 2 MB,
  1 process. Nothing of a break stays behind.
- **Still pictures cost almost nothing,** see-through and blur included:
  once drawn, the screen does not change. A fade lasts only 0.6 s.
- **Motion costs graphics work on every monitor,** 60 times a second. On a
  see-through screen, Windows must also redraw the desktop behind every
  frame, which nearly fills this laptop's graphics chip on three monitors.
  The scene on the main monitor only halves the cost. Stepping the scene at
  30 frames a second from a timer saved little (39% instead of about 45% of
  one core in a quick test), so the prototype keeps plain CSS animations.
- **Two traps, both fixed:** a CSS transition on the countdown ring redrew it
  all the time and cost about half a core during every break (now 4.5%); and
  CSS variables inside the scene's keyframes moved every frame to the page's
  main thread, which about doubled the scene's CPU. Before both fixes the
  bubbles cost 150% of one core; after them, about 50% (debug build).
- **Memory during a break varies a lot** between runs (WebView2's graphics
  process); transparent windows and the scene use more graphics memory
  (164 MB for plain, about 300 MB for see-through with bubbles).
