//! Break windows: one per monitor, always on top. Full screen by default, or
//! a movable, resizable window in the middle of each monitor.
//!
//! Each window starts hidden. The page calls `break_ready` once its content
//! is in place, and only then does the engine show the window. The countdown
//! starts when every window is on screen (and has faded in, with a fade), so
//! a slow start never shortens the break.
//!
//! A plain, solid, full-screen break uses an opaque window: the cheapest
//! case. A see-through screen, a fade, a window style, or blur needs a
//! transparent window; the page then draws its own background.
//!
//! Focus: a full-screen break gives the keyboard focus to the main
//! monitor's window only (for Esc). Window-style breaks never take the focus:
//! typing goes on where it was, and a click on the break focuses it. Windows
//! the user moved or resized open at the same place next time.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tauri::window::{Color, Effect, EffectsBuilder};
use tauri::{
    AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};

use crate::log;
use crate::settings::{Lang, Look, Monitors, Scene, Style};

/// Matches the page background in break.css, so nothing flashes white.
const BACKGROUND: Color = Color(14, 30, 37, 255);
/// Window style: this share of the monitor's work area...
const WINDOW_SHARE: (f64, f64) = (0.5, 0.7);
/// ...but at least and at most this large, in logical pixels.
const WINDOW_MIN: (f64, f64) = (520.0, 600.0);
const WINDOW_MAX: (f64, f64) = (900.0, 760.0);
/// The smallest size a user may resize the window to.
const WINDOW_SMALLEST: (f64, f64) = (420.0, 480.0);

/// Each set of break windows gets new labels, so a new break can open while
/// the last one's windows are still fading out.
static GENERATION: AtomicU32 = AtomicU32::new(0);

pub struct Spec {
    pub total_secs: u64,
    pub lang: Lang,
    pub look: Look,
}

/// A window's place on the screen, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub position: PhysicalPosition<i32>,
    pub size: PhysicalSize<u32>,
}

/// Window style: where the user left each break window, by monitor, so the
/// next break opens there. The prototype keeps it until it quits; the real
/// app will save it in the settings file.
#[derive(Debug, Default)]
pub struct Places {
    by_monitor: HashMap<String, Place>,
    /// The monitor of each open window-style break window.
    windows: HashMap<String, String>,
}

impl Places {
    /// The saved place for a monitor, if it is still on one of `screens`.
    fn saved(&self, monitor: &str, screens: &[Place]) -> Option<Place> {
        self.by_monitor
            .get(monitor)
            .copied()
            .filter(|place| on_screen(place, screens))
    }

    /// Reads where the open windows are now, before they close.
    fn remember(&mut self, app: &AppHandle, labels: &[String]) {
        for label in labels {
            let Some(monitor) = self.windows.remove(label) else {
                continue;
            };
            let Some(window) = app.get_webview_window(label) else {
                continue;
            };
            if let (Ok(position), Ok(size)) = (window.outer_position(), window.outer_size()) {
                self.by_monitor.insert(monitor, Place { position, size });
            }
        }
    }
}

/// Whether the middle of a place lies on one of the screens.
fn on_screen(place: &Place, screens: &[Place]) -> bool {
    let x = i64::from(place.position.x) + i64::from(place.size.width) / 2;
    let y = i64::from(place.position.y) + i64::from(place.size.height) / 2;
    screens.iter().any(|screen| {
        let (left, top) = (i64::from(screen.position.x), i64::from(screen.position.y));
        x >= left
            && y >= top
            && x < left + i64::from(screen.size.width)
            && y < top + i64::from(screen.size.height)
    })
}

/// A name for a monitor that stays the same between breaks.
fn monitor_key(monitor: &Monitor) -> String {
    match monitor.name() {
        Some(name) => name.clone(),
        None => format!(
            "{}x{}@{},{}",
            monitor.size().width,
            monitor.size().height,
            monitor.position().x,
            monitor.position().y
        ),
    }
}

/// Opens the break windows and returns their labels, primary monitor first.
pub fn open(app: &AppHandle, spec: &Spec, places: &mut Places) -> Vec<String> {
    let mut monitors = app.available_monitors().unwrap_or_default();
    let primary = app.primary_monitor().ok().flatten();
    if monitors.is_empty() {
        monitors.extend(primary.clone());
    }
    // The primary monitor comes first: its window gets the keyboard focus.
    if let Some(p) = &primary {
        monitors.sort_by_key(|m| !(m.position() == p.position() && m.size() == p.size()));
    }

    let look = &spec.look;
    let window_style = look.style == Style::Window;
    let screens: Vec<Place> = monitors
        .iter()
        .map(|m| Place {
            position: *m.position(),
            size: *m.size(),
        })
        .collect();
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed);
    let mut labels = Vec::with_capacity(monitors.len());
    for (index, monitor) in monitors.iter().enumerate() {
        let label = format!("break-{generation}-{index}");
        let scale = monitor.scale_factor();
        let key = monitor_key(monitor);
        let saved = if window_style {
            places.saved(&key, &screens)
        } else {
            None
        };
        let (position, size) = match saved {
            Some(place) => (place.position, place.size),
            None => bounds(monitor, look.style),
        };
        // No window takes the focus while it loads hidden: the web page
        // would take the keyboard from the app you are typing in. Only the
        // main monitor's full-screen window may get the focus, when shown.
        let focusable = index == 0 && !window_style;
        // The scene may show on the main monitor only, to save power.
        let scene = if index == 0 || look.scene_monitors == Monitors::All {
            look.scene
        } else {
            Scene::None
        };
        let config = format!(
            "window.__MINU_BREAK__ = {{ total: {}, lang: \"{}\", primary: {}, style: \"{}\", \
             transparent: {}, opacity: {}, fade: \"{}\", fadeMs: {}, scene: \"{}\", blur: {} }};",
            spec.total_secs,
            spec.lang.code(),
            index == 0,
            look.style.name(),
            look.transparent(),
            look.opacity,
            look.fade.name(),
            look.fade_ms,
            scene.name(),
            look.blur,
        );
        let mut builder =
            WebviewWindowBuilder::new(app, &label, WebviewUrl::App("break.html".into()))
                .title("Minu")
                .initialization_script(&config)
                .visible(false)
                .decorations(false)
                .resizable(window_style)
                .skip_taskbar(true)
                .always_on_top(true)
                .shadow(false)
                .focused(false)
                .focusable(focusable)
                .position(f64::from(position.x) / scale, f64::from(position.y) / scale)
                .inner_size(
                    f64::from(size.width) / scale,
                    f64::from(size.height) / scale,
                );
        if window_style {
            builder = builder.min_inner_size(WINDOW_SMALLEST.0, WINDOW_SMALLEST.1);
        }
        builder = if look.transparent() {
            builder.transparent(true)
        } else {
            builder.background_color(BACKGROUND)
        };
        if look.blur {
            builder = builder.effects(EffectsBuilder::new().effect(Effect::Acrylic).build());
        }
        match builder.build() {
            Ok(window) => {
                // Logical sizes are ambiguous when monitors use different
                // scale factors, so also set the exact physical bounds.
                let _ = window.set_position(position);
                let _ = window.set_size(size);
                if let (Ok(p), Ok(s)) = (window.outer_position(), window.outer_size()) {
                    let m = (monitor.size(), monitor.position());
                    let place = if saved.is_some() { "saved" } else { "default" };
                    log::write(format!(
                        "{label} monitor={}x{}@{},{} scale={scale} window={}x{}@{},{} place={place}",
                        m.0.width, m.0.height, m.1.x, m.1.y, s.width, s.height, p.x, p.y
                    ));
                }
                if window_style {
                    places.windows.insert(label.clone(), key);
                }
                labels.push(label);
            }
            Err(error) => log::write(format!("{label} failed: {error}")),
        }
    }
    labels
}

/// Where a break window goes on a monitor, in physical pixels: the whole
/// monitor, or a window in the middle of its work area (without the taskbar).
fn bounds(monitor: &Monitor, style: Style) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    match style {
        Style::Fullscreen => (*monitor.position(), *monitor.size()),
        Style::Window => {
            let area = monitor.work_area();
            centered(area.position, area.size, monitor.scale_factor())
        }
    }
}

/// A window in the middle of a work area, sized as a share of it.
fn centered(
    area_position: PhysicalPosition<i32>,
    area_size: PhysicalSize<u32>,
    scale: f64,
) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    let (area_w, area_h) = (f64::from(area_size.width), f64::from(area_size.height));
    let fit = |share: f64, min: f64, max: f64, available: f64| {
        (available * share)
            .clamp(min * scale, max * scale)
            .min(available)
            .round()
    };
    let width = fit(WINDOW_SHARE.0, WINDOW_MIN.0, WINDOW_MAX.0, area_w);
    let height = fit(WINDOW_SHARE.1, WINDOW_MIN.1, WINDOW_MAX.1, area_h);
    let x = area_position.x + ((area_w - width) / 2.0).round() as i32;
    let y = area_position.y + ((area_h - height) / 2.0).round() as i32;
    (
        PhysicalPosition::new(x, y),
        PhysicalSize::new(width as u32, height as u32),
    )
}

/// Shows a break window. A full-screen break on the main monitor gets the
/// keyboard focus. A window-style break does not, but once on screen it
/// may: a click then focuses it, so Esc works. The page then fades in (with
/// a fade) and starts its scene.
pub fn show(app: &AppHandle, label: &str, primary: bool, style: Style) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.show();
        match style {
            Style::Fullscreen if primary => {
                let _ = window.set_focus();
            }
            Style::Fullscreen => {}
            Style::Window => {
                let _ = window.set_focusable(true);
            }
        }
        let _ = window.eval("window.minuShow?.()");
    }
}

/// Gives a break window the keyboard focus (and its page, for Esc).
pub fn focus(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.set_focus();
    }
}

/// Starts the countdown on a break window: the break ends at `end_epoch_ms`
/// (Unix time in milliseconds).
pub fn start_countdown(app: &AppHandle, label: &str, end_epoch_ms: u128) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.eval(format!("window.minuStartCountdown?.({end_epoch_ms})"));
    }
}

/// Closes break windows, and remembers where window-style ones were. With a
/// fade, they fade out first; clicks already pass through them while they
/// fade, so work can go on at once.
pub fn close(app: &AppHandle, labels: &[String], fade_out: Duration, places: &mut Places) {
    places.remember(app, labels);
    if fade_out.is_zero() {
        destroy(app, labels);
        return;
    }
    for label in labels {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.set_ignore_cursor_events(true);
            let _ = window.eval("window.minuHide?.()");
        }
    }
    let (later_app, later_labels) = (app.clone(), labels.to_vec());
    let spawned = std::thread::Builder::new()
        .name("minu-fade-out".into())
        .spawn(move || {
            std::thread::sleep(fade_out + Duration::from_millis(50));
            destroy(&later_app, &later_labels);
        });
    if let Err(error) = spawned {
        log::write(format!("fade-out thread failed: {error}"));
        destroy(app, labels);
    }
}

fn destroy(app: &AppHandle, labels: &[String]) {
    for label in labels {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_style_is_centered_in_the_work_area() {
        // A 2560 x 1392 work area (a taskbar below) at 125% scaling.
        let (position, size) = centered(
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(2560, 1392),
            1.25,
        );
        assert_eq!(size, PhysicalSize::new(1125, 950)); // the largest size
        assert_eq!(position, PhysicalPosition::new(718, 221));

        // A portrait monitor above the others, at 150%.
        let (position, size) = centered(
            PhysicalPosition::new(3200, -1000),
            PhysicalSize::new(1440, 2512),
            1.5,
        );
        assert_eq!(size, PhysicalSize::new(780, 1140));
        assert_eq!(position, PhysicalPosition::new(3530, -314));
    }

    fn place(x: i32, y: i32, width: u32, height: u32) -> Place {
        Place {
            position: PhysicalPosition::new(x, y),
            size: PhysicalSize::new(width, height),
        }
    }

    #[test]
    fn a_saved_place_must_still_be_on_a_screen() {
        let screens = [place(0, 0, 2560, 1440), place(2560, -535, 1440, 2560)];
        let mut places = Places::default();
        let saved = [
            ("main", place(900, 300, 1200, 900)),
            // Dragged mostly onto the portrait monitor: still fine.
            ("portrait", place(2400, 100, 800, 900)),
            // Its monitor was unplugged or moved: off every screen.
            ("gone", place(5000, 300, 800, 900)),
        ];
        for (monitor, at) in saved {
            places.by_monitor.insert(monitor.into(), at);
        }
        assert_eq!(
            places.saved("main", &screens),
            Some(place(900, 300, 1200, 900))
        );
        assert!(places.saved("portrait", &screens).is_some());
        assert_eq!(places.saved("gone", &screens), None);
        assert_eq!(places.saved("unknown", &screens), None);
    }

    #[test]
    fn window_style_never_exceeds_a_small_screen() {
        let (position, size) = centered(
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(800, 560),
            1.0,
        );
        assert_eq!(size, PhysicalSize::new(520, 560));
        assert_eq!(position, PhysicalPosition::new(140, 0));
    }
}
