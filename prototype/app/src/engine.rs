//! The break timer. It runs on its own thread; the tray menu and the break
//! windows send it commands through a channel.
//!
//! Every 2 seconds it reads the idle time and decides:
//! - idle for `idle_reset` or more: the user was away, which counts as a break;
//! - idle for `idle_pause` or more: the user is away, so work time stops;
//! - otherwise work time grows. When it reaches `work`, a break starts,
//!   unless a quiet-time signal (microphone, camera, full screen) says wait.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

use minu_platform::idle::IdleMonitor;
use minu_platform::signals::{self, Fullscreen, QuietSignals};
use tauri::AppHandle;

use crate::i18n::Strings;
use crate::log;
use crate::overlay;
use crate::settings::{Lang, Settings};
use crate::tray::Tray;

const TICK: Duration = Duration::from_secs(2);
/// A tick this much later than planned means the computer was asleep.
const SLEEP_GAP: Duration = Duration::from_secs(30);
/// The shortest idle time we care about (event-based idle backends need it).
const IDLE_THRESHOLD: Duration = Duration::from_secs(5);
/// Show break windows after this long even if their page never reported ready.
const READY_TIMEOUT: Duration = Duration::from_secs(3);

pub enum Command {
    BreakNow,
    Skip,
    Postpone,
    Pause(Duration),
    Resume,
    SetLang(Lang),
    WindowReady(String),
    Quit,
}

enum Phase {
    Working,
    Paused { until: Instant },
    Break(BreakRun),
}

struct BreakRun {
    started: Instant,
    ends: Instant,
    /// Window labels, primary monitor first.
    windows: Vec<String>,
    /// Windows already shown.
    shown: Vec<String>,
}

struct Engine {
    app: AppHandle,
    settings: Settings,
    strings: Strings,
    tray: Option<Tray>,
    idle: Option<IdleMonitor>,
    phase: Phase,
    /// Active work time since the last break.
    worked: Duration,
    /// Work time until the next break: the work interval, or the postpone
    /// time after "In 5 minutes".
    due: Duration,
    away: bool,
    /// Why a due break is waiting (in the user's language), if it is.
    waiting_for: Option<String>,
    started: Instant,
    last_tick: Instant,
    last_wall: SystemTime,
    shown_status: String,
    breaks: u32,
}

pub fn spawn(
    app: AppHandle,
    commands: Receiver<Command>,
    settings: Settings,
    strings: Strings,
    tray: Option<Tray>,
) {
    std::thread::Builder::new()
        .name("minu-engine".into())
        .spawn(move || {
            let idle = match IdleMonitor::new(IDLE_THRESHOLD) {
                Ok(monitor) => {
                    log::write(format!(
                        "idle backend={} {}",
                        monitor.backend().name(),
                        monitor.details()
                    ));
                    Some(monitor)
                }
                Err(error) => {
                    log::write(format!("idle detection unavailable: {error}"));
                    None
                }
            };
            let due = settings.work;
            let mut engine = Engine {
                app,
                settings,
                strings,
                tray,
                idle,
                phase: Phase::Working,
                worked: Duration::ZERO,
                due,
                away: false,
                waiting_for: None,
                started: Instant::now(),
                last_tick: Instant::now(),
                last_wall: SystemTime::now(),
                shown_status: String::new(),
                breaks: 0,
            };
            engine.show_status();
            engine.run(commands);
        })
        .expect("cannot start the engine thread");
}

impl Engine {
    fn run(&mut self, commands: Receiver<Command>) {
        loop {
            match commands.recv_timeout(self.next_wake()) {
                Ok(Command::Quit) => return self.quit(),
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if self
                .settings
                .exit_after
                .is_some_and(|after| self.started.elapsed() >= after)
            {
                return self.quit();
            }
            self.tick();
        }
    }

    fn next_wake(&self) -> Duration {
        match &self.phase {
            Phase::Break(run) => run.ends.saturating_duration_since(Instant::now()).min(TICK),
            _ => TICK,
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::BreakNow => {
                if !matches!(self.phase, Phase::Break(_)) {
                    self.start_break("manual");
                }
            }
            Command::Skip => self.end_break("skipped"),
            Command::Postpone => {
                if matches!(self.phase, Phase::Break(_)) {
                    self.end_break("postponed");
                    self.restart_timer(self.settings.postpone);
                }
            }
            Command::Pause(length) => {
                self.end_break("paused");
                self.waiting_for = None;
                self.phase = Phase::Paused {
                    until: Instant::now() + length,
                };
                log::write(format!("pause minutes={}", length.as_secs() / 60));
            }
            Command::Resume => {
                if matches!(self.phase, Phase::Paused { .. }) {
                    self.phase = Phase::Working;
                    log::write("resume");
                }
            }
            Command::SetLang(lang) => {
                self.settings.lang = lang;
                self.strings = Strings::load(lang);
                if let Some(tray) = &self.tray {
                    tray.relabel(&self.strings);
                }
                self.waiting_for = None;
                self.shown_status.clear();
                log::write(format!("language={}", lang.code()));
            }
            Command::WindowReady(label) => self.window_ready(label),
            Command::Quit => {}
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let wall = SystemTime::now();
        let elapsed = now.duration_since(self.last_tick);
        let wall_elapsed = wall.duration_since(self.last_wall).unwrap_or_default();
        self.last_tick = now;
        self.last_wall = wall;
        // After sleep or hibernation, at least one of the two clocks jumps.
        let slept = elapsed.max(wall_elapsed) > TICK + SLEEP_GAP;

        match &self.phase {
            Phase::Break(run) if now >= run.ends => self.end_break("completed"),
            Phase::Break(run)
                if run.started.elapsed() > READY_TIMEOUT && run.shown.len() < run.windows.len() =>
            {
                self.show_late_windows()
            }
            Phase::Break(_) => {}
            Phase::Paused { until } if now >= *until => {
                self.phase = Phase::Working;
                log::write("pause over");
            }
            Phase::Paused { .. } => {}
            Phase::Working => self.tick_working(elapsed, slept),
        }
        self.show_status();
    }

    fn tick_working(&mut self, elapsed: Duration, slept: bool) {
        if slept {
            log::write("the computer was asleep: counting it as a break");
            self.restart_timer(self.settings.work);
            return;
        }
        let idle = match &self.idle {
            Some(monitor) => monitor.idle_time().unwrap_or_else(|error| {
                log::write(format!("idle error: {error}"));
                Duration::ZERO
            }),
            None => Duration::ZERO,
        };

        let was_away = self.away;
        self.away = idle >= self.settings.idle_pause;
        if self.away {
            if !was_away {
                log::write(format!("away (idle {} s): work time stops", idle.as_secs()));
            }
            if idle >= self.settings.idle_reset && self.worked > Duration::ZERO {
                log::write(format!(
                    "away for {} s: counting it as a break",
                    idle.as_secs()
                ));
                self.restart_timer(self.settings.work);
            }
            return;
        }
        if was_away {
            log::write("back");
        }

        self.worked += elapsed;
        if self.worked < self.due {
            return;
        }
        let quiet = signals::snapshot();
        if quiet.is_quiet() && !self.settings.ignore_quiet {
            let reason = self.quiet_reason(&quiet);
            if self.waiting_for.as_ref() != Some(&reason) {
                log::write(format!(
                    "break waiting: microphone={:?} camera={:?} fullscreen={:?}",
                    quiet.microphone, quiet.camera, quiet.fullscreen
                ));
            }
            self.waiting_for = Some(reason);
            return;
        }
        if self.waiting_for.take().is_some() {
            log::write("quiet time over");
        }
        self.start_break("timer");
    }

    /// For example "microphone in use (Telegram, Zoom)".
    fn quiet_reason(&self, quiet: &QuietSignals) -> String {
        let none: &[String] = &[];
        let (key, apps) = if !quiet.microphone.is_empty() {
            ("quiet.microphone", &quiet.microphone[..])
        } else if !quiet.camera.is_empty() {
            ("quiet.camera", &quiet.camera[..])
        } else if quiet.fullscreen == Some(Fullscreen::Presentation) {
            ("quiet.presentation", none)
        } else {
            ("quiet.fullscreen", none)
        };
        let reason = self.strings.get(key);
        if apps.is_empty() {
            return reason;
        }
        let names: Vec<&str> = apps
            .iter()
            .map(|app| app.strip_suffix(".exe").unwrap_or(app))
            .collect();
        format!("{reason} ({})", names.join(", "))
    }

    fn start_break(&mut self, cause: &str) {
        let started = Instant::now();
        self.breaks += 1;
        self.restart_timer(self.settings.work);
        let spec = overlay::Spec {
            end_epoch_ms: log::epoch_ms() + self.settings.break_len.as_millis(),
            total_secs: self.settings.break_len.as_secs(),
            lang: self.settings.lang,
        };
        let windows = overlay::open(&self.app, &spec);
        log::write(format!(
            "break-start n={} cause={cause} windows={} build_ms={}",
            self.breaks,
            windows.len(),
            started.elapsed().as_millis()
        ));
        self.phase = Phase::Break(BreakRun {
            started,
            ends: started + self.settings.break_len,
            windows,
            shown: Vec::new(),
        });
    }

    fn window_ready(&mut self, label: String) {
        let Phase::Break(run) = &mut self.phase else {
            return;
        };
        if !run.windows.contains(&label) || run.shown.contains(&label) {
            return;
        }
        let focus = run.windows.first() == Some(&label);
        if !self.settings.test_hidden {
            overlay::show(&self.app, &label, focus);
        }
        log::write(format!(
            "break-window-ready {label} ms={}",
            run.started.elapsed().as_millis()
        ));
        run.shown.push(label);
        if run.shown.len() == run.windows.len() {
            log::write(format!(
                "break-shown n={} ms={}",
                self.breaks,
                run.started.elapsed().as_millis()
            ));
        }
    }

    /// Safety net: a page that never reported ready must not leave its window hidden.
    fn show_late_windows(&mut self) {
        let Phase::Break(run) = &mut self.phase else {
            return;
        };
        for (index, label) in run.windows.iter().enumerate() {
            if !run.shown.contains(label) {
                if !self.settings.test_hidden {
                    overlay::show(&self.app, label, index == 0);
                }
                log::write(format!("break-window-timeout {label}"));
                run.shown.push(label.clone());
            }
        }
    }

    fn end_break(&mut self, reason: &str) {
        if let Phase::Break(run) = std::mem::replace(&mut self.phase, Phase::Working) {
            overlay::close(&self.app, &run.windows);
            self.restart_timer(self.settings.work);
            log::write(format!(
                "break-end n={} reason={reason} after_ms={}",
                self.breaks,
                run.started.elapsed().as_millis()
            ));
        }
    }

    /// Starts counting work time towards the next break, due after `due`.
    /// Whatever a break was waiting for no longer applies.
    fn restart_timer(&mut self, due: Duration) {
        self.worked = Duration::ZERO;
        self.due = due;
        self.waiting_for = None;
    }

    fn quit(&mut self) {
        self.end_break("quit");
        log::write("quit");
        self.app.exit(0);
    }

    fn show_status(&mut self) {
        let s = &self.strings;
        let status = match &self.phase {
            Phase::Break(_) => s.get("tray.on_break"),
            Phase::Paused { until } => {
                let left = until.saturating_duration_since(Instant::now());
                s.fill(
                    "tray.paused",
                    &[("minutes", s.number(minutes_rounded_up(left)))],
                )
            }
            Phase::Working => {
                if let Some(reason) = &self.waiting_for {
                    s.fill("tray.waiting", &[("reason", reason.clone())])
                } else if self.away {
                    s.get("tray.away")
                } else {
                    let left = self.due.saturating_sub(self.worked);
                    if left < Duration::from_secs(60) {
                        s.get("tray.next_break_soon")
                    } else {
                        s.fill(
                            "tray.next_break",
                            &[("minutes", s.number(minutes_rounded_up(left)))],
                        )
                    }
                }
            }
        };
        if status != self.shown_status {
            if let Some(tray) = &self.tray {
                tray.set_status(&s.get("app.name"), &status);
                tray.set_paused(matches!(self.phase, Phase::Paused { .. }));
            }
            self.shown_status = status;
        }
    }
}

fn minutes_rounded_up(d: Duration) -> u64 {
    d.as_secs().div_ceil(60)
}
