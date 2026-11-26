# Roadmap

This is a living plan. Items move as the project takes shape.

## Phase 0: Foundation (current)

- [x] Repository, license, and readme
- [ ] Choose the tech stack (see open decisions below)
- [ ] Set up the project skeleton and continuous integration (CI) builds for Windows and Linux

## Phase 1: Minimum viable app

- [ ] Tray icon with menu: pause, resume, skip next break, settings, quit
- [ ] Micro break timer (default: every 20 min, 20 s)
- [ ] Long break timer (default: every 50 min, 5 min)
- [ ] Break window with a countdown and a short suggestion (eyes or movement)
- [ ] Skip and postpone buttons
- [ ] Idle detection: reset timers after time away from the keyboard
- [ ] Settings window for intervals and durations
- [ ] Settings saved to a local config file
- [ ] Start on login

## Phase 2: Customization

- [ ] Your own break ideas and exercises, with optional images
- [ ] Notification styles: toast only, small window, full-screen overlay
- [ ] Multi-monitor support
- [ ] Strict mode (no skipping)
- [ ] Do-not-disturb: stay silent during full-screen apps, presentations, and calls
- [ ] Work-hours schedule (for example, weekdays 9:00–18:00)
- [ ] Sounds at break start and end
- [ ] Light and dark themes
- [ ] Pre-break warning ("break in 30 s")
- [ ] Local statistics: breaks taken and skipped

## Phase 3: Distribution

- [ ] Windows installer (MSI or MSIX), winget package
- [ ] Linux packages: AppImage, Flatpak, .deb
- [ ] Auto-update
- [ ] Code signing
- [ ] Project website
- [ ] Optional: Microsoft Store and Flathub listings

## Phase 4: Beyond breaks

- [ ] Focus sessions (Pomodoro-style work and rest cycles)
- [ ] Custom recurring reminders (water, posture, anything you like)
- [ ] Countdown timers and stopwatches
- [ ] Routines: a sequence of timed steps, such as a stretching set
- [ ] Profiles (for example, "office day" and "home day")

## Design principle: one engine, many features

Breaks are the first feature, not the whole app. Keep the core split into parts that do not depend on the break UI:

- **Scheduler engine:** intervals, countdowns, idle detection, pause and resume, work hours, do-not-disturb rules
- **Activities:** what happens when a timer fires (a break, a focus session, a reminder, a routine step)
- **Presenters:** how it is shown (toast, small window, full-screen overlay, sound)

A new feature should then be a new activity type, with no change to the engine.

## Open decisions

### Tech stack

| Option | Pros | Cons |
|--------|------|------|
| **Tauri 2** (Rust + web UI) | Small installers (a few MB), low memory use, good tray and multi-window support, flexible UI | Rust learning curve, Linux Wayland quirks |
| Electron (JS/TS) | Very mature, many examples | Large installers (~100 MB), higher memory use |
| .NET + Avalonia (C#) | Native feel, single language | Smaller ecosystem for tray and overlay work on Linux |
| Qt (C++ or Python) | Mature and native on both platforms | Heavier toolchain, licensing to check if sold |

Current leaning: **Tauri 2**, because a background app should be light. Its Rust core is a good home for the scheduler engine.

### Licensing and contributions

The code is GPL-3.0. Before accepting outside code contributions, decide whether to require a Contributor License Agreement (CLA), so the project can still be offered under other terms later.
