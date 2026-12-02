//! **The panel's state without a host.**
//!
//! A plugin's parameters belong to its host: the only supported write is
//! `ParamSetter` through a `GuiContext`, and the plain setter behind it
//! (`ParamMut::set_plain_value`) is private to nih-plug. The standalone app has no host,
//! so it keeps the values itself in [`Store`] — atomics, because the audio thread
//! reads them once per block and must never wait on the GUI thread — and hands the
//! bridge a [`Values`] snapshot.
//!
//! `Store` takes its ranges, step sizes and defaults from [`KuParams`], and does the
//! same clamp-and-snap a host would (`preview_normalized` → `preview_plain`). So the
//! panel protocol, the id-to-field mapping and the engine translation have exactly one
//! implementation, and the plugin and the app cannot drift apart.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};

use nih_plug::prelude::{FloatParam, IntParam, Param};
use variablemu_engine::{Mode, Params as EngineParams};

use crate::bridge::HostSync;
use crate::{KuParams, RECOVERIES, TUBES};

/// The controls as plain values, whoever owns them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Values {
    pub input: f32,
    pub threshold: f32,
    pub attack: f32,
    pub output: f32,
    pub link: f32,
    pub recovery: i32,
    pub tube: i32,
    /// The valve drive, 0…100 %.
    pub valve_drive: f32,
    pub limit: bool,
    pub sc_hp: bool,
    pub power: bool,
}

impl Default for Values {
    /// The plugin's defaults, taken *from* the plugin's parameters so the two cannot
    /// drift apart when a default changes.
    fn default() -> Self {
        KuParams::default().snapshot()
    }
}

impl Values {
    /// The whole panel state as JSON, for the page's first paint and for a re-send
    /// after the host changed something.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "input": self.input,
            "thresh": self.threshold,
            "attack": self.attack,
            "recovery": self.recovery,
            "limit": self.limit,
            "link": self.link,
            "schp": self.sc_hp,
            "output": self.output,
            "tube": self.tube,
            "valve": self.valve_drive,
            "power": self.power,
            "tubes": TUBES,
            "recoveries": RECOVERIES,
        })
    }

    /// A value by the panel's id, for the bridge.
    pub fn get_value(&self, id: &str) -> Option<f32> {
        Some(match id {
            "input" => self.input,
            "thresh" => self.threshold,
            "attack" => self.attack,
            "recovery" => self.recovery as f32,
            "limit" => flag(self.limit),
            "link" => self.link,
            "schp" => flag(self.sc_hp),
            "output" => self.output,
            "tube" => self.tube as f32,
            "valve" => self.valve_drive,
            "power" => flag(self.power),
            _ => return None,
        })
    }

    /// The engine's view of these values.
    pub fn engine_params(&self) -> EngineParams {
        let recovery_index = self.recovery.clamp(0, (RECOVERIES.len() - 1) as i32) as usize;
        EngineParams {
            input_db: self.input,
            compression: self.threshold * 0.01,
            attack_ms: self.attack,
            recovery_ms: RECOVERIES[recovery_index],
            mode: if self.limit {
                Mode::Limit
            } else {
                Mode::Compress
            },
            link: self.link * 0.01,
            sc_hp: self.sc_hp,
            output_db: self.output,
            model: self.tube.max(0) as usize,
            valve_drive: self.valve_drive.clamp(0.0, 100.0) * 0.01,
            power: self.power,
        }
    }
}

/// A boolean control as the panel speaks it: `0.0` or `1.0`.
fn flag(on: bool) -> f32 {
    if on {
        1.0
    } else {
        0.0
    }
}

/// What the bridge needs to read, whichever side owns the values.
pub trait PanelState {
    /// The whole panel state as JSON.
    fn to_json(&self) -> serde_json::Value;
    /// A value by the panel's id.
    fn get_value(&self, id: &str) -> Option<f32>;
}

impl PanelState for Values {
    fn to_json(&self) -> serde_json::Value {
        Values::to_json(self)
    }

    fn get_value(&self, id: &str) -> Option<f32> {
        Values::get_value(self, id)
    }
}

impl PanelState for KuParams {
    fn to_json(&self) -> serde_json::Value {
        self.snapshot().to_json()
    }

    fn get_value(&self, id: &str) -> Option<f32> {
        self.snapshot().get_value(id)
    }
}

// ---------------------------------------------------------------------------
// The store
// ---------------------------------------------------------------------------

/// The standalone app's parameter state.
///
/// Atomics rather than a lock, for the same reason as [`Meter`][crate::Meter]: the audio
/// thread reads once per block and must never wait on the GUI thread. `defs` is never
/// written — it is the range/step table that `set_value` clamps and snaps against.
pub struct Store {
    defs: KuParams,
    input: AtomicU32,
    threshold: AtomicU32,
    attack: AtomicU32,
    output: AtomicU32,
    link: AtomicU32,
    recovery: AtomicI32,
    tube: AtomicI32,
    valve: AtomicU32,
    limit: AtomicBool,
    sc_hp: AtomicBool,
    power: AtomicBool,
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}

impl Store {
    /// A store at the plugin's defaults.
    pub fn new() -> Self {
        let defs = KuParams::default();
        let v = defs.snapshot();
        Self {
            defs,
            input: AtomicU32::new(v.input.to_bits()),
            threshold: AtomicU32::new(v.threshold.to_bits()),
            attack: AtomicU32::new(v.attack.to_bits()),
            output: AtomicU32::new(v.output.to_bits()),
            link: AtomicU32::new(v.link.to_bits()),
            recovery: AtomicI32::new(v.recovery),
            tube: AtomicI32::new(v.tube),
            valve: AtomicU32::new(v.valve_drive.to_bits()),
            limit: AtomicBool::new(v.limit),
            sc_hp: AtomicBool::new(v.sc_hp),
            power: AtomicBool::new(v.power),
        }
    }

    /// Every control at once. One atomic load each: no allocation, no lock.
    pub fn load(&self) -> Values {
        Values {
            input: f32::from_bits(self.input.load(Ordering::Relaxed)),
            threshold: f32::from_bits(self.threshold.load(Ordering::Relaxed)),
            attack: f32::from_bits(self.attack.load(Ordering::Relaxed)),
            output: f32::from_bits(self.output.load(Ordering::Relaxed)),
            link: f32::from_bits(self.link.load(Ordering::Relaxed)),
            recovery: self.recovery.load(Ordering::Relaxed),
            tube: self.tube.load(Ordering::Relaxed),
            valve_drive: f32::from_bits(self.valve.load(Ordering::Relaxed)),
            limit: self.limit.load(Ordering::Relaxed),
            sc_hp: self.sc_hp.load(Ordering::Relaxed),
            power: self.power.load(Ordering::Relaxed),
        }
    }

    /// The engine's view, built on the audio thread each block.
    pub fn engine_params(&self) -> EngineParams {
        self.load().engine_params()
    }

    /// Write one control by the panel's id, clamped and snapped exactly as a host
    /// would store it, and return the value the store holds afterwards. `None` means
    /// the id is not one the panel knows, or the value was not a number.
    ///
    /// The value comes back so the bridge can echo *it* rather than reading the
    /// parameter: a plugin's host applies a write a block later, and a read-back in
    /// the same call is the previous value (see `HostSync::set`).
    pub fn set_value(&self, id: &str, value: f64) -> Option<f32> {
        if !value.is_finite() {
            return None;
        }
        let v = value as f32;
        Some(match id {
            "input" => store_float(&self.input, &self.defs.input, v),
            "thresh" => store_float(&self.threshold, &self.defs.threshold, v),
            "attack" => store_float(&self.attack, &self.defs.attack, v),
            "output" => store_float(&self.output, &self.defs.output, v),
            "link" => store_float(&self.link, &self.defs.link, v),
            "valve" => store_float(&self.valve, &self.defs.valve_drive, v),
            "recovery" => {
                let i = snap_int(&self.defs.recovery, value.round() as i32);
                self.recovery.store(i, Ordering::Relaxed);
                i as f32
            }
            "tube" => {
                let i = snap_int(&self.defs.tube, value.round() as i32);
                self.tube.store(i, Ordering::Relaxed);
                i as f32
            }
            "limit" => store_flag(&self.limit, value >= 0.5),
            "schp" => store_flag(&self.sc_hp, value >= 0.5),
            "power" => store_flag(&self.power, value >= 0.5),
            _ => return None,
        })
    }
}

/// The host's clamp and snap for a continuous control.
fn snap(param: &FloatParam, value: f32) -> f32 {
    param.preview_plain(param.preview_normalized(value))
}

/// The host's clamp and snap for a stepped control.
fn snap_int(param: &IntParam, value: i32) -> i32 {
    param.preview_plain(param.preview_normalized(value))
}

/// Store a continuous control and report what was kept.
fn store_float(cell: &AtomicU32, def: &FloatParam, value: f32) -> f32 {
    let v = snap(def, value);
    cell.store(v.to_bits(), Ordering::Relaxed);
    v
}

/// Store a switch and report it as the panel speaks it (`0.0` / `1.0`).
fn store_flag(cell: &AtomicBool, on: bool) -> f32 {
    cell.store(on, Ordering::Relaxed);
    flag(on)
}

impl HostSync for Store {
    fn set(&self, id: &str, value: f64) -> Option<f32> {
        self.set_value(id, value)
    }
}

impl PanelState for Store {
    fn to_json(&self) -> serde_json::Value {
        self.load().to_json()
    }

    fn get_value(&self, id: &str) -> Option<f32> {
        self.load().get_value(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tauri's managed state requires both, and the audio thread gets the store as an
    /// `Arc`. Asserted here because `src-tauri` cannot be compiled without a window
    /// runtime.
    #[test]
    fn the_store_can_be_shared_between_threads() {
        fn assert_send_sync_static<T: Send + Sync + 'static>() {}
        assert_send_sync_static::<Store>();
        assert_send_sync_static::<Values>();
    }

    #[test]
    fn the_defaults_are_the_plugins() {
        assert_eq!(Values::default(), KuParams::default().snapshot());
    }

    #[test]
    fn a_write_is_clamped_like_a_host_would() {
        let s = Store::new();
        assert_eq!(s.set_value("input", 99.0), Some(12.0));
        assert_eq!(s.load().input, 12.0);
        assert_eq!(s.set_value("input", -99.0), Some(-12.0));
        assert_eq!(s.load().input, -12.0);
    }

    #[test]
    fn a_write_is_snapped_to_the_step_size() {
        let s = Store::new();
        let kept = s.set_value("input", 1.234).expect("a known id");
        assert!((kept - 1.2).abs() < 1e-5, "{kept}");
        assert!((s.load().input - 1.2).abs() < 1e-5);
        assert_eq!(s.set_value("recovery", 1.6), Some(2.0));
        assert_eq!(s.load().recovery, 2);
    }

    /// The bridge echoes what a write *reports*, so the report must be the value the
    /// store holds afterwards, not the number the page happened to send.
    #[test]
    fn a_write_reports_the_value_it_kept() {
        let s = Store::new();
        let kept = s.set_value("thresh", 42.44).expect("a known id");
        assert!((kept - 42.4).abs() < 1e-4, "{kept}");
        assert!((s.load().threshold - kept).abs() < 1e-6);
        assert_eq!(s.set_value("limit", 1.0), Some(1.0));
        assert_eq!(s.set_value("limit", 0.0), Some(0.0));
        assert_eq!(s.set_value("tube", 9.0), Some((TUBES.len() - 1) as f32));
    }

    #[test]
    fn an_unknown_id_or_a_nan_is_refused() {
        let s = Store::new();
        assert_eq!(s.set_value("bogus", 1.0), None);
        assert_eq!(s.set_value("input", f64::NAN), None);
        assert_eq!(s.set_value("input", f64::INFINITY), None);
        assert_eq!(s.load(), Store::new().load());
    }

    #[test]
    fn booleans_round_trip_as_the_panel_speaks_them() {
        let s = Store::new();
        assert_eq!(s.set_value("limit", 1.0), Some(1.0));
        assert_eq!(PanelState::get_value(&s, "limit"), Some(1.0));
        assert_eq!(s.set_value("limit", 0.0), Some(0.0));
        assert_eq!(PanelState::get_value(&s, "limit"), Some(0.0));
    }

    #[test]
    fn the_store_drives_the_engine() {
        let s = Store::new();
        let _ = s.set_value("recovery", 4.0);
        let _ = s.set_value("limit", 1.0);
        let e = s.engine_params();
        assert_eq!(e.recovery_ms, RECOVERIES[4]);
        assert_eq!(e.mode, Mode::Limit);
        assert!(e.power);
    }

    /// The standalone app's exact call: one store, as both the state the reply echoes
    /// and the "host" that takes the write. Written here because `src-tauri` cannot be
    /// compiled without a window runtime.
    #[test]
    fn the_store_is_both_halves_of_the_bridge() {
        let s = Store::new();
        let m = crate::Meter::default();
        let write = crate::bridge::Message {
            cmd: "set".into(),
            id: "input".into(),
            value: 6.0,
            ..crate::bridge::Message::default()
        };
        let reply = crate::bridge::bridge(&s, &m, &s, &write);
        assert_eq!(reply.kind, crate::bridge::Kind::Value);
        assert_eq!(reply.value, Some(6.0));
        assert_eq!(s.load().input, 6.0);

        let ready = crate::bridge::Message {
            cmd: "ready".into(),
            ..write
        };
        let state = crate::bridge::bridge(&s, &m, &s, &ready);
        assert_eq!(state.kind, crate::bridge::Kind::State);
        assert_eq!(state.params.as_ref().unwrap()["input"], 6.0);
    }

    #[test]
    fn the_store_is_the_panel_state() {
        let s = Store::new();
        let json = PanelState::to_json(&s);
        assert!(json.get("thresh").is_some());
        assert_eq!(json["tubes"].as_array().map(|a| a.len()), Some(5));
        assert_eq!(PanelState::get_value(&s, "power"), Some(1.0));
        assert_eq!(PanelState::get_value(&s, "bogus"), None);
    }
}
