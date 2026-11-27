//! Prototype settings, read from environment variables so that test scripts
//! can shorten the timers. The real app will use a versioned settings file
//! with layers (defaults, admin policy, user).

use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Fa,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Fa => "fa",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Lang::En),
            "fa" => Some(Lang::Fa),
            _ => None,
        }
    }
}

/// Which corner of the main screen the notice before a break appears in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
}

impl Corner {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "top-right" => Some(Corner::TopRight),
            "top-left" => Some(Corner::TopLeft),
            "bottom-right" => Some(Corner::BottomRight),
            "bottom-left" => Some(Corner::BottomLeft),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub lang: Lang,
    /// Work time between two breaks.
    pub work: Duration,
    /// Length of a break.
    pub break_len: Duration,
    /// "Postpone" moves the break this far.
    pub postpone: Duration,
    /// Idle this long: stop counting work time.
    pub idle_pause: Duration,
    /// Idle this long: it counts as a break.
    pub idle_reset: Duration,
    /// A small notice appears this long before a break (zero: no notice).
    pub notice: Duration,
    pub notice_corner: Corner,
    /// How see-through the notice is: 1.0 is solid.
    pub notice_opacity: f64,
    /// After a call or full-screen app ends, a due break waits this long.
    pub after_quiet: Duration,
    /// Show the time to the next break on the tray icon.
    pub tray_counter: bool,
    /// For measurements: break even when a quiet-time signal says wait.
    pub ignore_quiet: bool,
    /// For measurements: quit cleanly after this long.
    pub exit_after: Option<Duration>,
    /// For leak tests: create and close break windows, but never show them.
    pub test_hidden: bool,
}

impl Settings {
    pub fn from_env() -> Self {
        Self {
            lang: std::env::var("MINU_LANG")
                .ok()
                .and_then(|code| Lang::from_code(&code))
                .unwrap_or(Lang::En),
            work: seconds("MINU_WORK_SECS", 20 * 60),
            break_len: seconds("MINU_BREAK_SECS", 20),
            postpone: seconds("MINU_POSTPONE_SECS", 5 * 60),
            idle_pause: seconds("MINU_IDLE_PAUSE_SECS", 60),
            idle_reset: seconds("MINU_IDLE_RESET_SECS", 5 * 60),
            notice: seconds("MINU_NOTICE_SECS", 10),
            notice_corner: std::env::var("MINU_NOTICE_CORNER")
                .ok()
                .and_then(|name| Corner::from_name(&name))
                .unwrap_or(Corner::TopRight),
            notice_opacity: std::env::var("MINU_NOTICE_OPACITY")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .map_or(0.88, |v| v.clamp(0.2, 1.0)),
            after_quiet: seconds("MINU_AFTER_QUIET_SECS", 60),
            tray_counter: std::env::var("MINU_TRAY_COUNTER").map_or(true, |v| v != "0"),
            ignore_quiet: std::env::var("MINU_IGNORE_QUIET").is_ok_and(|v| v == "1"),
            exit_after: std::env::var("MINU_EXIT_AFTER_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .map(Duration::from_secs),
            test_hidden: std::env::var("MINU_TEST_HIDDEN").is_ok_and(|v| v == "1"),
        }
    }
}

fn seconds(name: &str, default: u64) -> Duration {
    let value = std::env::var(name).ok().and_then(|v| v.parse().ok());
    Duration::from_secs(value.unwrap_or(default))
}
