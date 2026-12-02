//! The five valve models, as data.
//!
//! These are **not** fitted circuit models. They are five sets of numbers chosen so
//! that each position behaves like a different remote-cutoff valve: a different
//! threshold, a different place on the progressive curve, different timing, a
//! different amount of residual imbalance. The shape they drive is the same, which
//! is the point — a vari-mu's identity is the *curve*, not the filter that follows
//! it.
//!
//! # What changed, and why
//!
//! The reference unit's manual gives its curve in numbers (page 13 of the owner's
//! manual, "GAIN REDUCTION CURVES"): with about **2 dB** of gain reduction the ratio
//! is about **1.5:1**; with about **6 dB** it is **2:1**; with about **10 dB** it is
//! **9:1**; and "at greater than 12 dB of limiting the ratio increases (up to **20:1**
//! maximum)". It also says the knee *softens* as more limiting is used — "a compressor
//! followed by a limiter" — and that in Compress the ratio only approaches 8:1 "when
//! driven very hard".
//!
//! The previous engine carried a hand-tuned exponent plus a blend of input and output
//! in the detector. That is not how the hardware works, and the measured curve was
//! wrong in both directions: 3.1:1 at 6 dB (should be 2:1) and 13.8:1 at 10 dB (should
//! be 9:1), then collapsing to a near brick wall instead of settling at 20:1.
//!
//! The ratio in the hardware is not set anywhere. It emerges from the **mutual
//! conductance of a remote-cutoff valve falling as its grid is biased toward cutoff**,
//! and from that falling gm the compression ratio climbs on its own. [`crate::ratio`]
//! turns that statement into a curve; the fields below are what each valve's curve
//! *is*, per model.
//!
//! ## What each field means
//!
//! | Field | Effect |
//! |---|---|
//! | `threshold_db` | where reduction starts, as an offset on the compression sweep |
//! | `knee_db` | how far below the threshold the soft onset begins (its width) |
//! | `ratio_slope`, `ratio_tau` | the gentle part of the ratio schedule (≈1.5:1 near 2 dB) |
//! | `ratio_knee_db`, `ratio_curl` | where and how hard the ratio runs away (9:1 at 10 dB) |
//! | `ratio_max` | the ceiling the ratio settles at (20:1, per the manual) |
//! | `attack_ms` | the control voltage's rise |
//! | `release_fast_ms`, `release_slow_ms` | the range the program-dependent release moves in |
//! | `asym` | output-stage AC-balance residue; **zero** for a balanced push-pull stage |
//! | `drive` | how hard the gain cell's curve is driven at zero reduction |
//! | `squash` | how much *more* the cell curves per dB of reduction — the "less squashed" 6BA6 vs the 5670 |
//! | `bias` | the standing imbalance the Valve Drive control exposes: 0 is a perfectly balanced pair, high is an audibly even-ordered valve |
//! | `noise` | how unstable this valve's operating point is — the drift the drive control lets through |
//! | `hf_loss_db` | top-octave loss at 12 dB of reduction (the cell's rising input capacitance) |
//! | `stage1_asym` | the 12AX7 voltage amplifier's residual even order |
//! | `rect_drop` | the 12AL5 rectifier's forward drop: it ignores small signals |
//! | `trim_db` | the model's own level offset |
//! | `hp_hz` | the transformers' low corner |

/// One valve model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValveModel {
    pub name: &'static str,
    pub threshold_db: f32,
    pub knee_db: f32,
    /// Small-signal steepness of the ratio schedule: `ratio = 1 + slope·gr` at first.
    pub ratio_slope: f32,
    /// The one-pole time constant the gentle part of the schedule saturates at, dB.
    pub ratio_tau: f32,
    /// The reduction at which the ratio stops easing and starts to run away.
    pub ratio_knee_db: f32,
    /// How hard it runs away: `ratio += curl·(gr − knee)²` past the knee.
    pub ratio_curl: f32,
    /// The ratio it settles at. The manual's number is 20:1.
    pub ratio_max: f32,
    pub attack_ms: f32,
    pub release_fast_ms: f32,
    pub release_slow_ms: f32,
    pub asym: f32,
    pub drive: f32,
    /// Extra curvature per dB of reduction. High is "more squashed past 6 dB".
    pub squash: f32,
    /// The standing imbalance the Valve Drive control pushes the cell off balance
    /// by: the DC-bias residue of a pair whose halves are not identical. Zero would
    /// be a perfect push-pull pair (odd harmonics only); the five valves range from
    /// nearly balanced to plainly even-ordered, which is what makes them sound like
    /// five valves rather than five amounts of the same valve.
    pub bias: f32,
    /// How much this valve's operating point wanders — heater temperature, bias
    /// drift, the mains. Scaled by the Valve Drive control, so the clean engine
    /// stays exactly as it measures.
    pub noise: f32,
    /// Decibels of top-octave loss at 12 dB of reduction.
    pub hf_loss_db: f32,
    pub stage1_asym: f32,
    pub rect_drop: f32,
    pub trim_db: f32,
    pub hp_hz: f32,
}

/// The ratio the valve's law has arrived at, for a given reduction.
///
/// `ratio = 1 + slope·(1 − e^(−gr/τ)) + curl·(gr − knee)²₊`, capped at `max`.
///
/// The first term is the gentle rise a remote-cutoff valve shows over its first few
/// decibels; the quadratic term is the shoulder where its gm collapses and the
/// compression turns into limiting. Capping it is not cosmetic: the manual promises a
/// 20:1 maximum, and without the cap the curve degenerates into a brick wall.
#[inline]
pub fn ratio_at(gr: f32, slope: f32, tau: f32, knee: f32, curl: f32, max: f32) -> f32 {
    let gentle = slope * (1.0 - (-gr / tau.max(0.05)).exp());
    let shoulder = (gr - knee).max(0.0);
    (1.0 + gentle + curl * shoulder * shoulder).min(max)
}

impl ValveModel {
    /// The ratio this valve is at, `gr` decibels into its curve.
    #[inline]
    pub fn ratio(&self, gr: f32, limit: bool) -> f32 {
        // Compress is the same valve biased less hard: the shoulder is pushed out and
        // made shallower, so it behaves as a compressor for sixteen decibels and only
        // approaches 8:1 when driven "very hard", as the manual puts it.
        let (curl, knee, max) = if limit {
            (self.ratio_curl, self.ratio_knee_db, self.ratio_max)
        } else {
            (
                self.ratio_curl * 0.16,
                self.ratio_knee_db + 3.0,
                self.ratio_max.min(8.0),
            )
        };
        ratio_at(gr, self.ratio_slope, self.ratio_tau, knee, curl, max)
    }
}

/// 6386U — the reference position. The original Fairchild/Gates tube: balanced
/// push-pull, odd-harmonic, clean at nominal level, and the most gradual onset of
/// the five.
pub const M6386: ValveModel = ValveModel {
    name: "6386U",
    threshold_db: -8.0,
    knee_db: 10.0,
    ratio_slope: 1.20,
    ratio_tau: 4.0,
    ratio_knee_db: 7.0,
    ratio_curl: 0.72,
    ratio_max: 20.0,
    attack_ms: 50.0,
    release_fast_ms: 600.0,
    release_slow_ms: 8000.0,
    asym: 0.000,
    drive: 0.36,
    squash: 0.12,
    bias: 0.030,
    noise: 0.45,
    hf_loss_db: 1.6,
    stage1_asym: 0.004,
    rect_drop: 0.0008,
    trim_db: -0.6,
    hp_hz: 10.0,
};

/// 6BA6 — the T-bar modification: two single pentodes wired as triodes, matched
/// far better than a dual triode's halves. The manual's description is exact — "less
/// squashed as the amount of limiting is increased", so more reduction for fewer
/// artefacts — which here is a low `squash` and a shoulder that starts later.
pub const M6BA6: ValveModel = ValveModel {
    name: "6BA6",
    threshold_db: -10.0,
    knee_db: 8.0,
    ratio_slope: 1.25,
    ratio_tau: 4.4,
    ratio_knee_db: 7.8,
    ratio_curl: 0.58,
    ratio_max: 20.0,
    attack_ms: 40.0,
    release_fast_ms: 400.0,
    release_slow_ms: 4000.0,
    asym: 0.002,
    drive: 0.40,
    squash: 0.08,
    bias: 0.012,
    noise: 0.35,
    hf_loss_db: 1.0,
    stage1_asym: 0.006,
    rect_drop: 0.0006,
    trim_db: -0.2,
    hp_hz: 11.0,
};

/// 6BC8 — the most coloured position: narrowest knee, fastest recovery, the top of
/// the band closing earliest as it clamps.
pub const M6BC8: ValveModel = ValveModel {
    name: "6BC8",
    threshold_db: -12.0,
    knee_db: 6.0,
    ratio_slope: 1.35,
    ratio_tau: 2.8,
    ratio_knee_db: 6.2,
    ratio_curl: 0.85,
    ratio_max: 22.0,
    attack_ms: 30.0,
    release_fast_ms: 200.0,
    release_slow_ms: 2000.0,
    asym: 0.014,
    drive: 0.50,
    squash: 0.24,
    bias: 0.160,
    noise: 1.10,
    hf_loss_db: 2.6,
    stage1_asym: 0.012,
    rect_drop: 0.0012,
    trim_db: 0.6,
    hp_hz: 12.0,
};

/// 6K7 — slowest attack, longest recovery, close to the 6386U in character.
pub const M6K7: ValveModel = ValveModel {
    name: "6K7",
    threshold_db: -9.0,
    knee_db: 8.0,
    ratio_slope: 1.18,
    ratio_tau: 4.5,
    ratio_knee_db: 7.2,
    ratio_curl: 0.70,
    ratio_max: 20.0,
    attack_ms: 55.0,
    release_fast_ms: 500.0,
    release_slow_ms: 5000.0,
    asym: 0.002,
    drive: 0.37,
    squash: 0.11,
    bias: 0.070,
    noise: 0.70,
    hf_loss_db: 1.4,
    stage1_asym: 0.003,
    rect_drop: 0.0009,
    trim_db: -0.3,
    hp_hz: 10.5,
};

/// 6SK7 — the aggressive position: sharpest curve, roughest when driven, and the
/// earliest shoulder of the five.
pub const M6SK7: ValveModel = ValveModel {
    name: "6SK7",
    threshold_db: -11.0,
    knee_db: 5.0,
    ratio_slope: 1.45,
    ratio_tau: 2.4,
    ratio_knee_db: 5.6,
    ratio_curl: 0.95,
    ratio_max: 24.0,
    attack_ms: 25.0,
    release_fast_ms: 200.0,
    release_slow_ms: 1600.0,
    asym: 0.008,
    drive: 0.56,
    squash: 0.30,
    bias: 0.100,
    noise: 0.95,
    hf_loss_db: 3.2,
    stage1_asym: 0.010,
    rect_drop: 0.0015,
    trim_db: 0.0,
    hp_hz: 12.5,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ratio_schedule_rises_and_settles() {
        // The manual's numbers, for the reference valve in Limit.
        let r = |gr: f32| M6386.ratio(gr, true);
        assert!(
            (r(2.0) - 1.5).abs() < 0.15,
            "the manual says about 1.5:1 at 2 dB, got {:.2}",
            r(2.0)
        );
        assert!(
            (r(6.0) - 2.0).abs() < 0.35,
            "the manual says about 2:1 at 6 dB, got {:.2}",
            r(6.0)
        );
        assert!(
            (r(10.0) - 9.0).abs() < 1.5,
            "the manual says about 9:1 at 10 dB, got {:.2}",
            r(10.0)
        );
        assert!(
            (r(12.0) - 20.0).abs() < 1.0,
            "the manual says 20:1 past 12 dB, got {:.2}",
            r(12.0)
        );
        // And it never exceeds the ceiling, however hard it is pushed.
        assert!(r(40.0) <= M6386.ratio_max + 1e-4);
    }

    #[test]
    fn compress_stays_gentler_than_limit_at_every_depth() {
        for gr in [1.0f32, 3.0, 6.0, 10.0, 16.0, 30.0] {
            for m in &MODELS {
                let (c, l) = (m.ratio(gr, false), m.ratio(gr, true));
                assert!(
                    c <= l,
                    "{}: compress {c:.2} > limit {l:.2} at {gr} dB",
                    m.name
                );
            }
        }
    }

    #[test]
    fn the_tbar_valve_is_less_squashed_than_the_coloured_ones() {
        // The manual's A-B: the 6BA6 stays cleaner per dB of reduction than the
        // 5670-era positions. Checked through the array, so the crate's own table is
        // what is tested rather than the constants it was built from.
        for m in &MODELS {
            if m.name != M6BA6.name {
                assert!(
                    M6BA6.squash < m.squash,
                    "{} should curve less than {}",
                    M6BA6.name,
                    m.name
                );
            }
        }
        let others: Vec<_> = MODELS.iter().filter(|m| m.name != M6BA6.name).collect();
        for m in others {
            assert!(
                M6BA6.hf_loss_db <= m.hf_loss_db,
                "{} should keep more of the top than {}",
                M6BA6.name,
                m.name
            );
        }
    }

    #[test]
    fn no_model_can_lose_more_than_its_ceiling() {
        for m in &MODELS {
            for limit in [false, true] {
                let top = m.ratio(64.0, limit);
                assert!(top.is_finite() && top <= m.ratio_max + 1e-4);
            }
        }
    }
}
