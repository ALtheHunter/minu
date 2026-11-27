//! Windows quiet-time signals.

mod camera;
mod history;
mod microphone;

pub use history::{DeviceUse, device_uses};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::PWSTR;
use windows_sys::Win32::UI::Shell::{
    QUNS_APP, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    SHQueryUserNotificationState,
};

use super::{Fullscreen, QuietSignals};

/// Every running audio session, recording and playing, with its peak level.
pub fn audio_sessions() -> Vec<super::AudioSession> {
    microphone::sessions()
}

pub(super) fn snapshot() -> QuietSignals {
    QuietSignals {
        microphone: microphone::users(),
        camera: camera::users(),
        fullscreen: match notification_state() {
            Some(QUNS_BUSY) | Some(QUNS_APP) => Some(Fullscreen::App),
            Some(QUNS_RUNNING_D3D_FULL_SCREEN) => Some(Fullscreen::Game),
            Some(QUNS_PRESENTATION_MODE) => Some(Fullscreen::Presentation),
            _ => None,
        },
    }
}

/// The raw `QUERY_USER_NOTIFICATION_STATE`, or `None` if the call failed.
pub fn notification_state() -> Option<i32> {
    let mut state = 0;
    // SAFETY: `state` is a valid out pointer.
    let result = unsafe { SHQueryUserNotificationState(&mut state) };
    (result >= 0).then_some(state)
}

/// Makes COM usable on the current thread, once per thread.
fn com_init() {
    thread_local! {
        // SAFETY: plain COM initialization. If the thread already uses a
        // different COM mode (as Tauri's main thread does), COM stays usable.
        static INIT: () = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        };
    }
    INIT.with(|_| {});
}

/// The program file name of a process, such as `Teams.exe`.
fn process_name(pid: u32) -> String {
    let unknown = || format!("process {pid}");
    // SAFETY: the handle is checked and closed; the buffer outlives the call.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return unknown();
        };
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        if result.is_err() {
            return unknown();
        }
        let path = String::from_utf16_lossy(&buffer[..len as usize]);
        path.rsplit('\\').next().unwrap_or(&path).to_string()
    }
}

/// Sorts names and removes repeats (one app often has several sessions).
fn unique(mut names: Vec<String>) -> Vec<String> {
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_does_not_fail() {
        // The values depend on the machine; this only checks the calls work.
        let _ = snapshot();
        assert!(notification_state().is_some());
    }

    #[test]
    fn own_process_name() {
        let name = process_name(std::process::id());
        assert!(name.to_lowercase().ends_with(".exe"), "{name}");
    }

    #[test]
    fn unique_names() {
        let names = vec!["Teams.exe".into(), "chrome.exe".into(), "teams.exe".into()];
        assert_eq!(unique(names), ["chrome.exe", "Teams.exe"]);
    }
}
