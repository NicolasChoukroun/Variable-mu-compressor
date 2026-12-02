//! **The session**: what one run of the host process remembers, shared by every
//! instance in it and by the panel that asks.
//!
//! A session starts when the process loads Variable MU and ends when it quits — a
//! DAW session, or one run of the standalone. Closing and reopening an editor does
//! not start a new one, so the panel's once-per-session update notice and the
//! reminder's ten-minute clock survive it.
//!
//! The reminder mutes the output while it is on screen. The mute is process-wide;
//! the DSP does not read it. Each shell reads [`muted`] once per block and ramps its
//! output gain to it, so it neither clicks on nor off.
//!
//! That split is deliberate: reading a process-wide flag inside the DSP would make
//! every audio test depend on one test's timing.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

use crate::license;

/// How long an unregistered copy plays between two reminders.
pub const NAG_INTERVAL_MS: u64 = 10 * 60 * 1000;

static START: OnceLock<Instant> = OnceLock::new();
static UPDATE_CHECKED: AtomicBool = AtomicBool::new(false);
static NAG_LAST_MS: AtomicU64 = AtomicU64::new(0);
static MUTED: AtomicBool = AtomicBool::new(false);
static LICENSED: AtomicBool = AtomicBool::new(false);
/// Whether the licence on disk has been looked at yet. Without this the very first
/// ask would answer "unregistered" for a registered copy, and the panel would flash
/// the reminder.
static LICENCE_READ: AtomicBool = AtomicBool::new(false);

/// Start the session clock (idempotent). Shells call it when the product loads, so
/// the first reminder is ten minutes after that, not after the first editor opens.
pub fn begin() {
    let _ = START.get_or_init(Instant::now);
}

/// Milliseconds since the session began.
pub fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Whether this session has already looked for a newer version.
pub fn update_checked() -> bool {
    UPDATE_CHECKED.load(Ordering::Relaxed)
}

/// Record that the update check ran (shown or not): once per session.
pub fn mark_update_checked() {
    UPDATE_CHECKED.store(true, Ordering::Relaxed);
}

/// Milliseconds since the last reminder was dismissed (or since the session began).
pub fn nag_elapsed_ms() -> u64 {
    now_ms().saturating_sub(NAG_LAST_MS.load(Ordering::Relaxed))
}

/// The reminder appeared (`true`: mute) or was dismissed (`false`: unmute, and the
/// next one is a full interval away).
pub fn nag(on: bool) {
    if !on {
        NAG_LAST_MS.store(now_ms(), Ordering::Relaxed);
    }
    MUTED.store(on, Ordering::Release);
}

/// Whether the output is muted by the reminder. Read once per block.
#[inline]
pub fn muted() -> bool {
    MUTED.load(Ordering::Acquire)
}

/// Whether this copy is registered. Reads the licence once per process.
pub fn licensed() -> bool {
    if !LICENCE_READ.swap(true, Ordering::AcqRel) {
        LICENSED.store(license::current().is_some(), Ordering::Release);
    }
    LICENSED.load(Ordering::Acquire)
}

/// Record what the licence check found (after a registration or a removal).
pub fn set_licensed(on: bool) {
    LICENCE_READ.store(true, Ordering::Release);
    LICENSED.store(on, Ordering::Release);
    if on {
        // A registered copy is never muted: if the reminder was up when the key was
        // entered, the sound comes back at once.
        MUTED.store(false, Ordering::Release);
    }
}

/// The panel's view of the session, as JSON for the bridge to hand over.
pub fn json() -> String {
    format!(
        "{{\"updateChecked\":{},\"nagElapsedMs\":{},\"nagIntervalMs\":{}}}",
        update_checked(),
        nag_elapsed_ms(),
        NAG_INTERVAL_MS
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// These tests share process-wide flags, so they must not run at the same time
    /// as each other (the rest of the suite never touches them).
    static LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn a_dismissed_reminder_restarts_the_clock() {
        let _g = LOCK.lock();
        begin();
        nag(true);
        assert!(muted());
        std::thread::sleep(std::time::Duration::from_millis(5));
        nag(false);
        assert!(!muted());
        // the clock was reset on dismissal, so almost nothing has elapsed
        assert!(nag_elapsed_ms() < 1_000);
    }

    #[test]
    fn the_json_carries_the_three_numbers_the_panel_asks_for() {
        let _g = LOCK.lock();
        begin();
        let j = json();
        assert!(j.contains("\"updateChecked\":"), "{j}");
        assert!(
            j.contains(&format!("\"nagIntervalMs\":{NAG_INTERVAL_MS}")),
            "{j}"
        );
        assert!(j.contains("\"nagElapsedMs\":"), "{j}");
    }
}
