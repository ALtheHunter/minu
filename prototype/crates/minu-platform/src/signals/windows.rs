//! Windows quiet-time signals.

use windows_sys::Win32::UI::Shell::{
    QUNS_APP, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    SHQueryUserNotificationState,
};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

use super::{Fullscreen, QuietSignals};

const CONSENT_STORE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

/// One app's record of using a device (microphone or camera).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceUse {
    /// A short app name, such as `Teams.exe` or `Microsoft.WindowsCamera`.
    pub app: String,
    /// True while the app is using the device.
    pub in_use: bool,
    /// When the app last started using the device (Windows FILETIME).
    pub last_start: u64,
    /// When the app last stopped (Windows FILETIME), or 0 while in use.
    pub last_stop: u64,
}

pub(super) fn snapshot() -> QuietSignals {
    let in_use = |capability| {
        device_uses(capability)
            .into_iter()
            .filter(|u| u.in_use)
            .map(|u| u.app)
            .collect()
    };
    QuietSignals {
        microphone: in_use("microphone"),
        camera: in_use("webcam"),
        fullscreen: match notification_state() {
            Some(QUNS_BUSY) | Some(QUNS_APP) => Some(Fullscreen::App),
            Some(QUNS_RUNNING_D3D_FULL_SCREEN) => Some(Fullscreen::Game),
            Some(QUNS_PRESENTATION_MODE) => Some(Fullscreen::Presentation),
            _ => None,
        },
    }
}

/// Every app that has used `capability` ("microphone" or "webcam"),
/// from the registry keys behind the Windows privacy indicator.
pub fn device_uses(capability: &str) -> Vec<DeviceUse> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(root) = hkcu.open_subkey(format!(r"{CONSENT_STORE}\{capability}")) else {
        return Vec::new();
    };
    let mut uses = Vec::new();
    for name in root.enum_keys().filter_map(Result::ok) {
        let Ok(key) = root.open_subkey(&name) else {
            continue;
        };
        if name.eq_ignore_ascii_case("NonPackaged") {
            // Desktop apps: one subkey per program path, with '#' for '\'.
            for app in key.enum_keys().filter_map(Result::ok) {
                if let Ok(app_key) = key.open_subkey(&app) {
                    uses.extend(read_use(&app_key, desktop_app_name(&app)));
                }
            }
        } else {
            // Store apps: one subkey per package family name.
            uses.extend(read_use(&key, packaged_app_name(&name)));
        }
    }
    uses
}

/// The raw `QUERY_USER_NOTIFICATION_STATE`, or `None` if the call failed.
pub fn notification_state() -> Option<i32> {
    let mut state = 0;
    // SAFETY: `state` is a valid out pointer.
    let result = unsafe { SHQueryUserNotificationState(&mut state) };
    (result >= 0).then_some(state)
}

fn read_use(key: &RegKey, app: String) -> Option<DeviceUse> {
    let last_start: u64 = key.get_value("LastUsedTimeStart").ok()?;
    let last_stop: u64 = key.get_value("LastUsedTimeStop").unwrap_or(0);
    Some(DeviceUse {
        app,
        // Windows writes 0 as the stop time while the device is in use.
        in_use: last_start != 0 && last_stop == 0,
        last_start,
        last_stop,
    })
}

/// `C:#Program Files#Zoom#bin#Zoom.exe` becomes `Zoom.exe`.
fn desktop_app_name(key: &str) -> String {
    key.rsplit('#').next().unwrap_or(key).to_string()
}

/// `Microsoft.WindowsCamera_8wekyb3d8bbwe` becomes `Microsoft.WindowsCamera`.
fn packaged_app_name(key: &str) -> String {
    key.split('_').next().unwrap_or(key).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_names() {
        assert_eq!(
            desktop_app_name(r"C:#Program Files#Zoom#bin#Zoom.exe"),
            "Zoom.exe"
        );
        assert_eq!(desktop_app_name("plain.exe"), "plain.exe");
        assert_eq!(
            packaged_app_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"),
            "Microsoft.WindowsCamera"
        );
    }

    #[test]
    fn snapshot_does_not_fail() {
        // The values depend on the machine; this only checks the calls work.
        let _ = snapshot();
        assert!(notification_state().is_some());
    }
}
