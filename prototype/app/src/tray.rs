//! The tray icon and its menu.

use std::sync::mpsc::Sender;
use std::time::Duration;

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Wry};

use crate::badge::{self, Badge};
use crate::engine::Command;
use crate::i18n::Strings;
use crate::settings::Lang;

/// What the tray shows. The engine sends a new one every second; the tray
/// only touches the system for the parts that changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// The menu's first line and the tooltip, for example "Next break in 4:32".
    pub status: String,
    pub badge: Badge,
    pub paused: bool,
    /// Apps a due break is waiting for (microphone or camera), if any.
    pub waiting_for: Vec<String>,
}

pub struct Tray {
    icon: TrayIcon,
    /// The app's own icon, shown when there is no badge.
    app_icon: Image<'static>,
    /// Badge size in pixels: the tray's icon size, so nothing gets scaled.
    badge_size: u32,
    app_name: String,
    shown: Option<View>,
    status: MenuItem<Wry>,
    break_now: MenuItem<Wry>,
    stop_waiting: MenuItem<Wry>,
    pause_30: MenuItem<Wry>,
    pause_60: MenuItem<Wry>,
    resume: MenuItem<Wry>,
    language: Submenu<Wry>,
    lang_en: CheckMenuItem<Wry>,
    lang_fa: CheckMenuItem<Wry>,
    quit: MenuItem<Wry>,
}

impl Tray {
    pub fn create(app: &AppHandle, s: &Strings, engine: Sender<Command>) -> tauri::Result<Self> {
        let item = |id: &str, key: &str, enabled: bool| {
            MenuItem::with_id(app, id, s.get(key), enabled, None::<&str>)
        };
        let status = item("status", "tray.starting", false)?;
        let break_now = item("break_now", "tray.break_now", true)?;
        let stop_waiting = item("stop_waiting", "tray.stop_waiting_none", false)?;
        let pause_30 = item("pause_30", "tray.pause_30", true)?;
        let pause_60 = item("pause_60", "tray.pause_60", true)?;
        let resume = item("resume", "tray.resume", false)?;
        let quit = item("quit", "tray.quit", true)?;
        // Each language name is written in its own language.
        let lang_en = CheckMenuItem::with_id(
            app,
            "lang_en",
            "English",
            true,
            s.lang() == Lang::En,
            None::<&str>,
        )?;
        let lang_fa = CheckMenuItem::with_id(
            app,
            "lang_fa",
            "فارسی",
            true,
            s.lang() == Lang::Fa,
            None::<&str>,
        )?;
        let language =
            Submenu::with_items(app, s.get("tray.language"), true, &[&lang_en, &lang_fa])?;
        let menu = Menu::with_items(
            app,
            &[
                &status,
                &PredefinedMenuItem::separator(app)?,
                &break_now,
                &stop_waiting,
                &pause_30,
                &pause_60,
                &resume,
                &PredefinedMenuItem::separator(app)?,
                &language,
                &PredefinedMenuItem::separator(app)?,
                &quit,
            ],
        )?;

        let app_icon = app
            .default_window_icon()
            .cloned()
            .expect("the app has an icon")
            .to_owned();
        let app_name = s.get("app.name");
        let icon = TrayIconBuilder::with_id("minu")
            .icon(app_icon.clone())
            .tooltip(&app_name)
            .menu(&menu)
            .show_menu_on_left_click(true)
            .on_menu_event(move |_app, event| {
                let command = match event.id().as_ref() {
                    "break_now" => Command::BreakNow,
                    "stop_waiting" => Command::StopWaiting,
                    "pause_30" => Command::Pause(Duration::from_secs(30 * 60)),
                    "pause_60" => Command::Pause(Duration::from_secs(60 * 60)),
                    "resume" => Command::Resume,
                    "lang_en" => Command::SetLang(Lang::En),
                    "lang_fa" => Command::SetLang(Lang::Fa),
                    "quit" => Command::Quit,
                    _ => return,
                };
                let _ = engine.send(command);
            })
            .build(app)?;

        Ok(Self {
            icon,
            app_icon,
            badge_size: badge_size(app),
            app_name,
            shown: None,
            status,
            break_now,
            stop_waiting,
            pause_30,
            pause_60,
            resume,
            language,
            lang_en,
            lang_fa,
            quit,
        })
    }

    /// Shows `view`, changing only what differs from the last one.
    pub fn show(&mut self, view: View, s: &Strings) {
        let last = self.shown.take();
        if last.as_ref().is_none_or(|old| old.status != view.status) {
            let _ = self.status.set_text(&view.status);
            // Windows cuts tooltips at 127 characters.
            let tooltip: String = format!("{}\n{}", self.app_name, view.status)
                .chars()
                .take(120)
                .collect();
            let _ = self.icon.set_tooltip(Some(tooltip));
        }
        if last.as_ref().is_none_or(|old| old.badge != view.badge) {
            let image = match badge::render(view.badge, self.badge_size) {
                Some(pixels) => Image::new_owned(pixels, self.badge_size, self.badge_size),
                None => self.app_icon.clone(),
            };
            let _ = self.icon.set_icon(Some(image));
        }
        if last.as_ref().is_none_or(|old| old.paused != view.paused) {
            let _ = self.resume.set_enabled(view.paused);
            let _ = self.pause_30.set_enabled(!view.paused);
            let _ = self.pause_60.set_enabled(!view.paused);
        }
        if last
            .as_ref()
            .is_none_or(|old| old.waiting_for != view.waiting_for)
        {
            let text = if view.waiting_for.is_empty() {
                s.get("tray.stop_waiting_none")
            } else {
                s.fill(
                    "tray.stop_waiting",
                    &[("apps", view.waiting_for.join(", "))],
                )
            };
            let _ = self.stop_waiting.set_text(text);
            let _ = self.stop_waiting.set_enabled(!view.waiting_for.is_empty());
        }
        self.shown = Some(view);
    }

    /// Re-labels every item after a language change.
    pub fn relabel(&mut self, s: &Strings) {
        self.app_name = s.get("app.name");
        let _ = self.break_now.set_text(s.get("tray.break_now"));
        let _ = self.pause_30.set_text(s.get("tray.pause_30"));
        let _ = self.pause_60.set_text(s.get("tray.pause_60"));
        let _ = self.resume.set_text(s.get("tray.resume"));
        let _ = self.quit.set_text(s.get("tray.quit"));
        let _ = self.language.set_text(s.get("tray.language"));
        let _ = self.lang_en.set_checked(s.lang() == Lang::En);
        let _ = self.lang_fa.set_checked(s.lang() == Lang::Fa);
        // Everything else is redrawn with the next view.
        self.shown = None;
    }
}

/// The tray icon's size in pixels.
fn badge_size(app: &AppHandle) -> u32 {
    if cfg!(windows) {
        // 16 pixels at 100% scaling, on the main screen's taskbar.
        let scale = app
            .primary_monitor()
            .ok()
            .flatten()
            .map_or(1.0, |monitor| monitor.scale_factor());
        (16.0 * scale).round().clamp(16.0, 64.0) as u32
    } else if cfg!(target_os = "macos") {
        36 // the menu bar draws icons 18 points tall, 36 pixels on Retina
    } else {
        24
    }
}
