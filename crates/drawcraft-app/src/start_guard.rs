//! Pre-window crash detection (`starting` lock sentinel).
//!
//! If a native graphics driver crashes while creating the GPU surface/window, the OS kills
//! the process before Rust panic hooks can run. Leaving a locked `starting` sentinel right
//! before opening the window and clearing it once the first frames render lets the next launch
//! detect the failed start and automatically step down from `wgpu` to `glow` (OpenGL).

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

const MARKER: &str = "starting";

static HELD: Mutex<Option<File>> = Mutex::new(None);

fn marker(dir: &Path) -> PathBuf {
    dir.join(MARKER)
}

/// Returns `true` if a previous launch created the sentinel and exited without opening its window.
pub fn last_start_failed(dir: &Path) -> bool {
    File::open(marker(dir))
        .is_ok_and(|mark| !matches!(mark.try_lock(), Err(TryLockError::WouldBlock)))
}

/// Create and lock the `starting` sentinel right before requesting the native window.
pub fn begin(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let Ok(mark) = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(marker(dir))
    else {
        return;
    };
    if mark.try_lock().is_ok() {
        *HELD.lock().unwrap_or_else(PoisonError::into_inner) = Some(mark);
    }
}

/// Release the lock without removing the file (used if a primary renderer returns `Err` cleanly
/// and we want to try fallback, or in tests).
pub fn release() {
    HELD.lock().unwrap_or_else(PoisonError::into_inner).take();
}

/// Clear the `starting` sentinel once the window has opened and presented frames cleanly.
pub fn opened(dir: &Path) {
    HELD.lock().unwrap_or_else(PoisonError::into_inner).take();
    let _ = std::fs::remove_file(marker(dir));
}

#[cfg(test)]
mod tests {
    use super::*;

    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    #[test]
    fn start_sentinel_detects_died_launch_and_clears_on_open() {
        let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let dir =
            std::env::temp_dir().join(format!("drawcraft-start-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!last_start_failed(&dir));
        begin(&dir);
        // While held by this process, another launch sees WouldBlock or Wait, not unlocked stale.
        release();
        assert!(last_start_failed(&dir));
        opened(&dir);
        assert!(!last_start_failed(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
