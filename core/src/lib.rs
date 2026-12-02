//! **The panel's own model** — parameters, the meter, and the protocol the page speaks.
//!
//! The plugin's editor and the standalone app draw the same panel from the same page, so
//! they must agree on three things: what the controls are, what the needles read, and
//! what a message from the page means. All three live here, in a crate that has **no build
//! script and no Windows resource**, so both shells can link it freely.
//!
//! ## Why this is not part of the plugin crate
//!
//! The plugin crate is a `cdylib` that the host loads, and its build script embeds a
//! VERSION resource and an icon. Cargo propagates a build script's `rustc-link-lib` into
//! every final binary that links the crate, so the app — which linked the plugin just for
//! [`bridge`] — ended up with two VERSION resources and died in CVTRES with CVT1100. The
//! app links this crate instead, and the plugin keeps its icon. See `src-tauri/Cargo.toml`.
//!
//! ## Two owners of the same values
//!
//! Behind a host, the values belong to the host and [`KuParams`] is a view of them. With no
//! host, [`Store`] owns them. [`Values`] is the plain snapshot both produce, and it is the
//! single place the panel protocol, the id mapping and the engine translation are written —
//! so the two shells cannot drift apart.
//!
//! The engine allocates one `Vec` per block for the input meter. That is a single small
//! allocation on the audio thread and it is the one thing in this crate I would remove
//! before shipping — see the note on `Meter` in the engine.

#![allow(unknown_lints, semicolon_in_expressions_from_non_local_macros)]

pub mod bridge;
pub mod license;
pub mod activation;
pub mod mirror;
pub mod presets;
pub mod session;
pub mod values;

pub use mirror::{PanelMirror, SharedMirror};
pub use values::{PanelState, Store, Values};

use std::sync::atomic::{AtomicU32, Ordering};

use nih_plug::prelude::*;
use parking_lot::Mutex;

use variablemu_engine::Params as EngineParams;

/// The panel's own logical size. Must match `--panel-w` / `--panel-h` in
/// `ui/src/panel.css`: the editor, the grip's limits and the CSS all have to agree.
///
/// This is the size the window opens at, and the size at which the plate is drawn
/// 1:1. Any other window size scales the whole plate — the page fits itself (see
/// `fit()` in `ui/src/panel.ts`), so these two numbers are the aspect ratio, not a
/// fixed frame.
pub const EDITOR_WIDTH: u32 = 1040;
pub const EDITOR_HEIGHT: u32 = 620;

/// The running version, which the panel shows on its plate and compares with the
/// published one. Every crate in the workspace is versioned together — `buildwin.ps1`
/// refuses a build where they disagree — so reading it here is reading the product's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The tube names, in the selector's order. Kept here as well as in the engine
/// because a `Params` definition has to be `'static`.
pub const TUBES: [&str; 5] = variablemu_engine::NAMES;

/// The recovery steps, milliseconds, in the panel's order.
pub const RECOVERIES: [f32; 5] = variablemu_engine::Params::RECOVERY_STEPS;

// ---------------------------------------------------------------------------
// Meter
// ---------------------------------------------------------------------------

/// What the audio thread publishes for the panel to read.
///
/// Atomics rather than a lock: the panel polls at 30 Hz, and a `try_lock` that
/// fails simply means the needle misses a frame. The audio thread never waits.
#[derive(Default)]
pub struct Meter {
    /// Gain reduction, dB, as `f32` bits, one per channel: the panel has two needles.
    reduction: [AtomicU32; 2],
    /// Input RMS, linear, as `f32` bits.
    input: AtomicU32,
    /// Output RMS, linear, as `f32` bits.
    output: AtomicU32,
    /// Bumped whenever any of the above moved, so the panel can skip a redraw.
    seq: AtomicU32,
}

impl Meter {
    pub fn publish(&self, m: variablemu_engine::Meter) {
        for (ch, slot) in self.reduction.iter().enumerate() {
            slot.store(m.gain_reduction_db[ch].to_bits(), Ordering::Relaxed);
        }
        self.input.store(m.input_rms.to_bits(), Ordering::Relaxed);
        self.output.store(m.output_rms.to_bits(), Ordering::Relaxed);
        self.seq.fetch_add(1, Ordering::Relaxed);
    }

    /// The current values, for the panel: `([left, right], input, output)`.
    pub fn read(&self) -> ([f32; 2], f32, f32) {
        (
            [
                f32::from_bits(self.reduction[0].load(Ordering::Relaxed)),
                f32::from_bits(self.reduction[1].load(Ordering::Relaxed)),
            ],
            f32::from_bits(self.input.load(Ordering::Relaxed)),
            f32::from_bits(self.output.load(Ordering::Relaxed)),
        )
    }
}

// ---------------------------------------------------------------------------
// Parameters
// ---------------------------------------------------------------------------

/// The controls, in the order the panel draws them.
#[derive(Params)]
pub struct KuParams {
    /// Drive into the input transformer.
    #[id = "input"]
    pub input: FloatParam,
    /// The threshold sweep. 0 % cannot compress.
    #[id = "thresh"]
    pub threshold: FloatParam,
    /// Attack, milliseconds.
    #[id = "attack"]
    pub attack: FloatParam,
    /// Recovery, one of five steps.
    #[id = "recovery"]
    pub recovery: IntParam,
    /// Compress or Limit.
    #[id = "limit"]
    pub limit: BoolParam,
    /// Stereo link.
    #[id = "link"]
    pub link: FloatParam,
    /// The 100 Hz side-chain high-pass.
    #[id = "schp"]
    pub sc_hp: BoolParam,
    /// The output T-pad.
    #[id = "output"]
    pub output: FloatParam,
    /// The valve.
    #[id = "tube"]
    pub tube: IntParam,
    /// The valve drive: how hard the gain cell's own curve is pushed. 0 % is the
    /// clean engine exactly as it measures.
    #[id = "valve"]
    pub valve_drive: FloatParam,
    /// Power. Off is a true bypass.
    #[id = "power"]
    pub power: BoolParam,

    /// The editor's size: not a parameter, not automated, saved with the state.
    #[persist = "editor-size"]
    pub editor_size: Mutex<(u32, u32)>,
}

impl Default for KuParams {
    fn default() -> Self {
        Self {
            input: FloatParam::new(
                "Input",
                0.0,
                FloatRange::Linear {
                    min: -12.0,
                    max: 12.0,
                },
            )
            .with_unit(" dB")
            .with_step_size(0.1),
            // Presented as a percentage: 0 % is the one setting the player can be
            // sure of, because it disables the gain computer.
            threshold: FloatParam::new(
                "Compression",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 100.0,
                },
            )
            .with_unit(" %")
            .with_step_size(0.1),
            // **5 ms at the fast end, matching the panel.** The manual's range is
            // 25-70 ms; the panel offers a faster position below it because at 25 ms
            // the floor no setting could catch a transient. A host parameter that
            // still clamped at 25 would make the fast half of the knob do nothing in
            // the plugin while the standalone obeyed it — the two shells must agree.
            attack: FloatParam::new(
                "Attack",
                50.0,
                FloatRange::Linear {
                    min: 5.0,
                    max: 70.0,
                },
            )
            .with_unit(" ms")
            .with_step_size(0.5),
            recovery: IntParam::new("Recovery", 2, IntRange::Linear { min: 0, max: 4 }),
            limit: BoolParam::new("Limit", false),
            link: FloatParam::new(
                "Link",
                100.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 100.0,
                },
            )
            .with_unit(" %")
            .with_step_size(1.0),
            sc_hp: BoolParam::new("Side-chain HP", true),
            output: FloatParam::new(
                "Output",
                0.0,
                FloatRange::Linear {
                    min: -12.0,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_step_size(0.1),
            tube: IntParam::new(
                "Tube",
                variablemu_engine::model::DEFAULT_MODEL as i32,
                IntRange::Linear {
                    min: 0,
                    max: (TUBES.len() - 1) as i32,
                },
            ),
            valve_drive: FloatParam::new(
                "Valve Drive",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 100.0,
                },
            )
            .with_unit(" %")
            .with_step_size(0.5),
            power: BoolParam::new("Power", true),
            editor_size: Mutex::new((EDITOR_WIDTH, EDITOR_HEIGHT)),
        }
    }
}

impl KuParams {
    /// The values, plain. The single place the panel protocol, the id mapping and
    /// the engine translation are written; everything below delegates to it.
    pub fn snapshot(&self) -> Values {
        Values {
            input: self.input.value(),
            threshold: self.threshold.value(),
            attack: self.attack.value(),
            output: self.output.value(),
            link: self.link.value(),
            recovery: self.recovery.value(),
            tube: self.tube.value(),
            valve_drive: self.valve_drive.value(),
            limit: self.limit.value(),
            sc_hp: self.sc_hp.value(),
            power: self.power.value(),
        }
    }

    /// The engine's view of these values.
    pub fn engine_params(&self) -> EngineParams {
        self.snapshot().engine_params()
    }

    /// A value by the panel's id, for the bridge.
    pub fn get_value(&self, id: &str) -> Option<f32> {
        self.snapshot().get_value(id)
    }

    /// The whole panel state as JSON, for the page's first paint and for a
    /// re-send after the host changed something.
    pub fn to_json(&self) -> serde_json::Value {
        self.snapshot().to_json()
    }
}
