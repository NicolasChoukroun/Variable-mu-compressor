//! **The gain law**: how much a valve reduces, for the level it hears.
//!
//! # Why this is an integration and not a formula
//!
//! The reference unit is a *feedback* compressor: the detector hears the output, the
//! valve's bias is what it hears, and the reduction is what the valve's conductance
//! does at that bias. Written down, with `o` the level above threshold at the
//! **output** and `g(o)` the reduction:
//!
//! ```text
//! out = in − g(out)          the loop
//! din/dout = 1 + g'(o)       what a ratio meter measures
//! g'(o) = ratio(g(o)) − 1    the valve's own law, per model
//! ```
//!
//! So the ratio is a property of the *valve*, not a knob, and the input–output curve
//! is the solution of that differential equation:
//!
//! ```text
//! do/dg = 1 / (ratio(g) − 1)
//! ```
//!
//! That is exactly what a remote-cutoff valve does: near cutoff its transconductance
//! falls faster and faster, so each further decibel of reduction costs more input
//! level — the ratio climbs by itself, and the knee broadens for the same reason.
//! Integrate once per model and mode; look it up per sample.
//!
//! # The onset
//!
//! The differential equation has no solution in closed form and, taken literally,
//! puts `g = 0` at `o = −∞` — the curve approaches unity gain asymptotically instead
//! of meeting it. That is the "smoothness at the onset" the manual praises, but a
//! table cannot store infinity, and a curve that spends its first forty decibels
//! below a decibel of reduction is useless with a real threshold control.
//!
//! So the first [`KNEE_GR`] decibels of reduction are laid out explicitly across the
//! model's knee width, as the inverse of a quadratic — slope 0 at the threshold,
//! rising to meet the integrated curve. The join is a few per cent of slope and does
//! not show. Above it the valve's own law takes over, unchanged.

use crate::model::ValveModel;

/// The reduction at the top of the soft onset, dB. Small enough that the onset is a
/// knee and not a step; large enough that the integrated curve starts in a part of
/// its schedule where the ratio is already moving.
const KNEE_GR: f32 = 0.5;

/// The resolution of the integrated part of the curve, dB of reduction.
const STEP: f32 = 0.05;

/// The deepest reduction the table covers. Past this the valve is long past its
/// ceiling and the curve is extended linearly at `ratio_max`.
const GR_MAX: f32 = 40.0;

/// Room for the onset plus the whole integrated range.
const N: usize = 64 + (GR_MAX / STEP) as usize;

/// The integrated gain curve for one valve in one mode.
///
/// Built once, when the model or the mode changes, and read per sample by binary
/// search over at most nine steps.
#[derive(Clone)]
pub struct GainLaw {
    /// Input level above threshold, dB — **strictly ascending**.
    over: [f32; N],
    /// Gain reduction, dB, at each entry.
    gr: [f32; N],
    /// How many entries are in use.
    len: usize,
    /// The ceiling ratio, for extending past the table.
    ratio_max: f32,
}

impl GainLaw {
    /// Integrate the model's ratio schedule into a curve.
    pub fn new(m: &ValveModel, limit: bool) -> Self {
        // The onset width: sharper in Limit, wide in Compress, as the manual says.
        // The onset. The manual's "smoothness at the onset" is the ratio schedule's
        // own rising slope, not a separate wide segment: spreading half a decibel of
        // reduction across ten decibels of level makes the unit ignore six decibels of
        // input, which is a compressor that does nothing. One decibel of level for the
        // first half decibel of reduction is a knee; ten is a mute switch.
        let knee = if limit { 1.0 } else { 2.0 };

        let mut over = [0.0f32; N];
        let mut gr = [0.0f32; N];
        let mut len = 0usize;

        // The onset: `over` from 0 to `knee`, `gr` quadratic in it.
        over[len] = 0.0;
        gr[len] = 0.0;
        len += 1;
        let onset_steps = (knee / 0.1_f32).ceil() as usize;
        for i in 1..=onset_steps {
            let o = knee * i as f32 / onset_steps as f32;
            let t = o / knee;
            over[len] = o;
            gr[len] = KNEE_GR * t * t;
            len += 1;
        }

        // The valve's own schedule, integrated from the top of the onset.
        let mut o = knee;
        let mut g = KNEE_GR;
        while g < GR_MAX && len < N {
            let r = m.ratio(g + STEP * 0.5, limit);
            let d = (r - 1.0).max(1e-3);
            o += STEP / d;
            g += STEP;
            over[len] = o;
            gr[len] = g;
            len += 1;
        }

        Self {
            over,
            gr,
            len,
            ratio_max: m.ratio_max,
        }
    }

    /// The reduction, dB, for a level `over_db` above threshold.
    ///
    /// Below the onset: nothing. Above the table: a straight line at the ceiling
    /// ratio, which is what "up to 20:1 maximum" means once it is pinned.
    #[inline]
    pub fn gr(&self, over_db: f32) -> f32 {
        if !over_db.is_finite() || over_db <= 0.0 {
            return 0.0;
        }
        let last = self.len - 1;
        if over_db >= self.over[last] {
            return self.gr[last] + (over_db - self.over[last]) / self.ratio_max.max(1.0);
        }
        // Binary search for the last entry at or below the query.
        let mut lo = 0usize;
        let mut hi = last;
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if self.over[mid] <= over_db {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let span = self.over[hi] - self.over[lo];
        if span <= 0.0 {
            return self.gr[lo];
        }
        let t = (over_db - self.over[lo]) / span;
        self.gr[lo] + t * (self.gr[hi] - self.gr[lo])
    }

    /// The level above threshold needed for a given reduction. The inverse of
    /// [`GainLaw::gr`], for the tests that check the manual's anchors.
    #[inline]
    pub fn over_for(&self, gr_db: f32) -> f32 {
        let g = gr_db.max(0.0);
        // Entries are `gr`-ordered, so a scan is both simple and exact; the table is
        // short and this is only used by tests and probes.
        let mut i = 0usize;
        while i + 1 < self.len && self.gr[i + 1] <= g {
            i += 1;
        }
        if i + 1 >= self.len {
            return self.over[self.len - 1] + (g - self.gr[self.len - 1]) * self.ratio_max;
        }
        let dg = self.gr[i + 1] - self.gr[i];
        if dg <= 0.0 {
            return self.over[i];
        }
        let t = (g - self.gr[i]) / dg;
        self.over[i] + t * (self.over[i + 1] - self.over[i])
    }

    /// The reduction for a level, and the level needed for a reduction: the pair a
    /// test wants to check the curve is really the shape it claims.
    pub fn points(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        (0..self.len).map(move |i| (self.over[i], self.gr[i]))
    }

    /// The ceiling ratio this curve settles at.
    pub fn ratio_max(&self) -> f32 {
        self.ratio_max
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{M6386, M6BA6, M6SK7};

    #[test]
    fn the_curve_is_monotone_and_starts_at_nothing() {
        let law = GainLaw::new(&M6386, true);
        assert_eq!(law.gr(-1.0), 0.0);
        assert_eq!(law.gr(0.0), 0.0);
        let mut last = -1.0;
        let mut x = 0.0f32;
        while x < 60.0 {
            let g = law.gr(x);
            assert!(g >= last - 1e-4, "curve went backwards at {x} dB");
            last = g;
            x += 0.05;
        }
    }

    #[test]
    fn the_inverse_recovers_the_schedule() {
        let law = GainLaw::new(&M6386, true);
        for target in [0.25f32, 1.0, 2.0, 6.0, 10.0, 20.0, 34.0, 39.0] {
            let o = law.over_for(target);
            let back = law.gr(o);
            assert!(
                (back - target).abs() < 0.2,
                "asked for {target} dB, table gave {back:.3} at {o:.2}"
            );
        }
    }

    #[test]
    fn the_onset_is_reachable() {
        // The whole point of the explicit knee: a few decibels of reduction must
        // cost a few decibels of level, not forty.
        for limit in [false, true] {
            let law = GainLaw::new(&M6386, limit);
            assert!(
                law.over_for(2.0) < 14.0,
                "2 dB of reduction cost {} dB of level",
                law.over_for(2.0)
            );
            assert!(
                law.over_for(10.0) < 30.0,
                "10 dB of reduction cost {} dB of level",
                law.over_for(10.0)
            );
        }
    }

    #[test]
    fn a_hotter_valve_reaches_the_ceiling_sooner() {
        let hot = GainLaw::new(&M6SK7, true);
        let mild = GainLaw::new(&M6BA6, true);
        let reference = hot.over_for(10.0);
        assert!(
            hot.gr(reference + 6.0) > mild.gr(reference + 6.0),
            "the aggressive valve should reduce more once past its knee"
        );
    }

    #[test]
    fn limit_is_firmer_than_compress_at_the_same_reduction() {
        // Not the same *level*: Compress has a wider soft onset, so it begins lower.
        // The claim is about the ratio a meter would read once both are reducing by
        // the same amount — `1 + dgr/dover` at that operating point.
        let ratio_at = |law: &GainLaw, gr: f32| {
            let o = law.over_for(gr);
            let d = 0.25;
            (law.gr(o + d) - law.gr(o - d)) / (2.0 * d) + 1.0
        };
        let c = GainLaw::new(&M6386, false);
        let l = GainLaw::new(&M6386, true);
        // Below the shoulder the two modes are the same valve, which is why the
        // manual's "1.5:1 at 2 dB" holds in Compress and in Limit alike. What differs
        // is where the shoulder starts.
        for gr in [2.0f32, 3.0] {
            assert!(
                (ratio_at(&l, gr) - ratio_at(&c, gr)).abs() < 0.25,
                "the modes should agree at {gr} dB, got {:.2} and {:.2}",
                ratio_at(&l, gr),
                ratio_at(&c, gr)
            );
        }
        for gr in [10.0f32, 16.0] {
            assert!(
                ratio_at(&l, gr) > ratio_at(&c, gr) + 0.5,
                "at {gr} dB reduction Limit read {:.2}:1, Compress {:.2}:1",
                ratio_at(&l, gr),
                ratio_at(&c, gr)
            );
        }
        // Compress stays a compressor where Limit has become a limiter.
        assert!(
            ratio_at(&c, 10.0) < 3.0,
            "Compress at 10 dB should stay gentle, got {:.2}",
            ratio_at(&c, 10.0)
        );
        assert!(
            ratio_at(&l, 10.0) > 7.0,
            "Limit at 10 dB should be a limiter, got {:.2}",
            ratio_at(&l, 10.0)
        );
    }
}
