//! Linux D-Bus idle backends.
//!
//! - GNOME: `org.gnome.Mutter.IdleMonitor.GetIdletime` (milliseconds).
//!   Works on GNOME with Wayland and with X11.
//! - KDE and others: `org.freedesktop.ScreenSaver.GetSessionIdleTime` (seconds).

use std::time::Duration;

use dbus::blocking::Connection;

use super::IdleError;

const TIMEOUT: Duration = Duration::from_millis(500);

enum Kind {
    GnomeMutter,
    Freedesktop,
}

pub(super) struct DbusIdle {
    conn: Connection,
    kind: Kind,
}

impl DbusIdle {
    pub(super) fn gnome_mutter() -> Result<Self, IdleError> {
        Ok(Self {
            conn: session()?,
            kind: Kind::GnomeMutter,
        })
    }

    pub(super) fn freedesktop() -> Result<Self, IdleError> {
        Ok(Self {
            conn: session()?,
            kind: Kind::Freedesktop,
        })
    }

    pub(super) fn idle_time(&self) -> Result<Duration, IdleError> {
        match self.kind {
            Kind::GnomeMutter => {
                let proxy = self.conn.with_proxy(
                    "org.gnome.Mutter.IdleMonitor",
                    "/org/gnome/Mutter/IdleMonitor/Core",
                    TIMEOUT,
                );
                let (ms,): (u64,) = proxy
                    .method_call("org.gnome.Mutter.IdleMonitor", "GetIdletime", ())
                    .map_err(|e| IdleError::new(format!("GNOME idle monitor: {e}")))?;
                Ok(Duration::from_millis(ms))
            }
            Kind::Freedesktop => {
                let proxy = self.conn.with_proxy(
                    "org.freedesktop.ScreenSaver",
                    "/org/freedesktop/ScreenSaver",
                    TIMEOUT,
                );
                let (seconds,): (u32,) = proxy
                    .method_call("org.freedesktop.ScreenSaver", "GetSessionIdleTime", ())
                    .map_err(|e| IdleError::new(format!("freedesktop ScreenSaver: {e}")))?;
                Ok(Duration::from_secs(u64::from(seconds)))
            }
        }
    }
}

fn session() -> Result<Connection, IdleError> {
    Connection::new_session().map_err(|e| IdleError::new(format!("no D-Bus session bus: {e}")))
}
