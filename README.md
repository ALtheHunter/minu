# Pacewell

**Pace your day: gentle, customizable reminders for breaks, focus, and healthy habits.**

Pacewell is a desktop app for Windows and Linux. It runs quietly in the system tray and helps you keep a healthy rhythm while you work.

The first feature is **break reminders**:

- **Micro breaks** (every few minutes): blink, roll your eyes, look at something far away. This follows the 20-20-20 rule: every 20 minutes, look at something 20 feet (about 6 m) away for 20 seconds.
- **Long breaks** (less often): stand up, walk, stretch, or switch to a standing desk for a while.

Under the hood, Pacewell is built around a flexible timer and scheduling engine, so it can grow into more: focus sessions, custom recurring reminders, and daily routines.

It should stay out of your way, be easy to customize, and never interrupt a meeting or a presentation.

> **Status:** early planning. There is nothing to install yet. See the [roadmap](docs/ROADMAP.md).

## Planned features

**Breaks (first release)**

- Two break types (micro and long), each with its own interval and duration
- Break screens on all monitors, from a soft notification up to a full-screen overlay
- Skip, postpone, or snooze a break, with an optional strict mode
- Pause reminders for a set time, or until you resume them
- Idle detection: time away from the computer counts as a break
- Stays silent during full-screen apps, presentations, and calls
- Your own break ideas, exercises, messages, and sounds
- Work-hours schedule, start on login, light and dark themes
- Optional, local-only statistics

**Later**

- Focus sessions (Pomodoro-style work and rest cycles)
- Custom recurring reminders: drink water, check posture, anything you like
- Countdown timers and stopwatches
- Routines: a sequence of timed steps, such as a stretching set

## Platforms

| Platform | Status  |
|----------|---------|
| Windows 10/11 | Planned |
| Linux (X11 and Wayland) | Planned |
| macOS | Maybe later |

## Contributing

Ideas, feature requests, and bug reports are welcome in [Issues](../../issues). Code contributions will open once the foundation is in place.

## Disclaimer

Pacewell is a reminder tool, not a medical device. It does not give medical advice. If you have eye strain, pain, or other symptoms, see a professional.

## License

Copyright (C) 2026 ALtheHunter

Pacewell is free software, licensed under the [GNU General Public License v3.0](LICENSE).
