//! The parameters, in the shape the engine wants them.
//!
//! The plugin converts the host's normalised values into this struct once per block;
//! the standalone app builds it from its own state. The engine never sees a
//! `FloatParam`, a JSON document or a webview — which is what lets `cargo test` run
//! the whole DSP with no host and no GUI.
//!
//! Note what is **not** here: there is no ratio. A vari-mu has no ratio control; the
//! ratio is what the valve's curve does at the current bias. Adding one would make
//! the product something else.

/// The two modes the front panel's switch selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    /// Soft, wide knee; the ratio starts near 1.5:1.
    #[default]
    Compress,
    /// Sharper, narrower knee; the ratio starts near 4:1 and climbs.
    Limit,
}

impl Mode {
    /// `true` for Limit, in the shape the engine's arithmetic wants.
    #[inline]
    pub fn is_limit(self) -> bool {
        matches!(self, Mode::Limit)
    }
}

/// Every control, already in engineering units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// Drive into the input transformer, dB. Range −12…+12.
    pub input_db: f32,
    /// The threshold sweep, 0…1. `0.0` means the compressor cannot engage.
    pub compression: f32,
    /// Attack, milliseconds. Range 5…70: the manual's 25–70 plus a faster position
    /// the panel offers below it.
    pub attack_ms: f32,
    /// Recovery, milliseconds. The panel offers 200, 400, 600, 4000 and 8000.
    pub recovery_ms: f32,
    /// Compress or Limit.
    pub mode: Mode,
    /// Stereo link, 0…1. At `1.0` both channels share one control voltage.
    pub link: f32,
    /// Whether the 100 Hz side-chain high-pass is engaged.
    pub sc_hp: bool,
    /// Output T-pad, dB. Range −12…+24.
    pub output_db: f32,
    /// Which valve.
    pub model: usize,
    /// The valve drive, 0…1. `0.0` is the clean engine exactly as it measures: no
    /// extra curvature, no bias, no drift. Turning it up pushes the gain cell's own
    /// curve until the valve is audibly saturating.
    pub valve_drive: f32,
    /// The front panel's power switch. `false` must be a true bypass.
    pub power: bool,
}

impl Default for Params {
    /// The starting position the panel shows: no compression, no makeup, 6386U, on.
    fn default() -> Self {
        Self {
            input_db: 0.0,
            compression: 0.0,
            attack_ms: 50.0,
            recovery_ms: 600.0,
            mode: Mode::Compress,
            link: 1.0,
            sc_hp: true,
            output_db: 0.0,
            model: crate::model::DEFAULT_MODEL,
            valve_drive: 0.0,
            power: true,
        }
    }
}

impl Params {
    /// The recovery steps the panel's five-position switch offers, milliseconds.
    pub const RECOVERY_STEPS: [f32; 5] = [200.0, 400.0, 600.0, 4000.0, 8000.0];

    /// Clamp everything into the range the engine can act on.
    ///
    /// Called once per block on values that came from a host, so a NaN, a value
    /// outside the range or a negative time becomes something the arithmetic can
    /// use rather than a filter that blows up.
    pub fn sanitised(self) -> Self {
        fn clamp(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                fallback
            }
        }
        Self {
            input_db: clamp(self.input_db, -24.0, 24.0, 0.0),
            compression: clamp(self.compression, 0.0, 1.0, 0.0),
            attack_ms: clamp(self.attack_ms, 1.0, 200.0, 50.0),
            recovery_ms: clamp(self.recovery_ms, 50.0, 12000.0, 600.0),
            mode: self.mode,
            link: clamp(self.link, 0.0, 1.0, 1.0),
            sc_hp: self.sc_hp,
            output_db: clamp(self.output_db, -24.0, 36.0, 0.0),
            model: self.model.min(crate::model::MODELS.len() - 1),
            valve_drive: clamp(self.valve_drive, 0.0, 1.0, 0.0),
            power: self.power,
        }
    }
}
