//! Idle time: how long since the user last used the keyboard or mouse.
//!
//! | Platform | Backend, in the order we try them |
//! |---|---|
//! | Windows | `GetLastInputInfo` |
//! | macOS | `CGEventSourceSecondsSinceLastEventType` |
//! | Linux, Wayland | `ext-idle-notify-v1` (KDE, Sway, Hyprland, COSMIC, ...), then GNOME's `org.gnome.Mutter.IdleMonitor` (D-Bus), then `org.freedesktop.ScreenSaver` (D-Bus) |
//! | Linux, X11 | MIT-SCREEN-SAVER extension, then the D-Bus backends |
//!
//! On Wayland we never use the X11 extension through XWayland: it only sees
//! input sent to X11 windows, which is why idle detection breaks in many
//! Electron apps on Wayland.
//!
//! Event-based backends (`ext-idle-notify-v1`) can only tell that the user
//! has been idle for *at least* a threshold. They report zero until the
//! threshold passes, and then the threshold plus the time since.
//!
//! Set `MINU_IDLE_BACKEND` (for example `x11` or `gnome-mutter`) to force one
//! backend, for tests.

use std::fmt;
use std::time::Duration;

#[cfg(all(target_os = "linux", feature = "dbus"))]
mod dbus;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "linux")]
pub use wayland::list_globals as wayland_globals;

/// The idle detection methods this crate knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    /// Windows `GetLastInputInfo`.
    Windows,
    /// macOS Core Graphics event source.
    MacOs,
    /// Wayland `ext-idle-notify-v1` protocol.
    WaylandIdleNotify,
    /// GNOME Mutter's D-Bus idle monitor.
    GnomeMutter,
    /// `org.freedesktop.ScreenSaver.GetSessionIdleTime` (KDE and others).
    FreedesktopScreenSaver,
    /// X11 MIT-SCREEN-SAVER extension.
    X11,
}

impl Backend {
    pub const ALL: [Backend; 6] = [
        Backend::Windows,
        Backend::MacOs,
        Backend::WaylandIdleNotify,
        Backend::GnomeMutter,
        Backend::FreedesktopScreenSaver,
        Backend::X11,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Backend::Windows => "windows",
            Backend::MacOs => "macos",
            Backend::WaylandIdleNotify => "wayland",
            Backend::GnomeMutter => "gnome-mutter",
            Backend::FreedesktopScreenSaver => "freedesktop",
            Backend::X11 => "x11",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name() == name)
    }
}

/// Why idle detection failed.
#[derive(Debug, Clone)]
pub struct IdleError(String);

impl IdleError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for IdleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for IdleError {}

/// Reads the user's idle time with the best backend for this system.
pub struct IdleMonitor {
    inner: Inner,
    backend: Backend,
}

enum Inner {
    #[cfg(windows)]
    Windows,
    #[cfg(target_os = "macos")]
    MacOs,
    #[cfg(target_os = "linux")]
    Wayland(wayland::WaylandIdle),
    #[cfg(target_os = "linux")]
    // Boxed: the X11 connection is much larger than the other backends.
    X11(Box<x11::X11Idle>),
    #[cfg(all(target_os = "linux", feature = "dbus"))]
    Dbus(dbus::DbusIdle),
}

impl IdleMonitor {
    /// Picks the first backend that works. `threshold` is the shortest idle
    /// time the caller cares about; event-based backends need it up front.
    pub fn new(threshold: Duration) -> Result<Self, IdleError> {
        if let Ok(name) = std::env::var("MINU_IDLE_BACKEND") {
            let backend = Backend::from_name(&name)
                .ok_or_else(|| IdleError::new(format!("unknown idle backend {name:?}")))?;
            return Self::with_backend(backend, threshold);
        }
        let mut failures = Vec::new();
        for backend in candidates() {
            match Self::with_backend(backend, threshold) {
                Ok(monitor) => return Ok(monitor),
                Err(error) => failures.push(format!("{}: {error}", backend.name())),
            }
        }
        Err(IdleError::new(format!(
            "no idle backend works here ({})",
            failures.join("; ")
        )))
    }

    /// Uses one specific backend, or fails if it does not work here.
    pub fn with_backend(backend: Backend, threshold: Duration) -> Result<Self, IdleError> {
        let _ = threshold; // only the Wayland backend needs it
        let inner = match backend {
            #[cfg(windows)]
            Backend::Windows => Inner::Windows,
            #[cfg(target_os = "macos")]
            Backend::MacOs => Inner::MacOs,
            #[cfg(target_os = "linux")]
            Backend::WaylandIdleNotify => Inner::Wayland(wayland::WaylandIdle::new(threshold)?),
            #[cfg(target_os = "linux")]
            Backend::X11 => Inner::X11(Box::new(x11::X11Idle::new()?)),
            #[cfg(all(target_os = "linux", feature = "dbus"))]
            Backend::GnomeMutter => Inner::Dbus(dbus::DbusIdle::gnome_mutter()?),
            #[cfg(all(target_os = "linux", feature = "dbus"))]
            Backend::FreedesktopScreenSaver => Inner::Dbus(dbus::DbusIdle::freedesktop()?),
            #[allow(unreachable_patterns)]
            other => {
                return Err(IdleError::new(format!(
                    "{} is not available in this build or on this platform",
                    other.name()
                )));
            }
        };
        let monitor = Self { inner, backend };
        // Fail now, not later, if the backend does not answer.
        monitor.idle_time()?;
        Ok(monitor)
    }

    pub fn backend(&self) -> Backend {
        self.backend
    }

    /// Time since the last keyboard or mouse input.
    pub fn idle_time(&self) -> Result<Duration, IdleError> {
        match &self.inner {
            #[cfg(windows)]
            Inner::Windows => windows::idle_time(),
            #[cfg(target_os = "macos")]
            Inner::MacOs => macos::idle_time(),
            #[cfg(target_os = "linux")]
            Inner::Wayland(w) => w.idle_time(),
            #[cfg(target_os = "linux")]
            Inner::X11(x) => x.idle_time(),
            #[cfg(all(target_os = "linux", feature = "dbus"))]
            Inner::Dbus(d) => d.idle_time(),
        }
    }

    /// Extra detail for logs, such as the Wayland protocol version in use.
    pub fn details(&self) -> String {
        match &self.inner {
            #[cfg(target_os = "linux")]
            Inner::Wayland(w) => w.details(),
            #[allow(unreachable_patterns)]
            _ => String::new(),
        }
    }
}

/// Backends to try on this system, best first.
fn candidates() -> Vec<Backend> {
    #[cfg(windows)]
    {
        vec![Backend::Windows]
    }
    #[cfg(target_os = "macos")]
    {
        vec![Backend::MacOs]
    }
    #[cfg(target_os = "linux")]
    {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland");
        if wayland {
            vec![
                Backend::WaylandIdleNotify,
                Backend::GnomeMutter,
                Backend::FreedesktopScreenSaver,
            ]
        } else {
            vec![
                Backend::X11,
                Backend::GnomeMutter,
                Backend::FreedesktopScreenSaver,
            ]
        }
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        Vec::new()
    }
}
