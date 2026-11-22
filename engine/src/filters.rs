//! The three filters the audio path and the side-chain need: a one-pole high-pass,
//! a one-pole low-pass, and a DC blocker for the transformer stage.
//!
//! One-pole only, on purpose. The band edges here are the edges of a transformer's
//! passband, not a tone control: they should be gentle, monotonic and have no
//! resonance to ring on a transient. A biquad would buy a sharper corner nobody
//! asked for and a Q that has to be argued about.
//!
//! Both filters are the textbook one-pole pair with pole `c`:
//!
//! ```text
//! low-pass   y[n] = (1-c)·x[n] + c·y[n-1]
//! high-pass  y[n] = c·(y[n-1] + x[n] - x[n-1])
//! ```
//!
//! The high-pass is written in this second form rather than as
//! `c·(y + x) - x` because the latter is *not* a high-pass: it has unity magnitude
//! at DC and an enormous gain just above it, which is a 17 dB lift at 1 kHz from a
//! 10 Hz corner. Both forms look equivalent until you evaluate them at `z = 1`, and
//! only one of them passes a DC signal through unchanged.

/// The pole for a corner at `hz` on `sample_rate`.
#[inline]
pub fn pole_for(hz: f32, sample_rate: f32) -> f32 {
    if hz <= 0.0 || sample_rate <= 0.0 || !hz.is_finite() || !sample_rate.is_finite() {
        return 0.0;
    }
    (-2.0 * core::f32::consts::PI * hz / sample_rate)
        .exp()
        .clamp(0.0, 0.999_999)
}

/// A first-order low-pass.
#[derive(Clone, Copy, Debug, Default)]
pub struct LowPass {
    coeff: f32,
    y: f32,
}

impl LowPass {
    pub fn new(hz: f32, sample_rate: f32) -> Self {
        Self {
            coeff: pole_for(hz, sample_rate),
            y: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.y = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        self.y = (1.0 - self.coeff) * x + self.coeff * self.y;
        self.y
    }
}

/// A first-order high-pass.
#[derive(Clone, Copy, Debug, Default)]
pub struct HighPass {
    coeff: f32,
    x1: f32,
    y1: f32,
}

impl HighPass {
    pub fn new(hz: f32, sample_rate: f32) -> Self {
        Self {
            coeff: pole_for(hz, sample_rate),
            x1: 0.0,
            y1: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    /// Move the corner while keeping the state, so a sample-rate change or a model
    /// switch does not click.
    pub fn retune(&mut self, hz: f32, sample_rate: f32) {
        self.coeff = pole_for(hz, sample_rate);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.coeff * (self.y1 + x - self.x1);
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// A DC blocker for the transformer stage: a high-pass a few hertz up.
///
/// Kept separate from [`HighPass`] because its corner must never be retuned — the
/// coefficient is what makes it a *blocker* — and because the side-chain's own
/// high-pass is a different contract.
#[derive(Clone, Copy, Debug)]
pub struct DcBlocker {
    inner: HighPass,
}

impl DcBlocker {
    /// A blocker with its corner around `hz`.
    pub fn new(hz: f32, sample_rate: f32) -> Self {
        Self {
            inner: HighPass::new(hz.max(0.5), sample_rate.max(1.0)),
        }
    }

    pub fn reset(&mut self) {
        self.inner.reset();
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        self.inner.process(x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(f: impl FnMut(f32) -> f32, freq: f32, sr: f32) -> f32 {
        // Measure the steady-state amplitude after the transient has died.
        let mut f = f;
        let n = 48_000;
        let mut peak = 0.0f32;
        for i in 0..n {
            let x = (2.0 * core::f32::consts::PI * freq * i as f32 / sr).sin();
            let y = f(x);
            if i > n / 2 {
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    #[test]
    fn high_pass_passes_highs_and_stops_dc() {
        let sr = 48_000.0;
        let mut hp = HighPass::new(100.0, sr);
        let high = run(|x| hp.process(x), 1_000.0, sr);
        assert!(
            (high - 1.0).abs() < 0.02,
            "1 kHz through a 100 Hz HP should be unity, got {high}"
        );

        let mut hp = HighPass::new(100.0, sr);
        let low = run(|x| hp.process(x), 10.0, sr);
        assert!(
            low < 0.15,
            "10 Hz through a 100 Hz HP should be attenuated, got {low}"
        );
    }

    #[test]
    fn high_pass_has_no_gain_above_the_corner() {
        // The bug this guards: `c·(y + x) - x` which was +17 dB at 1 kHz.
        let sr = 48_000.0;
        let mut hp = HighPass::new(10.0, sr);
        let g = run(|x| hp.process(x), 1_000.0, sr);
        assert!(
            (g - 1.0).abs() < 0.01,
            "10 Hz HP at 1 kHz should be unity, got {g}"
        );
    }

    #[test]
    fn low_pass_passes_lows_and_stops_highs() {
        let sr = 48_000.0;
        let mut lp = LowPass::new(120.0, sr);
        assert!(run(|x| lp.process(x), 20.0, sr) > 0.9);
        let mut lp = LowPass::new(120.0, sr);
        assert!(run(|x| lp.process(x), 5_000.0, sr) < 0.1);
    }

    #[test]
    fn dc_blocker_removes_an_offset() {
        let mut dc = DcBlocker::new(4.0, 48_000.0);
        let mut last = 0.0;
        for _ in 0..48_000 {
            last = dc.process(1.0);
        }
        assert!(
            last.abs() < 1e-3,
            "DC blocker left {last} of a constant 1.0"
        );
    }
}
