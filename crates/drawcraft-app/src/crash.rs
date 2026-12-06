//! Crash & diagnostic logging: installs a panic hook before the window opens so panics on any
//! thread (UI pass, control server, background threads) are written with a full backtrace to a
//! daily `crash-<day>.log` file and `desktop.log`, and keeps the latest summary for an in-app
//! error banner instead of letting the app vanish silently.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_DESKTOP_LOG_BYTES: u64 = 2 * 1024 * 1024;

static LAST_PANIC: Mutex<Option<String>> = Mutex::new(None);
static LOG_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Default directory for DrawCraft logs and crash recovery state.
pub fn default_state_dir() -> PathBuf {
    if let Ok(explicit) = std::env::var("DRAWCRAFT_LOG_DIR") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("DrawCraft")
            .join("logs");
    }
    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("DrawCraft").join("logs");
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_STATE_HOME") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("DrawCraft").join("logs");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("state")
                .join("DrawCraft")
                .join("logs");
        }
    }
    std::env::temp_dir().join("DrawCraft").join("logs")
}

/// Install the panic hook (idempotent) and configure `log_dir`.
/// Panics still forward to the previous hook so they reach stderr as usual.
pub fn install(log_dir: Option<PathBuf>) {
    *LOG_DIR.lock().unwrap_or_else(|e| e.into_inner()) = log_dir;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let msg = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic".to_string());
            let at = info
                .location()
                .map(|l| format!("{}:{}", l.file(), l.line()))
                .unwrap_or_else(|| "unknown".to_string());
            let thread = std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_string();
            let summary = format!("{msg} (at {at}, thread {thread})");
            *LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner()) = Some(summary.clone());
            write_crash_log(&summary);
            log_desktop("PANIC", &summary);
            prev(info);
        }));
    });
}

/// Record a non-panic fatal or recovered error to both `desktop.log` and `crash-<day>.log`.
pub fn record(msg: &str) {
    *LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner()) = Some(msg.to_string());
    write_crash_log(msg);
    log_desktop("ERROR", msg);
}

/// Take the most recent panic/error summary so the UI can display it once.
pub fn take_last() -> Option<String> {
    LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Path to today's crash log file, if disk logging is enabled.
pub fn log_path() -> Option<PathBuf> {
    let dir = LOG_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    let secs = unix_secs();
    Some(dir.join(format!("crash-{}.log", secs / 86_400)))
}

/// Path to the persistent `desktop.log` file, if disk logging is enabled.
pub fn desktop_log_path() -> Option<PathBuf> {
    let dir = LOG_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    Some(dir.join("desktop.log"))
}

/// Path to the emergency recovery scene file written when a frame panics.
pub fn recovery_path() -> Option<PathBuf> {
    let dir = LOG_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    Some(dir.join("recovery.drawcraft"))
}

/// Append a diagnostic line to `desktop.log`, rotating if it exceeds 2 MiB.
pub fn log_desktop(level: &str, message: &str) {
    let Some(path) = desktop_log_path() else {
        return;
    };
    ensure_parent_dir(&path);
    rotate_if_oversized(&path);
    let secs = unix_secs();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(
            f,
            "[{secs}] [{level}] [drawcraft v{} {}-{}] {message}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        );
    }
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn ensure_parent_dir(path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
}

fn rotate_if_oversized(path: &Path) {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() >= MAX_DESKTOP_LOG_BYTES {
            let prev = path.with_extension("prev.log");
            let _ = std::fs::rename(path, prev);
        }
    }
}

fn write_crash_log(summary: &str) {
    let Some(path) = log_path() else {
        return;
    };
    ensure_parent_dir(&path);
    let bt = std::backtrace::Backtrace::force_capture();
    let secs = unix_secs();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(
            f,
            "=== DrawCraft v{} ({}-{}) unix={secs} ===\n{summary}\n{bt}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        );
    }
}

#[cfg(test)]
pub(crate) static TEST_LOG_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_records_and_logs_worker_panics() {
        let _guard = TEST_LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("drawcraft-crash-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        install(Some(dir.clone()));
        let _ = take_last();
        let handle = std::thread::Builder::new()
            .name("drawcraft-test-worker".into())
            .spawn(|| panic!("boom in a worker"))
            .expect("spawn test worker");
        assert!(handle.join().is_err());
        let last = take_last().expect("recorded panic");
        assert!(
            last.contains("boom in a worker") && last.contains("drawcraft-test-worker"),
            "{last}"
        );
        let crash_text =
            std::fs::read_to_string(log_path().expect("log path")).expect("read crash log");
        assert!(crash_text.contains("boom in a worker"), "{crash_text}");
        let desktop_text = std::fs::read_to_string(desktop_log_path().expect("desktop log"))
            .expect("read desktop log");
        assert!(desktop_text.contains("PANIC"), "{desktop_text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
