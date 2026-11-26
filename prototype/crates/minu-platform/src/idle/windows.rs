//! Windows: `GetLastInputInfo`.

use std::time::Duration;

use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

use super::IdleError;

pub(super) fn idle_time() -> Result<Duration, IdleError> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a valid LASTINPUTINFO with `cbSize` set, as the API requires.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return Err(IdleError::new("GetLastInputInfo failed"));
    }
    // SAFETY: GetTickCount has no preconditions.
    let now = unsafe { GetTickCount() };
    // Both are 32-bit millisecond tick counts. `wrapping_sub` stays correct
    // when the counter wraps around (every 49.7 days of uptime).
    Ok(Duration::from_millis(u64::from(
        now.wrapping_sub(info.dwTime),
    )))
}
