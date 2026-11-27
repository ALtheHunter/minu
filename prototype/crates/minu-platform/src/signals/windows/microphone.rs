//! Which apps are recording from a microphone (or playing sound) right now.
//!
//! Asks the Windows audio system (WASAPI) for the audio sessions on every
//! active device, and keeps the sessions that are running. This is live,
//! needs no permission, and covers every app that records through Windows:
//! call apps, browsers, voice recorders. It never touches the audio; it can
//! only read each session's current peak level, as the volume mixer does.

use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, EDataFlow, IAudioSessionControl2,
    IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{Interface, Result};

/// Names of the apps recording now. Empty if none, or if Windows has no
/// recording device.
pub(super) fn users() -> Vec<String> {
    super::com_init();
    let names = running_sessions(eCapture)
        .unwrap_or_default()
        .into_iter()
        .map(|(pid, _)| name(pid))
        .collect();
    super::unique(names)
}

/// Every running audio session, recording and playing, with its peak level.
pub(super) fn sessions() -> Vec<crate::signals::AudioSession> {
    super::com_init();
    let mut all = Vec::new();
    for (flow, recording) in [(eCapture, true), (eRender, false)] {
        for (pid, peak) in running_sessions(flow).unwrap_or_default() {
            all.push(crate::signals::AudioSession {
                app: name(pid),
                recording,
                peak,
            });
        }
    }
    all
}

fn name(pid: u32) -> String {
    match pid {
        // A session shared by several processes reports no single one.
        0 => "unknown app".to_string(),
        pid => super::process_name(pid),
    }
}

/// Process IDs with a running session in `flow` (0 when Windows cannot say
/// which process), with the session's current peak level (0.0 to 1.0, or
/// `None` if unknown). Our own process is left out.
fn running_sessions(flow: EDataFlow) -> Result<Vec<(u32, Option<f32>)>> {
    let own = std::process::id();
    let mut pids = Vec::new();
    // SAFETY: COM calls on interfaces we hold; COM is initialized by `users`.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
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
                let peak = session
                    .cast::<IAudioMeterInformation>()
                    .and_then(|meter| meter.GetPeakValue())
                    .ok();
                let Ok(session) = session.cast::<IAudioSessionControl2>() else {
                    pids.push((0, peak));
                    continue;
                };
                let pid = session.GetProcessId().unwrap_or(0);
                if pid != own {
                    pids.push((pid, peak));
                }
            }
        }
    }
    Ok(pids)
}
