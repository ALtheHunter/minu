//! Minu tech stack prototype (Tauri 2).
//!
//! A tray icon, a simple break timer, break windows on every monitor, idle
//! detection, and quiet-time signals. This is not the real app: it exists to
//! measure the stack (memory, CPU, startup time, size) and to find problems
//! early. See ../README.md.

// Release builds have no console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod badge;
mod engine;
mod i18n;
mod log;
mod notice;
mod overlay;
mod settings;
mod tray;

use std::sync::mpsc::{self, Sender};
use std::time::Instant;

use tauri::RunEvent;

use crate::engine::Command;

/// Lets the break windows send commands to the engine thread.
struct EngineChannel(Sender<Command>);

/// The break page has painted; the engine may show its window. `info`
/// tells the log what the page chose, for example whether the system asks
/// for reduced motion.
#[tauri::command]
fn break_ready(
    window: tauri::WebviewWindow,
    engine: tauri::State<'_, EngineChannel>,
    info: Option<String>,
) {
    if let Some(info) = info {
        log::write(format!("{} page {info}", window.label()));
    }
    let _ = engine
        .0
        .send(Command::WindowReady(window.label().to_string()));
}

/// Window style: the user pressed the mouse on the break window's background
/// and may now drag it.
#[tauri::command]
fn drag_break_window(window: tauri::WebviewWindow) {
    let _ = window.start_dragging();
}

#[tauri::command]
fn skip_break(engine: tauri::State<'_, EngineChannel>) {
    let _ = engine.0.send(Command::Skip);
}

#[tauri::command]
fn postpone_break(engine: tauri::State<'_, EngineChannel>) {
    let _ = engine.0.send(Command::Postpone);
}

fn main() {
    let started = Instant::now();
    let log_path = log::init();
    let settings = settings::Settings::from_env();
    log::write(format!(
        "start version={} log={} {settings:?}",
        env!("CARGO_PKG_VERSION"),
        log_path.display()
    ));

    let (sender, receiver) = mpsc::channel();
    let tray_sender = sender.clone();

    let app = tauri::Builder::default()
        .manage(EngineChannel(sender))
        .invoke_handler(tauri::generate_handler![
            break_ready,
            drag_break_window,
            skip_break,
            postpone_break
        ])
        .setup(move |app| {
            let strings = i18n::Strings::load(settings.lang);
            // Some desktops have no tray (GNOME without the AppIndicator
            // extension, or a CI machine). The timer must still work there.
            let tray = match tray::Tray::create(app.handle(), &strings, tray_sender) {
                Ok(tray) => Some(tray),
                Err(error) => {
                    log::write(format!("tray unavailable: {error}"));
                    None
                }
            };
            log::write(format!(
                "tray-ready startup_ms={}",
                started.elapsed().as_millis()
            ));
            engine::spawn(app.handle().clone(), receiver, settings, strings, tray);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build the app");

    app.run(|_app, event| {
        // The app lives in the tray: closing the last break window must not
        // quit it. An explicit exit (from "Quit") has an exit code and passes.
        if let RunEvent::ExitRequested {
            api, code: None, ..
        } = event
        {
            api.prevent_exit();
        }
    });
}
