//! The Debug settings section gate: animation tuning and experiments.
//!
//! Compiled out of release builds. A debug flag (`--debug`, or the deprecated
//! `--debug-animation`) unlocks the section for the run.

#[cfg(debug_assertions)]
static UNLOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Unlocks the Debug section for this run; a no-op in release builds.
#[cfg(debug_assertions)]
pub fn unlock() {
    UNLOCKED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Unlocks the Debug section for this run; a no-op in release builds.
#[cfg(not(debug_assertions))]
pub fn unlock() {}

/// Whether a debug flag unlocked the section this run.
#[cfg(debug_assertions)]
pub fn unlocked() -> bool {
    UNLOCKED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether a debug flag unlocked the section this run.
#[cfg(not(debug_assertions))]
pub fn unlocked() -> bool {
    false
}
