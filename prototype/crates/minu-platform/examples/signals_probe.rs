//! Quiet-time signals probe.
//!
//! ```text
//! signals_probe [--seconds N]
//!     Print the signals now, then every change for N seconds (default 0).
//! signals_probe history
//!     Windows: list every app that has used the microphone or camera,
//!     with the time of its last use. Shows that the registry is readable.
//! ```

use std::time::{Duration, Instant};

use minu_platform::signals;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !signals::supported() {
        println!("quiet-time signals are not implemented on this platform in the prototype");
        return;
    }
    if args.first().map(String::as_str) == Some("history") {
        history();
        return;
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
                "IN USE NOW".to_string()
            } else {
                format!("last used {}", ago(u.last_start))
            };
            println!("  {:<40} {state}", u.app);
        }
    }
}

#[cfg(not(windows))]
fn history() {}
