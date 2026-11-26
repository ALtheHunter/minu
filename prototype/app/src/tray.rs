//! The tray icon and its menu.

use std::sync::mpsc::Sender;
use std::time::Duration;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Wry};

use crate::engine::Command;
use crate::i18n::Strings;
use crate::settings::Lang;

pub struct Tray {
    icon: TrayIcon,
    status: MenuItem<Wry>,
    break_now: MenuItem<Wry>,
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
                &pause_30,
                &pause_60,
                &resume,
                &PredefinedMenuItem::separator(app)?,
                &language,
                &PredefinedMenuItem::separator(app)?,
                &quit,
            ],
        )?;

        let image = app
            .default_window_icon()
            .cloned()
            .expect("the app has an icon");
        let icon = TrayIconBuilder::with_id("minu")
            .icon(image)
            .tooltip(s.get("app.name"))
            .menu(&menu)
            .show_menu_on_left_click(true)
            .on_menu_event(move |_app, event| {
                let command = match event.id().as_ref() {
                    "break_now" => Command::BreakNow,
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
            status,
            break_now,
            pause_30,
            pause_60,
            resume,
            language,
            lang_en,
            lang_fa,
            quit,
        })
    }

    /// Shows the status on the menu's first line and in the tooltip.
    pub fn set_status(&self, app_name: &str, status: &str) {
        let _ = self.status.set_text(status);
        let _ = self.icon.set_tooltip(Some(format!("{app_name}\n{status}")));
    }

    pub fn set_paused(&self, paused: bool) {
        let _ = self.resume.set_enabled(paused);
        let _ = self.pause_30.set_enabled(!paused);
        let _ = self.pause_60.set_enabled(!paused);
    }

    /// Re-labels every item after a language change.
    pub fn relabel(&self, s: &Strings) {
        let _ = self.break_now.set_text(s.get("tray.break_now"));
        let _ = self.pause_30.set_text(s.get("tray.pause_30"));
        let _ = self.pause_60.set_text(s.get("tray.pause_60"));
        let _ = self.resume.set_text(s.get("tray.resume"));
        let _ = self.quit.set_text(s.get("tray.quit"));
        let _ = self.language.set_text(s.get("tray.language"));
        let _ = self.lang_en.set_checked(s.lang() == Lang::En);
        let _ = self.lang_fa.set_checked(s.lang() == Lang::Fa);
    }
}
