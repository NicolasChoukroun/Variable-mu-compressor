//! The five valve models, as data.
//!
//! These are **not** fitted circuit models. They are five sets of numbers chosen so
//! that each position behaves like a different remote-cutoff valve: a different
//! threshold, a different place on the progressive curve, different timing, a
//! different amount of residual imbalance. The shape they drive is the same, which
//! is the point — a vari-mu's identity is the *curve*, not the filter that follows
//! it.
//!
//! ## What each field means
//!
//! | Field | Effect |
//! |---|---|
//! | `threshold_db` | where reduction starts, before the knee |
//! | `knee_db` | width of the soft transition into compression |
//! | `p0`, `p1`, `p_scale_db` | the progressive exponent: open-loop slope is `1-p` |
//! | `attack_ms` | the control voltage's rise |
//! | `release_fast_ms`, `release_slow_ms` | the range the program-dependent release moves in |
//! | `asym` | even-order residue; **zero** for a balanced push-pull stage |
//! | `drive` | how hard the curve is driven at zero reduction |
//! | `trim_db` | the model's own level offset, applied progressively with reduction |
//! | `hp_hz` | the output transformer's low corner |
//! | `fb_mix` | loop gain: `1.0` is pure feedback, which caps the ratio at 2:1 |

/// One valve model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValveModel {
    pub name: &'static str,
    pub threshold_db: f32,
    pub knee_db: f32,
    pub p0: f32,
    pub p1: f32,
    pub p_scale_db: f32,
    pub attack_ms: f32,
    pub release_fast_ms: f32,
    pub release_slow_ms: f32,
    pub asym: f32,
    pub drive: f32,
    pub trim_db: f32,
    pub hp_hz: f32,
    pub fb_mix: f32,
}

impl ValveModel {
    /// The open-loop exponent for a given amount over threshold.
    ///
    /// Rises from `p0` to `p1` with a one-pole shape, so the ratio climbs smoothly
    /// as the valve is pushed further down its curve and settles instead of running
    /// away. Open-loop ratio is `1/(1-p)`: `p = 0.33` is 1.5:1, `p = 0.75` is 4:1.
    #[inline]
    pub fn exponent(&self, over_db: f32) -> f32 {
        let over = over_db.max(0.0);
        self.p0 + (self.p1 - self.p0) * (1.0 - (-over / self.p_scale_db).exp())
    }
}

/// 6386U — the reference position. Balanced push-pull, odd-harmonic, clean at
/// nominal level, slow and heavy-handed when pushed.
pub const M6386: ValveModel = ValveModel {
    name: "6386U",
    threshold_db: -8.0,
    knee_db: 10.0,
    p0: 0.33,
    p1: 0.55,
    p_scale_db: 8.0,
    attack_ms: 50.0,
    release_fast_ms: 600.0,
    release_slow_ms: 8000.0,
    asym: 0.000,
    drive: 0.052,
    trim_db: -0.6,
    hp_hz: 10.0,
    fb_mix: 0.70,
};

/// 6BA6 — a little firmer, a little faster, a trace of imbalance.
pub const M6BA6: ValveModel = ValveModel {
    name: "6BA6",
    threshold_db: -10.0,
    knee_db: 8.0,
    p0: 0.36,
    p1: 0.58,
    p_scale_db: 7.5,
    attack_ms: 40.0,
    release_fast_ms: 400.0,
    release_slow_ms: 4000.0,
    asym: 0.004,
    drive: 0.060,
    trim_db: -0.2,
    hp_hz: 11.0,
    fb_mix: 0.62,
};

/// 6BC8 — the most coloured position: narrowest knee, fastest recovery.
pub const M6BC8: ValveModel = ValveModel {
    name: "6BC8",
    threshold_db: -12.0,
    knee_db: 6.0,
    p0: 0.42,
    p1: 0.63,
    p_scale_db: 6.5,
    attack_ms: 30.0,
    release_fast_ms: 200.0,
    release_slow_ms: 2000.0,
    asym: 0.014,
    drive: 0.072,
    trim_db: 0.6,
    hp_hz: 12.0,
    fb_mix: 0.50,
};

/// 6K7 — slowest attack, longest recovery, close to the 6386U in character.
pub const M6K7: ValveModel = ValveModel {
    name: "6K7",
    threshold_db: -9.0,
    knee_db: 8.0,
    p0: 0.35,
    p1: 0.57,
    p_scale_db: 8.5,
    attack_ms: 55.0,
    release_fast_ms: 500.0,
    release_slow_ms: 5000.0,
    asym: 0.002,
    drive: 0.056,
    trim_db: -0.3,
    hp_hz: 10.5,
    fb_mix: 0.66,
};

/// 6SK7 — the aggressive position: sharpest curve, roughest when driven.
pub const M6SK7: ValveModel = ValveModel {
    name: "6SK7",
    threshold_db: -11.0,
    knee_db: 5.0,
    p0: 0.48,
    p1: 0.68,
    p_scale_db: 6.0,
    attack_ms: 25.0,
    release_fast_ms: 200.0,
    release_slow_ms: 1600.0,
    asym: 0.008,
    drive: 0.082,
    trim_db: 0.0,
    hp_hz: 12.5,
    fb_mix: 0.44,
};

/// The selector's order, which is also the automation order.
pub const MODELS: [ValveModel; 5] = [M6386, M6BA6, M6BC8, M6K7, M6SK7];

/// The default position: the 6386U.
pub const DEFAULT_MODEL: usize = 0;

/// A model by index, clamped rather than panicking: a host can hand a plugin any
/// float it likes for a stepped parameter, and a panic there takes the host down.
#[inline]
pub fn model(index: usize) -> &'static ValveModel {
    &MODELS[index.min(MODELS.len() - 1)]
}

/// The selector's labels, for the parameter's stepped range and the panel.
pub const NAMES: [&str; 5] = ["6386U", "6BA6", "6BC8", "6K7", "6SK7"];
