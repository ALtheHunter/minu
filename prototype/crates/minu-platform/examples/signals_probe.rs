//! Quiet-time signals probe.
//!
//! ```text
//! signals_probe [--seconds N]
//!     Print the signals now, then every change for N seconds (default 0).
//! signals_probe history
//!     Windows: list the apps that the registry says have used the
//!     microphone or camera. Newer Windows 11 builds stopped updating it.
//! signals_probe record N
//!     Windows: keep the default microphone open for N seconds (default 10),
//!     without reading the audio, to test detection from another process.
//! signals_probe audio N
//!     Windows: every second for N seconds (default 120), list the apps
//!     recording and playing sound, with their peak level (0 to 100).
//!     Shows whether an app that holds the microphone is really in a call.
//! ```

use std::time::{Duration, Instant};

use minu_platform::signals;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !signals::supported() {
        println!("quiet-time signals are not implemented on this platform in the prototype");
        return;
    }
    match args.first().map(String::as_str) {
        Some("history") => return history(),
        Some("record") => {
            let seconds = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(10);
            return record(seconds);
        }
        Some("audio") => {
            let seconds = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(120);
            return audio(seconds);
        }
        _ => {}
    }
    let seconds: u64 = match args.as_slice() {
        [flag, n] if flag == "--seconds" => n.parse().unwrap_or(0),
        _ => 0,
    };

    let started = Instant::now();
    let mut last = signals::snapshot();
    print(&last, started);
    while started.elapsed() < Duration::from_secs(seconds) {
        std::thread::sleep(Duration::from_millis(500));
        let now = signals::snapshot();
        if now != last {
            print(&now, started);
            last = now;
        }
    }
}

fn print(s: &signals::QuietSignals, started: Instant) {
    println!(
        "[{:>5.1} s] quiet={} microphone={:?} camera={:?} fullscreen={:?}",
        started.elapsed().as_secs_f64(),
        s.is_quiet(),
        s.microphone,
        s.camera,
        s.fullscreen
    );
}

#[cfg(windows)]
fn history() {
    use std::time::{SystemTime, UNIX_EPOCH};

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // FILETIME counts 100 ns steps since 1601-01-01.
    let ago = |filetime: u64| {
        let unix = (filetime / 10_000_000).saturating_sub(11_644_473_600);
        let minutes = now.saturating_sub(unix) / 60;
        if minutes < 120 {
            format!("{minutes} min ago")
        } else {
            format!("{} h ago", minutes / 60)
        }
    };
    println!("notification state: {:?}", signals::notification_state());
    for capability in ["microphone", "webcam"] {
        let mut uses = signals::device_uses(capability);
        uses.sort_by_key(|u| std::cmp::Reverse(u.last_start));
        println!("{capability}: {} apps on record", uses.len());
        for u in uses.iter().take(8) {
            let state = if u.in_use {
                "IN USE (by the record)".to_string()
            } else {
                format!("last used {}", ago(u.last_start))
            };
            println!("  {:<40} {state}", u.app);
        }
    }
}

#[cfg(not(windows))]
fn history() {}

/// Prints the running audio sessions every second.
#[cfg(windows)]
fn audio(seconds: u64) {
    let started = Instant::now();
    println!("time   recording (peak 0-100)           | playing (peak 0-100)");
    while started.elapsed() < Duration::from_secs(seconds) {
        let sessions = signals::audio_sessions();
        let list = |recording: bool| {
            let items: Vec<String> = sessions
                .iter()
                .filter(|s| s.recording == recording)
                .map(|s| {
                    let app = s.app.strip_suffix(".exe").unwrap_or(&s.app);
                    match s.peak {
                        Some(peak) => format!("{app} {:.0}", peak * 100.0),
                        None => format!("{app} ?"),
                    }
                })
                .collect();
            if items.is_empty() {
                "-".to_string()
            } else {
                items.join(", ")
            }
        };
        println!(
            "{:>4} s  {:<32} | {}",
            started.elapsed().as_secs(),
            list(true),
            list(false)
        );
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(not(windows))]
fn audio(_seconds: u64) {}

/// Opens the default microphone in shared mode for `seconds`, so Windows
/// sees a running recording session. The audio is never read.
#[cfg(windows)]
fn record(seconds: u64) {
    use windows::Win32::Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
        eConsole,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    };

    // SAFETY: plain COM calls; the format is freed after use.
    let result: windows::core::Result<()> = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        (|| {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eCapture, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, format, None);
            CoTaskMemFree(Some(format as *const _));
            init?;
            client.Start()?;
            println!(
                "recording session open for {seconds} s (pid {})",
                std::process::id()
            );
            std::thread::sleep(Duration::from_secs(seconds));
            client.Stop()?;
            Ok(())
        })()
    };
    match result {
        Ok(()) => println!("recording session closed"),
        Err(error) => println!("could not open the microphone: {error}"),
    }
}

#[cfg(not(windows))]
fn record(_seconds: u64) {}
