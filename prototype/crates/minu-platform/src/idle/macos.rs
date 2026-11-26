//! macOS: Core Graphics event source. Needs no special permission.

use std::time::Duration;

use super::IdleError;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state_id: i32, event_type: u32) -> f64;
}

/// `kCGEventSourceStateHIDSystemState`: input from real hardware.
const HID_SYSTEM_STATE: i32 = 1;
/// `kCGAnyInputEventType`.
const ANY_INPUT_EVENT: u32 = u32::MAX;

pub(super) fn idle_time() -> Result<Duration, IdleError> {
    // SAFETY: plain C function with value arguments.
    let seconds =
        unsafe { CGEventSourceSecondsSinceLastEventType(HID_SYSTEM_STATE, ANY_INPUT_EVENT) };
    if seconds.is_finite() && seconds >= 0.0 {
        Ok(Duration::from_secs_f64(seconds))
    } else {
        Err(IdleError::new(format!("unexpected idle value {seconds}")))
    }
}
