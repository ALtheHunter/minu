//! Break windows: one borderless, always-on-top window per monitor.
//!
//! Each window starts hidden. The page calls `break_ready` once its content
//! is in place, and only then does the engine show the window. The countdown
//! starts when every window is on screen, so a slow start never shortens the
//! break.

use tauri::window::Color;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use crate::log;
use crate::settings::Lang;

/// Matches the page background in break.css, so nothing flashes white.
const BACKGROUND: Color = Color(14, 30, 37, 255);

pub struct Spec {
    pub total_secs: u64,
    pub lang: Lang,
}

/// Opens the break windows and returns their labels, primary monitor first.
pub fn open(app: &AppHandle, spec: &Spec) -> Vec<String> {
    let mut monitors = app.available_monitors().unwrap_or_default();
    let primary = app.primary_monitor().ok().flatten();
    if monitors.is_empty() {
        monitors.extend(primary.clone());
    }
    // The primary monitor comes first: its window gets the keyboard focus.
    if let Some(p) = &primary {
        monitors.sort_by_key(|m| !(m.position() == p.position() && m.size() == p.size()));
    }

    let mut labels = Vec::with_capacity(monitors.len());
    for (index, monitor) in monitors.iter().enumerate() {
        let label = format!("break-{index}");
        let position = *monitor.position();
        let size = *monitor.size();
        let scale = monitor.scale_factor();
        let config = format!(
            "window.__MINU_BREAK__ = {{ total: {}, lang: \"{}\", primary: {} }};",
            spec.total_secs,
            spec.lang.code(),
            index == 0
        );
        let built = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("break.html".into()))
            .title("Minu")
            .initialization_script(&config)
            .visible(false)
            .decorations(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .shadow(false)
            .focused(index == 0)
            .background_color(BACKGROUND)
            .position(f64::from(position.x) / scale, f64::from(position.y) / scale)
            .inner_size(
                f64::from(size.width) / scale,
                f64::from(size.height) / scale,
            )
            .build();
        match built {
            Ok(window) => {
                // Logical sizes are ambiguous when monitors use different
                // scale factors, so also set the exact physical bounds.
                let _ = window.set_position(PhysicalPosition::new(position.x, position.y));
                let _ = window.set_size(PhysicalSize::new(size.width, size.height));
                if let (Ok(p), Ok(s)) = (window.outer_position(), window.outer_size()) {
                    log::write(format!(
                        "{label} monitor={}x{}@{},{} scale={scale} window={}x{}@{},{}",
                        size.width,
                        size.height,
                        position.x,
                        position.y,
                        s.width,
                        s.height,
                        p.x,
                        p.y
                    ));
                }
                labels.push(label);
            }
            Err(error) => log::write(format!("{label} failed: {error}")),
        }
    }
    labels
}

/// Shows a break window; the first one also gets the keyboard focus.
pub fn show(app: &AppHandle, label: &str, focus: bool) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.show();
        if focus {
            let _ = window.set_focus();
        }
    }
}

/// Starts the countdown on a break window: the break ends at `end_epoch_ms`
/// (Unix time in milliseconds).
pub fn start_countdown(app: &AppHandle, label: &str, end_epoch_ms: u128) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.eval(format!("window.minuStartCountdown?.({end_epoch_ms})"));
    }
}

pub fn close(app: &AppHandle, labels: &[String]) {
    for label in labels {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.destroy();
        }
    }
}
