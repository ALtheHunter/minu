//! Linux X11: the MIT-SCREEN-SAVER extension, over a pure-Rust X11
//! connection (no libX11 or libXss needed).

use std::time::Duration;

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::screensaver::{self, ConnectionExt as _};
use x11rb::rust_connection::RustConnection;

use super::IdleError;

pub(super) struct X11Idle {
    conn: RustConnection,
    root: u32,
}

impl X11Idle {
    pub(super) fn new() -> Result<Self, IdleError> {
        let (conn, screen) = x11rb::connect(None)
            .map_err(|e| IdleError::new(format!("cannot connect to the X server: {e}")))?;
        let root = conn.setup().roots[screen].root;
        let extension = conn
            .extension_information(screensaver::X11_EXTENSION_NAME)
            .map_err(|e| IdleError::new(format!("X11 extension query failed: {e}")))?;
        if extension.is_none() {
            return Err(IdleError::new(
                "the X server has no MIT-SCREEN-SAVER extension",
            ));
        }
        Ok(Self { conn, root })
    }

    pub(super) fn idle_time(&self) -> Result<Duration, IdleError> {
        let reply = self
            .conn
            .screensaver_query_info(self.root)
            .map_err(|e| IdleError::new(format!("X11 request failed: {e}")))?
            .reply()
            .map_err(|e| IdleError::new(format!("X11 reply failed: {e}")))?;
        Ok(Duration::from_millis(u64::from(reply.ms_since_user_input)))
    }
}
