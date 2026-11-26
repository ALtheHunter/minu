//! A tiny event log for the measurements: one line per event, with the Unix
//! time in milliseconds and the time since start. Written to the file named
//! by `MINU_LOG`, or to `minu-prototype.log` in the temp folder.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

struct Log {
    file: Option<File>,
    started: Instant,
}

static LOG: OnceLock<Mutex<Log>> = OnceLock::new();

/// Opens the log. Call first thing in `main`.
pub fn init() -> PathBuf {
    let path = std::env::var_os("MINU_LOG")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("minu-prototype.log"));
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok();
    let _ = LOG.set(Mutex::new(Log {
        file,
        started: Instant::now(),
    }));
    path
}

pub fn epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

pub fn write(message: impl AsRef<str>) {
    let Some(log) = LOG.get() else { return };
    let Ok(mut log) = log.lock() else { return };
    let line = format!(
        "{} +{}ms {}\n",
        epoch_ms(),
        log.started.elapsed().as_millis(),
        message.as_ref()
    );
    eprint!("{line}");
    if let Some(file) = log.file.as_mut() {
        let _ = file.write_all(line.as_bytes());
    }
}
