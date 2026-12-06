//! Panic-isolation guard around engine commands and batch operations.

use std::panic::{catch_unwind, AssertUnwindSafe};

/// Runs `f` inside `catch_unwind`, converting any panic payload into an `Err(String)`
/// instead of tearing down the host process.
pub fn run_guarded<F, T>(f: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String>,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "internal panic".to_string());
            Err(format!("command panicked: {msg}"))
        }
    }
}
