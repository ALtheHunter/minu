//! The break timer. It runs on its own thread; the tray menu and the break
//! windows send it commands through a channel.
//!
//! Every second it reads the idle time and decides:
//! - idle for `idle_reset` or more: the user was away, which counts as a break;
//! - idle for `idle_pause` or more: the user is away, so work time stops;
//! - otherwise work time grows. Shortly before a break (`notice`), a small
//!   notice appears and the break windows load hidden, so they can appear at
//!   once. The break's countdown starts only when every window is on screen.
//!
//! A break waits while a quiet-time signal is on (microphone, camera, full
//! screen). When the signal ends, the break comes `after_quiet` later, so
//! people can finish their notes after a call.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

use minu_platform::idle::IdleMonitor;
use minu_platform::signals::{self, Fullscreen, QuietSignals};
use tauri::AppHandle;

use crate::badge::Badge;
use crate::i18n::Strings;
use crate::log;
use crate::notice;
use crate::overlay;
use crate::settings::{Lang, Settings, Style, Transition};
use crate::tray::{self, Tray};

const TICK: Duration = Duration::from_secs(1);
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
    /// Stop waiting for the apps a due break waits for (until quit).
    StopWaiting,
    SetLang(Lang),
    WindowReady(String),
    Quit,
}

enum Phase {
    Working,
    /// A break starts at `ends`. The notice is on screen and the break
    /// windows load hidden.
    Notice(NoticeRun),
    Paused {
        until: Instant,
    },
    Break(BreakRun),
}

struct NoticeRun {
    started: Instant,
    ends: Instant,
    notice: Option<String>,
    windows: BreakWindows,
}

struct BreakRun {
    /// When the break was started; its windows may still be loading.
    started: Instant,
    windows: BreakWindows,
    /// When the break ends, once the countdown runs (Instant and Unix ms).
    ends: Option<(Instant, u128)>,
}

/// Break window labels, primary monitor first, and the ones whose page has
/// loaded.
struct BreakWindows {
    labels: Vec<String>,
    ready: Vec<String>,
}

impl BreakWindows {
    fn new(labels: Vec<String>) -> Self {
        Self {
            labels,
            ready: Vec::new(),
        }
    }

    fn all_ready(&self) -> bool {
        self.ready.len() >= self.labels.len()
    }

    fn is_primary(&self, label: &str) -> bool {
        self.labels.first().is_some_and(|first| first == label)
    }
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
    /// time after "In 5 minutes", or `after_quiet` after a call.
    due: Duration,
    away: bool,
    /// Why a due break is waiting (in the user's language), if it is.
    waiting_for: Option<String>,
    /// The apps it is waiting for (microphone or camera).
    waiting_apps: Vec<String>,
    /// Apps the user chose not to wait for. The prototype forgets them on quit.
    ignored_apps: Vec<String>,
    /// Where the user left window-style break windows (until quit).
    places: overlay::Places,
    started: Instant,
    last_tick: Instant,
    last_wall: SystemTime,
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
                waiting_apps: Vec::new(),
                ignored_apps: Vec::new(),
                places: overlay::Places::default(),
                started: Instant::now(),
                last_tick: Instant::now(),
                last_wall: SystemTime::now(),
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

    /// Wakes when the next whole second of the shown countdown begins, so the
    /// tray's seconds never skip, or sooner if a phase ends.
    fn next_wake(&self) -> Duration {
        let until = |at: Instant| at.saturating_duration_since(Instant::now());
        let wake = match &self.phase {
            Phase::Break(BreakRun {
                ends: Some((ends, _)),
                ..
            }) => until(*ends),
            Phase::Notice(run) => until(run.ends),
            Phase::Working if self.waiting_for.is_none() && !self.away => {
                let left = self.due.saturating_sub(self.worked);
                Duration::from_nanos(u64::from(left.subsec_nanos())) + Duration::from_millis(5)
            }
            _ => TICK,
        };
        wake.min(TICK)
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
                self.cancel_notice("paused");
                self.end_break("paused");
                self.waiting_for = None;
                self.waiting_apps.clear();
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
            Command::StopWaiting => {
                if self.waiting_for.is_some() && !self.waiting_apps.is_empty() {
                    log::write(format!("stop waiting for {:?}", self.waiting_apps));
                    self.ignored_apps.append(&mut self.waiting_apps);
                    self.waiting_for = None;
                    // The user wants the break: show the notice, then the break.
                    self.due = self.worked + self.settings.notice;
                }
            }
            Command::SetLang(lang) => {
                self.settings.lang = lang;
                self.strings = Strings::load(lang);
                if let Some(tray) = &mut self.tray {
                    tray.relabel(&self.strings);
                }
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
            Phase::Break(run) => match run.ends {
                Some((ends, _)) if now >= ends => self.end_break("completed"),
                None if run.started.elapsed() >= READY_TIMEOUT => self.show_late_windows(),
                _ => {}
            },
            Phase::Notice(run) if now >= run.ends => self.notice_over(),
            Phase::Notice(_) => {}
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
        if self.due.saturating_sub(self.worked) > self.settings.notice {
            return;
        }
        // The break is near. It waits during a call or a full-screen app.
        if let Some(reason) = self.quiet_reason() {
            self.waiting_for = Some(reason);
            // The timer holds here until the quiet time is over.
            self.worked = self.worked.min(self.due);
            return;
        }
        if self.waiting_for.take().is_some() {
            log::write(format!(
                "quiet time over: break in {} s",
                self.settings.after_quiet.as_secs()
            ));
            self.due = self.worked + self.settings.after_quiet;
            if self.settings.after_quiet > self.settings.notice {
                return;
            }
        }
        let left = self.due.saturating_sub(self.worked);
        if self.settings.notice.is_zero() || left.is_zero() {
            self.start_break("timer");
        } else {
            self.start_notice(left);
        }
    }

    /// Why a break should wait now, if it should: for example "microphone in
    /// use (Telegram, Zoom)". Apps the user chose not to wait for don't count.
    fn quiet_reason(&mut self) -> Option<String> {
        if self.settings.ignore_quiet {
            return None;
        }
        let mut quiet = signals::snapshot();
        let ignored = &self.ignored_apps;
        let wanted = |app: &String| !ignored.iter().any(|i| i.eq_ignore_ascii_case(app));
        quiet.microphone.retain(wanted);
        quiet.camera.retain(wanted);
        if !quiet.is_quiet() {
            self.waiting_apps.clear();
            return None;
        }
        let reason = self.describe(&quiet);
        if self.waiting_for.as_ref() != Some(&reason) {
            log::write(format!(
                "break waiting: microphone={:?} camera={:?} fullscreen={:?}",
                quiet.microphone, quiet.camera, quiet.fullscreen
            ));
        }
        let mut apps = quiet.microphone;
        apps.extend(quiet.camera);
        apps.sort();
        apps.dedup();
        self.waiting_apps = apps;
        Some(reason)
    }

    /// For example "microphone in use (Telegram, Zoom)".
    fn describe(&self, quiet: &QuietSignals) -> String {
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
        let names: Vec<&str> = apps.iter().map(|app| app_name(app)).collect();
        format!("{reason} ({})", names.join(", "))
    }

    fn overlay_spec(&self) -> overlay::Spec {
        overlay::Spec {
            total_secs: self.settings.break_len.as_secs(),
            lang: self.settings.lang,
            look: self.settings.look,
        }
    }

    /// Shows the notice and loads the break windows hidden; the break starts
    /// after `length`.
    fn start_notice(&mut self, length: Duration) {
        let started = Instant::now();
        let spec = notice::Spec {
            end_epoch_ms: log::epoch_ms() + length.as_millis(),
            total_secs: length.as_secs().max(1),
            lang: self.settings.lang,
            corner: self.settings.notice_corner,
            opacity: self.settings.notice_opacity,
        };
        let notice = notice::open(&self.app, &spec);
        let labels = overlay::open(&self.app, &self.overlay_spec(), &mut self.places);
        log::write(format!(
            "notice-start secs={} windows={} build_ms={}",
            length.as_secs(),
            labels.len(),
            started.elapsed().as_millis()
        ));
        self.phase = Phase::Notice(NoticeRun {
            started,
            ends: started + length,
            notice,
            windows: BreakWindows::new(labels),
        });
    }

    fn notice_over(&mut self) {
        // A call may have started during the notice.
        if let Some(reason) = self.quiet_reason() {
            self.cancel_notice("quiet time");
            self.worked = self.due;
            self.waiting_for = Some(reason);
            return;
        }
        self.start_break("timer");
    }

    fn cancel_notice(&mut self, reason: &str) {
        if !matches!(self.phase, Phase::Notice(_)) {
            return;
        }
        if let Phase::Notice(run) = std::mem::replace(&mut self.phase, Phase::Working) {
            notice::close(&self.app, run.notice.as_deref());
            // The windows were never shown: no fade.
            overlay::close(
                &self.app,
                &run.windows.labels,
                Duration::ZERO,
                &mut self.places,
            );
            log::write(format!("notice-cancelled reason={reason}"));
        }
    }

    fn start_break(&mut self, cause: &str) {
        let started = Instant::now();
        self.breaks += 1;
        self.restart_timer(self.settings.work);
        // After a notice the windows already exist, and have usually loaded.
        let windows = match std::mem::replace(&mut self.phase, Phase::Working) {
            Phase::Notice(run) => {
                notice::close(&self.app, run.notice.as_deref());
                log::write(format!(
                    "notice-end ready={}/{} after_ms={}",
                    run.windows.ready.len(),
                    run.windows.labels.len(),
                    run.started.elapsed().as_millis()
                ));
                run.windows
            }
            _ => {
                let spec = self.overlay_spec();
                BreakWindows::new(overlay::open(&self.app, &spec, &mut self.places))
            }
        };
        log::write(format!(
            "break-start n={} cause={cause} windows={} build_ms={}",
            self.breaks,
            windows.labels.len(),
            started.elapsed().as_millis()
        ));
        // The main monitor's window last, so it keeps the focus.
        let mut order: Vec<&String> = windows.ready.iter().collect();
        order.sort_by_key(|label| windows.is_primary(label));
        for label in order {
            self.show_window(label, windows.is_primary(label), None);
        }
        self.phase = Phase::Break(BreakRun {
            started,
            windows,
            ends: None,
        });
        self.start_countdown(false);
    }

    fn window_ready(&mut self, label: String) {
        match &mut self.phase {
            Phase::Notice(run) => {
                let windows = &mut run.windows;
                if windows.labels.contains(&label) && !windows.ready.contains(&label) {
                    log::write(format!(
                        "break-window-loaded {label} ms={}",
                        run.started.elapsed().as_millis()
                    ));
                    windows.ready.push(label);
                }
            }
            Phase::Break(run) => {
                let windows = &mut run.windows;
                if !windows.labels.contains(&label) || windows.ready.contains(&label) {
                    return;
                }
                windows.ready.push(label.clone());
                let primary = windows.is_primary(&label);
                let main = windows
                    .labels
                    .first()
                    .filter(|main| !primary && windows.ready.contains(main))
                    .cloned();
                let since_start = run.started.elapsed();
                let countdown = run.ends;
                self.show_window(&label, primary, main.as_deref());
                log::write(format!(
                    "break-window-ready {label} ms={}",
                    since_start.as_millis()
                ));
                if let Some((_, end_epoch_ms)) = countdown {
                    // Its page loaded after the countdown began elsewhere.
                    overlay::start_countdown(&self.app, &label, end_epoch_ms);
                }
                self.start_countdown(false);
            }
            _ => {}
        }
    }

    /// Starts the break's countdown once every window is on screen (or now,
    /// with `force`). From here the break lasts its full length. With a fade,
    /// the countdown holds at the full time while the windows fade in.
    fn start_countdown(&mut self, force: bool) {
        let Phase::Break(run) = &mut self.phase else {
            return;
        };
        if run.ends.is_some() || !(force || run.windows.all_ready()) {
            return;
        }
        let length = self.settings.look.fade_time() + self.settings.break_len;
        let ends = Instant::now() + length;
        let end_epoch_ms = log::epoch_ms() + length.as_millis();
        for label in &run.windows.ready {
            overlay::start_countdown(&self.app, label, end_epoch_ms);
        }
        run.ends = Some((ends, end_epoch_ms));
        log::write(format!(
            "break-shown n={} ms={}",
            self.breaks,
            run.started.elapsed().as_millis()
        ));
    }

    /// Shows a break window; see `overlay::show` for who gets the focus.
    /// `main`: the main monitor's window, if it is already on screen. Showing
    /// another window can take the focus from it, so a full-screen break
    /// gives it back.
    fn show_window(&self, label: &str, primary: bool, main: Option<&str>) {
        if self.settings.test_hidden {
            return;
        }
        let style = self.settings.look.style;
        overlay::show(&self.app, label, primary, style);
        if let (Style::Fullscreen, Some(main)) = (style, main) {
            overlay::focus(&self.app, main);
        }
    }

    /// Safety net: a page that never reported ready must not leave its window
    /// hidden, nor hold the countdown.
    fn show_late_windows(&mut self) {
        let Phase::Break(run) = &self.phase else {
            return;
        };
        let windows = &run.windows;
        let main = windows.labels.first().map(String::as_str);
        for label in windows.labels.iter().filter(|l| !windows.ready.contains(l)) {
            let primary = windows.is_primary(label);
            self.show_window(label, primary, main.filter(|_| !primary));
            log::write(format!("break-window-timeout {label}"));
        }
        self.start_countdown(true);
    }

    fn end_break(&mut self, reason: &str) {
        if !matches!(self.phase, Phase::Break(_)) {
            return;
        }
        if let Phase::Break(run) = std::mem::replace(&mut self.phase, Phase::Working) {
            overlay::close(
                &self.app,
                &run.windows.labels,
                self.settings.look.fade_time(),
                &mut self.places,
            );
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
        self.waiting_apps.clear();
    }

    fn quit(&mut self) {
        self.cancel_notice("quit");
        // The app exits now: no time for a fade.
        self.settings.look.fade = Transition::None;
        self.end_break("quit");
        log::write("quit");
        self.app.exit(0);
    }

    fn show_status(&mut self) {
        let s = &self.strings;
        let counter = self.settings.tray_counter;
        let (status, badge) = match &self.phase {
            Phase::Break(_) => (s.get("tray.on_break"), Badge::None),
            Phase::Paused { until } => {
                let left = until.saturating_duration_since(Instant::now());
                let status = s.fill("tray.paused", &[("time", clock(s, left))]);
                (status, Badge::Paused)
            }
            Phase::Notice(run) => {
                let left = run.ends.saturating_duration_since(Instant::now());
                let status = s.fill("tray.next_break", &[("time", clock(s, left))]);
                (status, countdown_badge(left))
            }
            Phase::Working => {
                if let Some(reason) = &self.waiting_for {
                    (
                        s.fill("tray.waiting", &[("reason", reason.clone())]),
                        Badge::None,
                    )
                } else if self.away {
                    (s.get("tray.away"), Badge::None)
                } else {
                    let left = self.due.saturating_sub(self.worked);
                    let status = s.fill("tray.next_break", &[("time", clock(s, left))]);
                    (status, countdown_badge(left))
                }
            }
        };
        let view = tray::View {
            status,
            badge: if counter { badge } else { Badge::None },
            paused: matches!(self.phase, Phase::Paused { .. }),
            waiting_for: self
                .waiting_apps
                .iter()
                .map(|a| app_name(a).to_string())
                .collect(),
        };
        if let Some(tray) = &mut self.tray {
            tray.show(view, &self.strings);
        }
    }
}

/// Whole seconds left, rounded up, so the display reaches 0 only at the end.
fn seconds_left(d: Duration) -> u64 {
    d.as_secs() + u64::from(d.subsec_nanos() > 0)
}

/// "4:05", in the language's digits.
fn clock(s: &Strings, d: Duration) -> String {
    let secs = seconds_left(d);
    let text = format!("{}:{:02}", secs / 60, secs % 60);
    s.digits(&text)
}

/// Minutes on the tray icon, or seconds in the last minute.
fn countdown_badge(left: Duration) -> Badge {
    let secs = seconds_left(left);
    if secs < 60 {
        Badge::Seconds(secs)
    } else {
        Badge::Minutes(secs.div_ceil(60))
    }
}

/// "Telegram.exe" → "Telegram".
fn app_name(app: &str) -> &str {
    app.strip_suffix(".exe").unwrap_or(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_switches_to_seconds_in_the_last_minute() {
        assert_eq!(countdown_badge(Duration::from_secs(301)), Badge::Minutes(6));
        assert_eq!(countdown_badge(Duration::from_secs(300)), Badge::Minutes(5));
        assert_eq!(countdown_badge(Duration::from_secs(60)), Badge::Minutes(1));
        assert_eq!(
            countdown_badge(Duration::from_millis(59_200)),
            Badge::Minutes(1)
        );
        assert_eq!(countdown_badge(Duration::from_secs(59)), Badge::Seconds(59));
        assert_eq!(
            countdown_badge(Duration::from_millis(400)),
            Badge::Seconds(1)
        );
    }

    #[test]
    fn clock_rounds_up() {
        let en = Strings::load(Lang::En);
        assert_eq!(clock(&en, Duration::from_millis(272_300)), "4:33");
        assert_eq!(clock(&en, Duration::from_secs(5)), "0:05");
        let fa = Strings::load(Lang::Fa);
        assert_eq!(clock(&fa, Duration::from_secs(65)), "۱:۰۵");
    }
}
