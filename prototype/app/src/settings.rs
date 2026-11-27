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

/// How the break screen looks: its shape, how see-through it is, how it
/// comes and goes, and an optional animated scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub style: Style,
    /// How solid the break screen's background is: 1.0 is solid, 0.0 shows
    /// only the text over what is behind. Text and buttons stay solid.
    pub opacity: f64,
    pub fade: Transition,
    /// How long a fade in or out takes.
    pub fade_ms: u64,
    pub scene: Scene,
    /// Which monitors show the scene; the others show the plain screen.
    pub scene_monitors: Monitors,
    /// Windows: blur what is behind the break screen (acrylic). Needs a
    /// see-through break screen to show.
    pub blur: bool,
}

impl Look {
    /// The window must be transparent for anything but a plain, solid screen
    /// (never on macOS, see `for_this_system`).
    pub fn transparent(&self) -> bool {
        !cfg!(target_os = "macos")
            && (self.style == Style::Window
                || self.opacity < 1.0
                || self.fade != Transition::None
                || self.blur)
    }

    /// How long the windows take to fade in, and to fade out; zero without
    /// a fade.
    pub fn fade_time(&self) -> Duration {
        match self.fade {
            Transition::None => Duration::ZERO,
            _ => Duration::from_millis(self.fade_ms),
        }
    }
}

impl Default for Look {
    /// Today's look: full screen, solid, no fade, no scene.
    fn default() -> Self {
        Self {
            style: Style::Fullscreen,
            opacity: 1.0,
            fade: Transition::None,
            fade_ms: 600,
            scene: Scene::None,
            scene_monitors: Monitors::All,
            blur: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Covers each monitor completely.
    Fullscreen,
    /// A movable, resizable window in the middle of each monitor.
    Window,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    /// The break screen appears and goes at once.
    None,
    /// It fades in and out.
    Fade,
    /// It fades in while settling from slightly larger, and out the same way.
    Zoom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    None,
    /// Soft bubbles that rise slowly behind the text.
    Bubbles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Monitors {
    All,
    /// Only the main monitor.
    Main,
}

macro_rules! names {
    ($type:ty { $($name:literal => $value:path),+ $(,)? }) => {
        impl $type {
            #[allow(dead_code)] // some names are only used in tests
            pub fn name(self) -> &'static str {
                match self {
                    $($value => $name,)+
                }
            }

            fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some($value),)+
                    _ => None,
                }
            }
        }
    };
}

names!(Style { "fullscreen" => Style::Fullscreen, "window" => Style::Window });
names!(Transition { "none" => Transition::None, "fade" => Transition::Fade, "zoom" => Transition::Zoom });
names!(Scene { "none" => Scene::None, "bubbles" => Scene::Bubbles });
names!(Monitors { "all" => Monitors::All, "main" => Monitors::Main });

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
    /// How the break screen looks.
    pub look: Look,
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
            look: Look::from_env(),
            ignore_quiet: std::env::var("MINU_IGNORE_QUIET").is_ok_and(|v| v == "1"),
            exit_after: std::env::var("MINU_EXIT_AFTER_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .map(Duration::from_secs),
            test_hidden: std::env::var("MINU_TEST_HIDDEN").is_ok_and(|v| v == "1"),
        }
    }
}

impl Look {
    fn from_env() -> Self {
        Self::from_vars(|name| std::env::var(name).ok()).for_this_system()
    }

    /// Reads the look from variables; unknown values keep the default.
    fn from_vars(var: impl Fn(&str) -> Option<String>) -> Self {
        let default = Look::default();
        Self {
            style: var("MINU_BREAK_STYLE")
                .and_then(|v| Style::from_name(&v))
                .unwrap_or(default.style),
            opacity: var("MINU_BREAK_OPACITY")
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .map_or(default.opacity, |v| v.clamp(0.0, 1.0)),
            fade: var("MINU_BREAK_FADE")
                .and_then(|v| Transition::from_name(&v))
                .unwrap_or(default.fade),
            fade_ms: var("MINU_BREAK_FADE_MS")
                .and_then(|v| v.parse::<u64>().ok())
                .map_or(default.fade_ms, |v| v.clamp(100, 3000)),
            scene: var("MINU_BREAK_SCENE")
                .and_then(|v| Scene::from_name(&v))
                .unwrap_or(default.scene),
            scene_monitors: var("MINU_BREAK_SCENE_MONITORS")
                .and_then(|v| Monitors::from_name(&v))
                .unwrap_or(default.scene_monitors),
            blur: var("MINU_BREAK_BLUR").is_some_and(|v| v == "1"),
        }
    }

    /// macOS draws transparent web pages only with Tauri's private-API
    /// option, which the Mac App Store does not allow. The prototype leaves
    /// it off, so on macOS the break screen stays solid and appears at once.
    fn for_this_system(self) -> Self {
        if cfg!(target_os = "macos") {
            Self {
                opacity: 1.0,
                fade: Transition::None,
                blur: false,
                ..self
            }
        } else {
            self
        }
    }
}

fn seconds(name: &str, default: u64) -> Duration {
    let value = std::env::var(name).ok().and_then(|v| v.parse().ok());
    Duration::from_secs(value.unwrap_or(default))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(vars: &[(&str, &str)]) -> Look {
        Look::from_vars(|name| {
            vars.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| (*v).to_string())
        })
    }

    #[test]
    fn default_look_is_todays_plain_screen() {
        let plain = look(&[]);
        assert_eq!(plain, Look::default());
        assert!(!plain.transparent());
        assert_eq!(plain.fade_time(), Duration::ZERO);
    }

    #[test]
    fn reads_the_look() {
        let fancy = look(&[
            ("MINU_BREAK_STYLE", "window"),
            ("MINU_BREAK_OPACITY", "0.6"),
            ("MINU_BREAK_FADE", "zoom"),
            ("MINU_BREAK_FADE_MS", "900"),
            ("MINU_BREAK_SCENE", "bubbles"),
            ("MINU_BREAK_SCENE_MONITORS", "main"),
        ]);
        assert_eq!(fancy.style, Style::Window);
        assert_eq!(fancy.opacity, 0.6);
        assert_eq!(fancy.fade, Transition::Zoom);
        assert_eq!(fancy.fade_time(), Duration::from_millis(900));
        assert_eq!(fancy.scene, Scene::Bubbles);
        assert_eq!(fancy.scene_monitors, Monitors::Main);
        assert!(!fancy.blur);
    }

    #[test]
    fn out_of_range_and_unknown_values_are_safe() {
        let odd = look(&[
            ("MINU_BREAK_STYLE", "huge"),
            ("MINU_BREAK_OPACITY", "7"),
            ("MINU_BREAK_FADE", "spin"),
            ("MINU_BREAK_FADE_MS", "60000"),
        ]);
        assert_eq!(odd.style, Style::Fullscreen);
        assert_eq!(odd.opacity, 1.0);
        assert_eq!(odd.fade, Transition::None);
        assert_eq!(odd.fade_ms, 3000);
        assert_eq!(look(&[("MINU_BREAK_OPACITY", "-1")]).opacity, 0.0);
        assert_eq!(look(&[("MINU_BREAK_OPACITY", "NaN")]).opacity, 1.0);
    }

    #[test]
    fn only_a_plain_solid_screen_skips_transparency() {
        let transparent = |vars: &[(&str, &str)]| look(vars).transparent();
        // macOS never uses a transparent break window (no private API).
        let expected = !cfg!(target_os = "macos");
        assert_eq!(transparent(&[("MINU_BREAK_OPACITY", "0.9")]), expected);
        assert_eq!(transparent(&[("MINU_BREAK_FADE", "fade")]), expected);
        assert_eq!(transparent(&[("MINU_BREAK_STYLE", "window")]), expected);
        assert_eq!(transparent(&[("MINU_BREAK_BLUR", "1")]), expected);
        // A scene alone draws on the solid background.
        assert!(!transparent(&[("MINU_BREAK_SCENE", "bubbles")]));
    }

    #[test]
    fn names_round_trip() {
        for style in [Style::Fullscreen, Style::Window] {
            assert_eq!(Style::from_name(style.name()), Some(style));
        }
        for fade in [Transition::None, Transition::Fade, Transition::Zoom] {
            assert_eq!(Transition::from_name(fade.name()), Some(fade));
        }
        for scene in [Scene::None, Scene::Bubbles] {
            assert_eq!(Scene::from_name(scene.name()), Some(scene));
        }
        for monitors in [Monitors::All, Monitors::Main] {
            assert_eq!(Monitors::from_name(monitors.name()), Some(monitors));
        }
    }
}
