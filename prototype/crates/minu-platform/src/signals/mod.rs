//! Quiet-time signals: hints that the user is in a call, presenting, or
//! watching something full screen, so a break should wait.
//!
//! The prototype implements these on Windows only:
//!
//! - **Microphone in use:** the running recording sessions in the Windows
//!   audio system (WASAPI), with the app that owns each one.
//! - **Camera in use:** the Media Foundation sensor activity monitor.
//!
//!   Both are live, need no special permission, and never touch audio or
//!   video. (The registry keys behind the privacy settings are not used for
//!   this: newer Windows 11 builds stopped updating them.)
//! - **Full screen and presentation mode**, from `SHQueryUserNotificationState`,
//!   the API Windows itself uses to hold back notifications.
//!
//! Ideas for Linux (not done yet): PipeWire/PulseAudio for the microphone,
//! open `/dev/video*` handles for the camera, the focused window's state for
//! full screen.

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{DeviceUse, audio_sessions, device_uses, notification_state};

/// A running audio session: an app recording or playing sound.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioSession {
    /// The app's program file name, such as `ms-teams.exe`.
    pub app: String,
    /// Recording (microphone) or playing (speakers).
    pub recording: bool,
    /// The current peak level from 0.0 (silence) to 1.0, if Windows says.
    pub peak: Option<f32>,
}

/// What kind of full-screen activity is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fullscreen {
    /// A full-screen app or video.
    App,
    /// A full-screen Direct3D game.
    Game,
    /// Presentation mode (for example a slideshow).
    Presentation,
}

/// A snapshot of the quiet-time signals.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuietSignals {
    /// Apps using a microphone right now.
    pub microphone: Vec<String>,
    /// Apps using a camera right now.
    pub camera: Vec<String>,
    /// Full-screen activity, if any.
    pub fullscreen: Option<Fullscreen>,
}

impl QuietSignals {
    /// True if a break should wait.
    pub fn is_quiet(&self) -> bool {
        !self.microphone.is_empty() || !self.camera.is_empty() || self.fullscreen.is_some()
    }
}

/// True if this platform has quiet-time signals in the prototype.
pub fn supported() -> bool {
    cfg!(windows)
}

/// Reads all signals now. Cheap enough to call every few seconds.
pub fn snapshot() -> QuietSignals {
    #[cfg(windows)]
    {
        windows::snapshot()
    }
    #[cfg(not(windows))]
    {
        QuietSignals::default()
    }
}
