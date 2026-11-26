//! Which apps are using a camera right now.
//!
//! Uses the Media Foundation sensor activity monitor (Windows 10 1703 and
//! later). Windows calls us back whenever camera use changes, with every
//! process that is streaming. The monitor starts on the first check, on its
//! own thread, so the tray app loads Media Foundation only once a break is due.

use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::thread;

use windows::Win32::Media::MediaFoundation::{
    IMFSensorActivitiesReport, IMFSensorActivitiesReportCallback,
    IMFSensorActivitiesReportCallback_Impl, MF_VERSION, MFCreateSensorActivityMonitor,
    MFSTARTUP_LITE, MFStartup,
};
use windows_core::{Ref, Result, implement};

/// Process IDs streaming from a camera, from the latest report.
static STREAMING: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// Whether the monitor started.
static STARTED: OnceLock<bool> = OnceLock::new();

/// Names of the apps using a camera now. Empty if none, or if the monitor
/// could not start.
pub(super) fn users() -> Vec<String> {
    if !*STARTED.get_or_init(start) {
        return Vec::new();
    }
    let pids = STREAMING.lock().map(|p| p.clone()).unwrap_or_default();
    let names = pids.into_iter().map(super::process_name).collect();
    super::unique(names)
}

/// Starts the monitor on a thread that keeps it alive for the app's lifetime.
fn start() -> bool {
    let (sender, receiver) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("minu-camera-monitor".into())
        .spawn(move || {
            super::com_init();
            // SAFETY: Media Foundation calls with a callback object we own.
            let monitor = unsafe {
                MFStartup(MF_VERSION, MFSTARTUP_LITE).and_then(|()| {
                    let callback: IMFSensorActivitiesReportCallback = Reporter.into();
                    let monitor = MFCreateSensorActivityMonitor(&callback)?;
                    monitor.Start()?;
                    Ok(monitor)
                })
            };
            let started = monitor.is_ok();
            let _ = sender.send(started);
            if started {
                // Keep `monitor` alive; Windows calls `Reporter` on its own threads.
                loop {
                    thread::park();
                }
            }
        });
    spawned.is_ok() && receiver.recv().unwrap_or(false)
}

#[implement(IMFSensorActivitiesReportCallback)]
struct Reporter;

impl IMFSensorActivitiesReportCallback_Impl for Reporter_Impl {
    fn OnActivitiesReport(&self, report: Ref<IMFSensorActivitiesReport>) -> Result<()> {
        let report = report.ok()?;
        let mut pids = Vec::new();
        // SAFETY: COM calls on the report Windows hands us for this call.
        unsafe {
            for d in 0..report.GetCount()? {
                let device = report.GetActivityReport(d)?;
                for p in 0..device.GetProcessCount()? {
                    let process = device.GetProcessActivity(p)?;
                    if process.GetStreamingState()?.as_bool() {
                        pids.push(process.GetProcessId()?);
                    }
                }
            }
        }
        if let Ok(mut streaming) = STREAMING.lock() {
            *streaming = pids;
        }
        Ok(())
    }
}
