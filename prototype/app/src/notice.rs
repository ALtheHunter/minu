//! The small notice a few seconds before a break: "Break in 10 s".
//!
//! It sits in a corner of the main screen, is partly see-through, never takes
//! the keyboard focus, and lets clicks pass through to the window below, so
//! typing and clicking go on undisturbed.

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use crate::log;
use crate::settings::{Corner, Lang};

const LABEL: &str = "notice";
/// Size and distance from the screen edges, in logical pixels.
const WIDTH: f64 = 260.0;
const HEIGHT: f64 = 52.0;
const MARGIN: f64 = 16.0;

pub struct Spec {
    /// When the break starts, as Unix time in milliseconds.
    pub end_epoch_ms: u128,
    pub total_secs: u64,
    pub lang: Lang,
    pub corner: Corner,
    pub opacity: f64,
}

/// Shows the notice and returns its window label.
pub fn open(app: &AppHandle, spec: &Spec) -> Option<String> {
    let monitor = match app.primary_monitor() {
        Ok(Some(monitor)) => monitor,
        _ => app.available_monitors().ok()?.into_iter().next()?,
    };
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let width = (WIDTH * scale).round() as i32;
    let height = (HEIGHT * scale).round() as i32;
    let margin = (MARGIN * scale).round() as i32;
    let (left, top) = (area.position.x, area.position.y);
    let (right, bottom) = (left + area.size.width as i32, top + area.size.height as i32);
    let x = match spec.corner {
        Corner::TopLeft | Corner::BottomLeft => left + margin,
        Corner::TopRight | Corner::BottomRight => right - width - margin,
    };
    let y = match spec.corner {
        Corner::TopLeft | Corner::TopRight => top + margin,
        Corner::BottomLeft | Corner::BottomRight => bottom - height - margin,
    };

    let config = format!(
        "window.__MINU_NOTICE__ = {{ endAt: {}, total: {}, lang: \"{}\", opacity: {} }};",
        spec.end_epoch_ms,
        spec.total_secs,
        spec.lang.code(),
        spec.opacity
    );
    // Visible from the start, but not focused: Windows then shows it without
    // activating it. It stays invisible until the page draws, because the
    // window is transparent.
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("notice.html".into()))
        .title("Minu")
        .initialization_script(&config)
        .transparent(true)
        .visible(true)
        .focused(false)
        .focusable(false)
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .shadow(false)
        .position(f64::from(x) / scale, f64::from(y) / scale)
        .inner_size(WIDTH, HEIGHT)
        .build();
    match built {
        Ok(window) => {
            let _ = window.set_position(PhysicalPosition::new(x, y));
            let _ = window.set_size(PhysicalSize::new(width as u32, height as u32));
            let _ = window.set_ignore_cursor_events(true);
            Some(LABEL.to_string())
        }
        Err(error) => {
            log::write(format!("notice failed: {error}"));
            None
        }
    }
}

pub fn close(app: &AppHandle, label: Option<&str>) {
    if let Some(window) = label.and_then(|label| app.get_webview_window(label)) {
        let _ = window.destroy();
    }
}
