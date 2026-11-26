//! Idle detection probe. Used by hand and by the Linux CI tests.
//!
//! ```text
//! idle_probe [watch] [--seconds N] [--threshold-ms N] [--backend NAME]
//!     Print the backend, then the idle time twice a second.
//!
//! idle_probe check [--threshold-ms N] [--backend NAME] [--input-cmd CMD] [--inject] [--grow-only]
//!     Self test. Waits until the idle time passes twice the threshold,
//!     then simulates input (run CMD, or with --inject on Windows, move the
//!     mouse by one pixel and back) and checks that the idle time drops.
//!     With --grow-only, it stops after the first part (for systems where we
//!     cannot simulate input). Exit code 0 means pass.
//!
//! idle_probe globals
//!     Linux Wayland: list the compositor's globals and versions.
//! ```
//!
//! Backend names: windows, macos, wayland, gnome-mutter, freedesktop, x11.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use minu_platform::idle::{Backend, IdleMonitor};

struct Options {
    mode: String,
    seconds: u64,
    threshold: Duration,
    backend: Option<Backend>,
    input_cmd: Option<String>,
    inject: bool,
    grow_only: bool,
}

fn parse() -> Result<Options, String> {
    let mut args = std::env::args().skip(1).peekable();
    let mut options = Options {
        mode: "watch".into(),
        seconds: 10,
        threshold: Duration::from_millis(1000),
        backend: None,
        input_cmd: None,
        inject: false,
        grow_only: false,
    };
    if let Some(first) = args.peek()
        && !first.starts_with("--")
    {
        options.mode = args.next().unwrap_or_default();
    }
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--seconds" => options.seconds = value()?.parse().map_err(|e| format!("{e}"))?,
            "--threshold-ms" => {
                options.threshold =
                    Duration::from_millis(value()?.parse().map_err(|e| format!("{e}"))?)
            }
            "--backend" => {
                let name = value()?;
                options.backend =
                    Some(Backend::from_name(&name).ok_or(format!("unknown backend {name}"))?);
            }
            "--input-cmd" => options.input_cmd = Some(value()?),
            "--inject" => options.inject = true,
            "--grow-only" => options.grow_only = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(options)
}

fn open(options: &Options) -> Result<IdleMonitor, String> {
    let monitor = match options.backend {
        Some(backend) => IdleMonitor::with_backend(backend, options.threshold),
        None => IdleMonitor::new(options.threshold),
    }
    .map_err(|e| e.to_string())?;
    let details = monitor.details();
    println!(
        "backend: {}{}",
        monitor.backend().name(),
        if details.is_empty() {
            String::new()
        } else {
            format!(" ({details})")
        }
    );
    Ok(monitor)
}

fn watch(options: &Options) -> Result<(), String> {
    let monitor = open(options)?;
    let end = Instant::now() + Duration::from_secs(options.seconds);
    while Instant::now() < end {
        match monitor.idle_time() {
            Ok(idle) => println!("idle: {:>8.1} s", idle.as_secs_f64()),
            Err(e) => println!("error: {e}"),
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}

fn check(options: &Options) -> Result<(), String> {
    let monitor = open(options)?;
    let target = options.threshold * 2;

    // 1. Without input, the idle time must grow past twice the threshold.
    let deadline = Instant::now() + target + Duration::from_secs(10);
    let before = loop {
        let idle = monitor.idle_time().map_err(|e| e.to_string())?;
        if idle >= target {
            break idle;
        }
        if Instant::now() > deadline {
            return Err(format!(
                "idle time stayed at {:.1} s; expected at least {:.1} s (was there input?)",
                idle.as_secs_f64(),
                target.as_secs_f64()
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    println!(
        "ok: idle time grew to {:.1} s without input",
        before.as_secs_f64()
    );
    if options.grow_only {
        return Ok(());
    }

    // 2. After simulated input, the idle time must drop below the threshold.
    let input_at = Instant::now();
    simulate_input(options)?;
    let deadline = input_at + Duration::from_secs(5);
    loop {
        let idle = monitor.idle_time().map_err(|e| e.to_string())?;
        if idle < options.threshold {
            println!(
                "ok: idle time dropped to {:.1} s, {} ms after the input",
                idle.as_secs_f64(),
                input_at.elapsed().as_millis()
            );
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(format!(
                "idle time is still {:.1} s after the input",
                idle.as_secs_f64()
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn simulate_input(options: &Options) -> Result<(), String> {
    if let Some(cmd) = &options.input_cmd {
        let shell = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("sh", "-c")
        };
        let status = std::process::Command::new(shell.0)
            .args([shell.1, cmd])
            .status()
            .map_err(|e| format!("cannot run input command: {e}"))?;
        if !status.success() {
            return Err(format!("input command failed: {status}"));
        }
        return Ok(());
    }
    if options.inject {
        return inject_mouse_nudge();
    }
    Err("check needs --input-cmd CMD or --inject".into())
}

#[cfg(windows)]
fn inject_mouse_nudge() -> Result<(), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
    };
    let nudge = |dx| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy: 0,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [nudge(1), nudge(-1)];
    // SAFETY: valid array of INPUT structures with the correct size.
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err("SendInput failed".into())
    }
}

#[cfg(not(windows))]
fn inject_mouse_nudge() -> Result<(), String> {
    Err("--inject works on Windows only; use --input-cmd".into())
}

fn globals() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        for (interface, version) in
            minu_platform::idle::wayland_globals().map_err(|e| e.to_string())?
        {
            println!("{interface} v{version}");
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("globals works on Linux Wayland only".into())
    }
}

fn main() -> ExitCode {
    let result = parse().and_then(|options| match options.mode.as_str() {
        "watch" => watch(&options),
        "check" => check(&options),
        "globals" => globals(),
        other => Err(format!("unknown mode {other}")),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("FAIL: {e}");
            ExitCode::FAILURE
        }
    }
}
