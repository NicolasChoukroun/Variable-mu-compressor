//! **The values the audio thread actually runs on.**
//!
//! Behind a host, [`KuParams`] is normally the truth: the host stores a value and the
//! DSP reads it back. That breaks in one specific way, and it broke the product in
//! Cubase.
//!
//! ## The failure this exists for
//!
//! nih-plug's VST3 GUI write path (`raw_set_parameter_normalized`) forwards an edit to
//! the host with `performEdit`, but it only writes the value into the plug-in's own
//! `FloatParam` **when the host is not processing audio**:
//!
//! ```text
//! if !self.inner.is_processing.load(Ordering::SeqCst) {
//!     self.inner.set_normalized_value_by_hash(...);
//! }
//! handler.perform_edit(hash, normalized);
//! ```
//!
//! So while a host is streaming audio, the parameter object keeps its old value and the
//! plug-in is relying on the host to send the edit back through the process call's
//! parameter queue. Cubase does not do that for an edit made in the plug-in's own
//! window: the value reaches Cubase's parameter model, and nothing ever reaches the
//! processor. The result is exactly what the owner reported — music plays, the valve
//! lights (the meters are published from the block, so the page and the IPC are fine),
//! both gain-reduction needles sit at **0.0**, and the knob reads 0 % again when the
//! window is reopened, because the parameters the panel is drawn from never moved.
//!
//! ## What this does instead
//!
//! The mirror is a [`Store`] the DSP reads. The page writes into it directly, so a knob
//! takes effect on the next block whatever the host does with `performEdit`. The host
//! is still told about every edit, so automation lanes and the host's own model stay
//! right.
//!
//! The host is not ignored: its values are compared with the ones it reported last
//! time, and **any value the host has moved is adopted**. That is what carries
//! automation, a preset, a session restored at load, and an edit made in the host's
//! own generic controls — none of which come through the page. Comparing rather than
//! listening for a change callback is deliberate: a change callback only exists while
//! an editor is open, and automation must work with the window shut.
//!
//! One rule keeps the two owners from fighting: a field the host has changed since the
//! last block wins, and a field it has not changed leaves the page's value alone. A
//! host echo of our own edit is a change to the value we already hold, so it is a
//! no-op; a genuine automation move overwrites a pending knob drag, which is what the
//! host asked for.

use std::sync::Arc;

use parking_lot::Mutex;
use variablemu_engine::Params as EngineParams;

use crate::values::{PanelState, Store, Values};

/// The page's writes plus the host's, resolved into the values the DSP uses.
pub struct PanelMirror {
    /// The authoritative values, as atomics: the audio thread reads them and never
    /// waits on the GUI thread.
    store: Store,
    /// What the host reported the last time it was consulted. `None` until the first
    /// look, when every host value is taken as the starting point.
    host: Mutex<Option<Values>>,
}

impl Default for PanelMirror {
    fn default() -> Self {
        Self::new()
    }
}

impl PanelMirror {
    pub fn new() -> Self {
        Self {
            store: Store::new(),
            host: Mutex::new(None),
        }
    }

    /// The store the mirror owns, for a shell that wants it directly.
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// **A write from the page.** Kept here first, so the DSP uses it on the next
    /// block even if the host never echoes it back. Returns the value kept, clamped
    /// and snapped exactly as a host would store it.
    pub fn write(&self, id: &str, value: f64) -> Option<f32> {
        self.store.set_value(id, value)
    }

    /// A value by the panel's id, as the audio thread is using it.
    pub fn get_value(&self, id: &str) -> Option<f32> {
        self.store.get_value(id)
    }

    /// **The DSP's view.** Adopt anything the host has moved since the last call,
    /// then hand back the values the engine should run with.
    ///
    /// Never waits: this runs on the audio thread, so if the GUI thread is in the
    /// middle of [`PanelMirror::sync_host`] the host's changes are simply picked up on
    /// the next block. The page's own writes are already in the store and are never
    /// delayed by that.
    pub fn engine_params(&self, host: Values) -> EngineParams {
        if let Some(mut seen) = self.host.try_lock() {
            self.adopt(&mut seen, host);
        }
        self.store.engine_params()
    }

    /// Take the host's snapshot without building engine parameters. Used on
    /// `initialize`, where a restored session must land before the first block.
    pub fn sync_host(&self, host: Values) {
        let mut seen = self.host.lock();
        self.adopt(&mut seen, host);
    }

    /// **Take every value the host holds, changed or not.**
    ///
    /// A preset or a state restore replaces the whole set at once, and a patch is
    /// allowed to put a control back on the number it already had — which a
    /// change-detecting adoption would not see, leaving a page edit in force where the
    /// preset asked for something else. Call this on the host's own "all values
    /// changed" signal, and only there: it is not sent while a knob is being dragged,
    /// so it cannot fight the hand.
    pub fn adopt_all(&self, host: Values) {
        let mut seen = self.host.lock();
        *seen = None;
        self.adopt(&mut seen, host);
    }

    /// The panel's state, after picking up anything the host has moved. The GUI thread
    /// may block here: it is about to draw, and one block of staleness on an automated
    /// knob is not worth a lock-free dance.
    pub fn sync_and_json(&self, host: Values) -> serde_json::Value {
        self.sync_host(host);
        self.store.to_json()
    }

    /// Adopt every field the host has moved since `seen`.
    fn adopt(&self, seen: &mut Option<Values>, host: Values) {
        // The first look is a restore or a fresh instance: the host's values are the
        // truth, including the defaults of a plug-in that has never been touched.
        let first = seen.is_none();
        let last = seen.unwrap_or_default();

        // Each arm is a field the page can also write, by the id the page uses. A
        // value the host has not moved is left to the page.
        let adopt = |id: &str, host_v: f32, last_v: f32| {
            if first || host_v != last_v {
                let _ = self.store.set_value(id, host_v as f64);
            }
        };
        adopt("input", host.input, last.input);
        adopt("thresh", host.threshold, last.threshold);
        adopt("attack", host.attack, last.attack);
        adopt("output", host.output, last.output);
        adopt("link", host.link, last.link);
        adopt("valve", host.valve_drive, last.valve_drive);
        adopt("recovery", host.recovery as f32, last.recovery as f32);
        adopt("tube", host.tube as f32, last.tube as f32);
        adopt("limit", bool_to_f32(host.limit), bool_to_f32(last.limit));
        adopt("schp", bool_to_f32(host.sc_hp), bool_to_f32(last.sc_hp));
        adopt("power", bool_to_f32(host.power), bool_to_f32(last.power));

        *seen = Some(host);
    }
}

impl PanelState for PanelMirror {
    fn to_json(&self) -> serde_json::Value {
        self.store.to_json()
    }

    fn get_value(&self, id: &str) -> Option<f32> {
        self.store.get_value(id)
    }
}

#[inline]
fn bool_to_f32(on: bool) -> f32 {
    if on {
        1.0
    } else {
        0.0
    }
}

/// A mirror shared between the audio thread and the editor.
pub type SharedMirror = Arc<PanelMirror>;

#[cfg(test)]
mod tests {
    use super::*;
    use variablemu_engine::Mode;

    /// The defaults the host reports for a plug-in nobody has touched.
    fn host_defaults() -> Values {
        Values::default()
    }

    /// A percentage becomes a fraction in the engine (`thresh × 0.01`), so 20 % is
    /// 0.19999999 in `f32`. Compare within a step, never bit-for-bit.
    #[track_caller]
    fn close(got: f32, want: f32) {
        assert!((got - want).abs() < 1e-6, "{got} is not {want}");
    }

    /// **The Cubase failure, as a test.** The page writes 100 % compression; the host
    /// never echoes it back, so the host's snapshot still says 0 %. The engine must
    /// nevertheless run at 100 %, because that is what the converter heard.
    #[test]
    fn a_page_write_reaches_the_engine_when_the_host_never_echoes_it() {
        let m = PanelMirror::new();
        // Primed with the host's defaults, then the page turns Compression up.
        m.sync_host(host_defaults());
        close(m.engine_params(host_defaults()).compression, 0.0);

        assert_eq!(m.write("thresh", 100.0), Some(100.0));
        // The host still reports 0 %: it never applied the edit to the processor.
        let p = m.engine_params(host_defaults());
        close(p.compression, 1.0);
    }

    /// A write in plain units is clamped and snapped before it reaches the engine, so
    /// the page cannot get a value past the parameter's own range.
    #[test]
    fn a_page_write_is_clamped_like_a_host_would() {
        let m = PanelMirror::new();
        m.sync_host(host_defaults());
        assert_eq!(m.write("input", 99.0), Some(12.0));
        assert_eq!(m.write("thresh", -5.0), Some(0.0));
        assert_eq!(m.write("valve", 1_000.0), Some(100.0));
        let p = m.engine_params(host_defaults());
        assert_eq!(p.input_db, 12.0);
        close(p.compression, 0.0);
        assert_eq!(p.valve_drive, 1.0);
    }

    /// Automation still reaches the engine with no editor open: the host's value
    /// changed, so it wins over whatever the page left behind.
    #[test]
    fn the_host_automation_wins_over_a_stale_page_value() {
        let m = PanelMirror::new();
        m.sync_host(host_defaults());
        let _ = m.write("thresh", 20.0);
        close(m.engine_params(host_defaults()).compression, 0.2);

        // The host moves it — a lane, a preset, a restore — and says so.
        let automated = Values {
            threshold: 60.0,
            ..host_defaults()
        };
        close(m.engine_params(automated).compression, 0.6);
    }

    /// A field the host has *not* moved keeps the page's value, so one automated
    /// control does not undo a knob the hand just turned.
    #[test]
    fn a_host_change_to_one_control_leaves_the_others_alone() {
        let m = PanelMirror::new();
        m.sync_host(host_defaults());
        let _ = m.write("thresh", 80.0);
        let _ = m.write("input", 6.0);

        // Only the attack moved in the host.
        let moved = Values {
            attack: 20.0,
            ..host_defaults()
        };
        let p = m.engine_params(moved);
        assert_eq!(p.attack_ms, 20.0);
        close(p.compression, 0.8);
        assert_eq!(p.input_db, 6.0, "input was not moved by the host");
    }

    /// The host echoing our own write is a change to the value we already hold, so it
    /// changes nothing — and does not resurrect an older value.
    #[test]
    fn the_host_echo_of_our_own_write_is_a_no_op() {
        let m = PanelMirror::new();
        m.sync_host(host_defaults());
        let _ = m.write("thresh", 42.0);

        let echo = Values {
            threshold: 42.0,
            ..host_defaults()
        };
        close(m.engine_params(echo).compression, 0.42);
        close(m.engine_params(echo).compression, 0.42);
    }

    /// The switches come through the same path, as the panel speaks them.
    #[test]
    fn the_switches_reach_the_engine_too() {
        let m = PanelMirror::new();
        m.sync_host(host_defaults());
        let _ = m.write("limit", 1.0);
        let _ = m.write("schp", 0.0);
        let _ = m.write("power", 0.0);
        let p = m.engine_params(host_defaults());
        assert_eq!(p.mode, Mode::Limit);
        assert!(!p.sc_hp);
        assert!(!p.power);
    }

    /// A preset that puts a control back on a number the host already held must still
    /// beat a page edit waiting to be echoed — which change-detection alone cannot
    /// see, so the host's "all values changed" signal forces a full adoption.
    #[test]
    fn a_preset_wins_even_when_it_returns_a_control_to_its_old_number() {
        let m = PanelMirror::new();
        m.sync_host(host_defaults());
        // The page turns compression up; the host still holds 0.
        let _ = m.write("thresh", 90.0);
        close(m.engine_params(host_defaults()).compression, 0.9);

        // A preset is loaded and its Compression is 0 — the same number the host
        // already had. Diffing alone would keep the page's 90 %.
        m.adopt_all(host_defaults());
        close(m.engine_params(host_defaults()).compression, 0.0);
    }

    /// A session restored at load arrives as the host's values on `initialize`, and
    /// they must be the ones the engine starts with.
    #[test]
    fn a_restored_session_is_the_starting_point() {
        let m = PanelMirror::new();
        let restored = Values {
            threshold: 75.0,
            input: 4.0,
            limit: true,
            ..host_defaults()
        };
        m.sync_host(restored);
        let p = m.engine_params(restored);
        close(p.compression, 0.75);
        assert_eq!(p.input_db, 4.0);
        assert_eq!(p.mode, Mode::Limit);
    }

    /// The panel is drawn from the same values the DSP uses, so it cannot show a knob
    /// at one value while the audio runs at another.
    #[test]
    fn the_panel_and_the_dsp_are_the_same_numbers() {
        let m = PanelMirror::new();
        m.sync_host(host_defaults());
        let _ = m.write("thresh", 35.0);
        let json = m.sync_and_json(host_defaults());
        assert_eq!(json["thresh"], 35.0);
        close(m.engine_params(host_defaults()).compression, 0.35);
        assert_eq!(PanelState::get_value(&m, "thresh"), Some(35.0));
    }

    /// Both threads hold the mirror, so it must cross threads like the store does.
    #[test]
    fn the_mirror_can_be_shared_between_threads() {
        fn assert_send_sync_static<T: Send + Sync + 'static>() {}
        assert_send_sync_static::<PanelMirror>();
        assert_send_sync_static::<SharedMirror>();
    }
}
