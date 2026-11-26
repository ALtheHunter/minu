//! Which apps are recording from a microphone right now.
//!
//! Asks the Windows audio system (WASAPI) for the audio sessions on every
//! active recording device, and keeps the sessions that are running. This is
//! live, needs no permission, and covers every app that records through
//! Windows: call apps, browsers, voice recorders. It never touches the audio.

use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{Interface, Result};

/// Names of the apps recording now. Empty if none, or if Windows has no
/// recording device.
pub(super) fn users() -> Vec<String> {
    super::com_init();
    let names = recording_processes()
        .unwrap_or_default()
        .into_iter()
        .map(|pid| match pid {
            // A session shared by several processes reports no single one.
            0 => "unknown app".to_string(),
            pid => super::process_name(pid),
        })
        .collect();
    super::unique(names)
}

/// Process IDs with a running recording session (0 when Windows cannot say
/// which process). Our own process is left out.
fn recording_processes() -> Result<Vec<u32>> {
    let own = std::process::id();
    let mut pids = Vec::new();
    // SAFETY: COM calls on interfaces we hold; COM is initialized by `users`.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for d in 0..devices.GetCount()? {
            let Ok(device) = devices.Item(d) else {
                continue;
            };
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(sessions) = manager.GetSessionEnumerator() else {
                continue;
            };
            for s in 0..sessions.GetCount()? {
                let Ok(session) = sessions.GetSession(s) else {
                    continue;
                };
                if !matches!(session.GetState(), Ok(state) if state == AudioSessionStateActive) {
                    continue;
                }
                let Ok(session) = session.cast::<IAudioSessionControl2>() else {
                    pids.push(0);
                    continue;
                };
                let pid = session.GetProcessId().unwrap_or(0);
                if pid != own {
                    pids.push(pid);
                }
            }
        }
    }
    Ok(pids)
}
