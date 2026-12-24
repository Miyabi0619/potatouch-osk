//! A small log of what the text service did, for finding where typed text
//! stops. It never records the text itself, only its length.
//!
//! The log is `%LOCALAPPDATA%\potatouch\trace\tip.log`. It is started over
//! once it grows past a limit. Apps that may not write there (sandboxed apps)
//! simply leave no log.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const LIMIT_BYTES: u64 = 512 * 1024;

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(base)
            .join("potatouch")
            .join("trace")
            .join("tip.log"),
    )
}

fn app_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "?".to_owned())
}

/// Appends one line. Failures are ignored: the log must never get in the way.
pub fn line(message: &str) {
    let Some(path) = path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let truncate = fs::metadata(&path).is_ok_and(|meta| meta.len() > LIMIT_BYTES);
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(!truncate)
        .truncate(truncate)
        .open(&path);
    let Ok(mut file) = file else {
        return;
    };
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_millis())
        .unwrap_or(0);
    let _ = writeln!(
        file,
        "{millis} {} pid={} {:?} {message}",
        app_name(),
        std::process::id(),
        std::thread::current().id()
    );
}
