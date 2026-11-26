//! Linux Wayland: the `ext-idle-notify-v1` protocol.
//!
//! Supported by KDE Plasma (KWin), wlroots compositors (Sway, Hyprland,
//! river, labwc, ...), COSMIC, and others. GNOME's Mutter did not support it
//! when this was written, so GNOME falls back to D-Bus.
//!
//! The protocol is event based: we ask to be told when the user has been
//! idle for `threshold`, and when they come back. A small thread waits for
//! those events.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1, ext_idle_notifier_v1,
};

use super::IdleError;

struct Shared {
    /// When the compositor said "idle", or `None` while the user is active.
    idled_at: Option<Instant>,
    /// False once the connection to the compositor is lost.
    alive: bool,
}

struct State {
    shared: Arc<Mutex<Shared>>,
}

pub(super) struct WaylandIdle {
    shared: Arc<Mutex<Shared>>,
    threshold: Duration,
    protocol_version: u32,
}

impl WaylandIdle {
    pub(super) fn new(threshold: Duration) -> Result<Self, IdleError> {
        let conn = Connection::connect_to_env()
            .map_err(|e| IdleError::new(format!("no Wayland connection: {e}")))?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn)
            .map_err(|e| IdleError::new(format!("Wayland registry failed: {e}")))?;
        let qh = queue.handle();
        let notifier: ext_idle_notifier_v1::ExtIdleNotifierV1 = globals
            .bind(&qh, 1..=2, ())
            .map_err(|e| IdleError::new(format!("compositor has no ext-idle-notify-v1: {e}")))?;
        let seat: wl_seat::WlSeat = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| IdleError::new(format!("compositor has no seat: {e}")))?;

        let timeout_ms = u32::try_from(threshold.as_millis())
            .unwrap_or(u32::MAX)
            .max(1);
        let protocol_version = notifier.version();
        // Version 2 can ignore "idle inhibitors" (such as a playing video),
        // which matches what Windows and macOS report: real input only.
        let notification = if protocol_version >= 2 {
            notifier.get_input_idle_notification(timeout_ms, &seat, &qh, ())
        } else {
            notifier.get_idle_notification(timeout_ms, &seat, &qh, ())
        };

        let shared = Arc::new(Mutex::new(Shared {
            idled_at: None,
            alive: true,
        }));
        let mut state = State {
            shared: Arc::clone(&shared),
        };
        queue
            .roundtrip(&mut state)
            .map_err(|e| IdleError::new(format!("Wayland roundtrip failed: {e}")))?;

        std::thread::Builder::new()
            .name("minu-wayland-idle".into())
            .spawn(move || {
                // Keep the protocol objects alive as long as the thread runs.
                let _objects = (seat, notifier, notification, conn);
                while queue.blocking_dispatch(&mut state).is_ok() {}
                if let Ok(mut shared) = state.shared.lock() {
                    shared.alive = false;
                }
            })
            .map_err(|e| IdleError::new(format!("cannot start the Wayland thread: {e}")))?;

        Ok(Self {
            shared,
            threshold,
            protocol_version,
        })
    }

    pub(super) fn idle_time(&self) -> Result<Duration, IdleError> {
        let shared = self
            .shared
            .lock()
            .map_err(|_| IdleError::new("the Wayland idle thread crashed"))?;
        if !shared.alive {
            return Err(IdleError::new(
                "lost the connection to the Wayland compositor",
            ));
        }
        Ok(shared
            .idled_at
            .map_or(Duration::ZERO, |since| self.threshold + since.elapsed()))
    }

    pub(super) fn details(&self) -> String {
        format!(
            "ext-idle-notify-v1 version {}, threshold {} ms",
            self.protocol_version,
            self.threshold.as_millis()
        )
    }
}

/// Lists the compositor's globals (interface name and version). For diagnostics.
pub fn list_globals() -> Result<Vec<(String, u32)>, IdleError> {
    let conn = Connection::connect_to_env()
        .map_err(|e| IdleError::new(format!("no Wayland connection: {e}")))?;
    let (globals, _queue) = registry_queue_init::<State>(&conn)
        .map_err(|e| IdleError::new(format!("Wayland registry failed: {e}")))?;
    let mut list: Vec<(String, u32)> = globals
        .contents()
        .clone_list()
        .into_iter()
        .map(|g| (g.interface, g.version))
        .collect();
    list.sort();
    Ok(list)
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ext_idle_notifier_v1::ExtIdleNotifierV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ext_idle_notifier_v1::ExtIdleNotifierV1,
        _: ext_idle_notifier_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ext_idle_notification_v1::ExtIdleNotificationV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ext_idle_notification_v1::ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Ok(mut shared) = state.shared.lock() else {
            return;
        };
        match event {
            ext_idle_notification_v1::Event::Idled => shared.idled_at = Some(Instant::now()),
            ext_idle_notification_v1::Event::Resumed => shared.idled_at = None,
            _ => {}
        }
    }
}
