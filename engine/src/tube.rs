//! The valve's transfer curve, and the anti-aliasing around it.
//!
//! ## Why push-pull
//!
//! A 6386 sits in a balanced, push-pull stage driven into a transformer. Push-pull
//! cancels even-order distortion by construction: whatever the upper valve adds in
//! `x²`, the lower valve adds `(-x)²` at the other side, and the transformer sees
//! the difference. The signature is therefore **odd-dominant**, and the reference
//! unit is specified at under 0.1 % THD at 1 kHz for exactly this reason.
//!
//! A single-ended triode curve (`tanh(x) + a·x²`) is the wrong shape here: it is
//! even-dominant, warm in a way the hardware is not, and it is what made the
//! original engine read as a saturation box rather than a vari-mu. `asym` exists
//! only for the small residual imbalance a real pair always has, and it is zero for
//! the 6386U.
//!
//! ## Why ADAA
//!
//! A memoryless curve generates harmonics above Nyquist that fold back as aliases.
//! A 2× or 4× oversampler removes them at the cost of a filter pair, extra latency
//! and CPU. First-order antiderivative anti-aliasing (ADAA) removes most of them for
//! one division per sample, because the *average* of the curve between two samples
//! is exactly what a boxcar-filtered continuous signal would produce.
//!
//! The cost is a half-sample of averaging, which rolls the top octave off. That is
//! a real ~2 dB at 10 kHz, so the caller fades ADAA in only once the nonlinearity is
//! actually working; at nominal levels the plain curve is used and the response stays
//! flat.

/// `ln(cosh(x))`, the antiderivative of `tanh`.
///
/// In `f64`: the closed form `|x| + ln(1 + e^(-2|x|)) - ln 2` cancels catastrophically
/// near zero in single precision, and the error there is divided by a small `dx` by
/// ADAA, so it lands in the output as noise. The series is used below `|x| = 0.5`,
/// where `ln cosh x = x²/2 - x⁴/12 + x⁶/45 - …`.
#[inline]
fn ln_cosh(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 0.5 {
        let x2 = x * x;
        x2 * 0.5 - x2 * x2 / 12.0 + x2 * x2 * x2 / 45.0
    } else if ax > 20.0 {
        ax - core::f64::consts::LN_2
    } else {
        ax + (1.0 + (-2.0 * ax).exp()).ln() - core::f64::consts::LN_2
    }
}

/// The valve curve and its antiderivative.
///
/// `f(x)  = tanh(x) + a·tanh(x)²`
/// `F(x)  = ln cosh(x) + a·(x - tanh(x))`
///
/// `a = 0` is a perfectly balanced push-pull stage: odd harmonics only. `a > 0`
/// adds the even-order residue of an imbalanced pair.
#[derive(Clone, Copy, Debug)]
pub struct ValveCurve {
    /// The imbalance, `0.0` for the 6386U.
    asym: f32,
    /// The plain curve, kept for the flat-response path.
    x_prev: f64,
    /// The antiderivative at the previous input, for ADAA.
    f_prev: f64,
    primed: bool,
}

impl ValveCurve {
    pub fn new(asym: f32) -> Self {
        Self {
            asym,
            x_prev: 0.0,
            f_prev: 0.0,
            primed: false,
        }
    }

    /// The standing imbalance this curve was built with. The caller needs it to take
    /// the curve's value at a bias out again, which is how a driving bias is applied
    /// without moving the DC.
    #[inline]
    pub fn asym(&self) -> f32 {
        self.asym
    }

    pub fn reset(&mut self) {
        self.x_prev = 0.0;
        self.f_prev = 0.0;
        self.primed = false;
    }

    /// The curve itself, as a free function so the flat path can call it without
    /// touching state.
    #[inline]
    pub fn shape(x: f32, asym: f32) -> f32 {
        let t = x.tanh();
        t + asym * t * t
    }

    #[inline]
    fn antiderivative(x: f64, asym: f64) -> f64 {
        ln_cosh(x) + asym * (x - x.tanh())
    }

    /// One sample through the curve, anti-aliased.
    #[inline]
    pub fn process_adaa(&mut self, x: f32) -> f32 {
        let xd = x as f64;
        let a = self.asym as f64;
        let f_now = Self::antiderivative(xd, a);
        let y = if self.primed {
            let dx = xd - self.x_prev;
            if dx.abs() < 1e-12 {
                // Two identical samples: the average is the value itself.
                Self::shape(xd as f32, self.asym)
            } else {
                ((f_now - self.f_prev) / dx) as f32
            }
        } else {
            self.primed = true;
            Self::shape(xd as f32, self.asym)
        };
        self.x_prev = xd;
        self.f_prev = f_now;
        y
    }

    /// The curve with no anti-aliasing, for the flat-response path.
    #[inline]
    pub fn process_plain(&self, x: f32) -> f32 {
        Self::shape(x, self.asym)
    }
}
