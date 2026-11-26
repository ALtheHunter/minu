//! Past microphone and camera use, from the registry keys behind the
//! Windows privacy settings ("Recent activity").
//!
//! Only for the probe's `history` view. Do not use it to decide whether a
//! device is in use now: newer Windows 11 builds stopped updating these
//! keys, so a call can be going on while the registry still shows a
//! months-old record. The live checks are in `microphone.rs` and `camera.rs`.

use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const CONSENT_STORE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

/// One app's record of using a device (microphone or camera).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceUse {
    /// A short app name, such as `Teams.exe` or `Microsoft.WindowsCamera`.
    pub app: String,
    /// True if the record says the app has not stopped yet.
    pub in_use: bool,
    /// When the app last started using the device (Windows FILETIME).
    pub last_start: u64,
    /// When the app last stopped (Windows FILETIME), or 0.
    pub last_stop: u64,
}

/// Every app on record for `capability` ("microphone" or "webcam").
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

fn read_use(key: &RegKey, app: String) -> Option<DeviceUse> {
    let last_start: u64 = key.get_value("LastUsedTimeStart").ok()?;
    let last_stop: u64 = key.get_value("LastUsedTimeStop").unwrap_or(0);
    Some(DeviceUse {
        app,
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
}
