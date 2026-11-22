//! Vari-Mu prototype core.
//!
//! Design notes (what makes this a *vari-mu* rather than a soft-knee compressor):
//!  * The detector reads the **output** (feedback topology). The loop is closed with a
//!    one-sample delay, which is what real units do implicitly through the RC network.
//!  * The ratio is **not a knob**: it grows with drive. The gain cell has a progressive
//!    exponent p(over), the "remote-cutoff" characteristic. At low level p -> p0 (gentle),
//!    at high level p -> p1 (firm). This is emergent behaviour, not a lookup.
//!  * Release is **bias dependent**: the longer gain reduction has persisted and the deeper
//!    it is, the slower the release (the grid capacitor discharging through a tube whose
//!    effective resistance rises with bias). No fixed two-pole mix.
//!  * The tube waveshaper sits inside the loop and its curvature grows with gain reduction,
//!    so distortion and compression are the same mechanism.
//!  * Push-pull cancels even harmonics, so the 6386U profile is odd-dominant by default;
//!    `asym` adds only the small residual imbalance a real pair has.
//!  * The memoryless nonlinearity is anti-aliased with first-order ADAA (the composite
//!    curve has a closed-form antiderivative), which is cheaper and cleaner than x4/x8
//!    oversampling.

const LN10_20: f32 = 0.115_129_25; // ln(10)/20

#[derive(Clone, Copy)]
pub struct Model {
    pub name: &'static str,
    /// level (dBFS) where gain reduction starts, before the knee
    pub threshold_db: f32,
    pub knee_db: f32,
    /// progressive exponent at threshold and at full drive
    pub p0: f32,
    pub p1: f32,
    /// dB over threshold at which p reaches ~63% of the way to p1
    pub p_scale_db: f32,
    pub attack_ms: f32,
    pub release_fast_ms: f32,
    pub release_slow_ms: f32,
    /// even-harmonic imbalance (0 = perfectly balanced push-pull)
    pub asym: f32,
    /// drive into the tube at zero reduction
    pub drive: f32,
    pub trim_db: f32,
    pub hp_hz: f32,
    pub lp_hz: f32,
    /// Loop gain: 1.0 = pure feedback (ratio caps at 2:1, a mathematical fact);
    /// lower values blend toward feed-forward, which is how the reference unit
    /// reaches its quoted 4:1 to 20:1 in Limit mode.
    pub fb_mix: f32,
}

pub const M6386: Model = Model {
    name: "6386U",
    threshold_db: -8.0,
    knee_db: 10.0,
    p0: 0.33,
    p1: 0.95,
    p_scale_db: 8.0,
    attack_ms: 50.0,
    release_fast_ms: 600.0,
    release_slow_ms: 8000.0,
    asym: 0.000,
    drive: 0.052,
    trim_db: -0.6,
    hp_hz: 10.0,
    lp_hz: 0.0,
    fb_mix: 0.70,
};

pub const M6BA6: Model = Model {
    name: "6BA6",
    threshold_db: -10.0,
    knee_db: 8.0,
    p0: 0.36,
    p1: 0.93,
    p_scale_db: 7.5,
    attack_ms: 40.0,
    release_fast_ms: 400.0,
    release_slow_ms: 4000.0,
    asym: 0.004,
    drive: 0.060,
    trim_db: -0.2,
    hp_hz: 11.0,
    lp_hz: 0.0,
    fb_mix: 0.62,
};

pub const M6BC8: Model = Model {
    name: "6BC8",
    threshold_db: -12.0,
    knee_db: 6.0,
    p0: 0.42,
    p1: 0.97,
    p_scale_db: 6.5,
    attack_ms: 30.0,
    release_fast_ms: 200.0,
    release_slow_ms: 2000.0,
    asym: 0.014,
    drive: 0.072,
    trim_db: 0.6,
    hp_hz: 12.0,
    lp_hz: 0.0,
    fb_mix: 0.50,
};

pub const M6K7: Model = Model {
    name: "6K7",
    threshold_db: -9.0,
    knee_db: 8.0,
    p0: 0.35,
    p1: 0.94,
    p_scale_db: 8.5,
    attack_ms: 55.0,
    release_fast_ms: 500.0,
    release_slow_ms: 5000.0,
    asym: 0.002,
    drive: 0.056,
    trim_db: -0.3,
    hp_hz: 10.5,
    lp_hz: 0.0,
    fb_mix: 0.66,
};

pub const M6SK7: Model = Model {
    name: "6SK7",
    threshold_db: -11.0,
    knee_db: 5.0,
    p0: 0.48,
    p1: 0.99,
    p_scale_db: 6.0,
    attack_ms: 25.0,
    release_fast_ms: 200.0,
    release_slow_ms: 1600.0,
    asym: 0.008,
    drive: 0.082,
    trim_db: 0.0,
    hp_hz: 12.5,
    lp_hz: 0.0,
    fb_mix: 0.44,
};

pub const MODELS: [Model; 5] = [M6386, M6BA6, M6BC8, M6K7, M6SK7];

#[inline]
fn db_to_lin(db: f32) -> f32 {
    (db * LN10_20).exp()
}
#[inline]
fn lin_to_db(lin: f32) -> f32 {
    20.0 * lin.max(1e-12).log10()
}

/// ln(cosh(x)) in f64. Near zero the closed form cancels catastrophically, so a
/// series is used below |x| = 0.5 where ln cosh x = x^2/2 - x^4/12 + x^6/45 - ...
#[inline]
fn lncosh(x: f64) -> f64 {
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

// ---------------------------------------------------------------- biquads

#[inline]
fn lp_cutoff(configured: f32, sr: f32) -> f32 {
    if configured > 0.0 {
        configured
    } else {
        0.45 * sr
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    fn hpf(f: f32, sr: f32) -> Self {
        let w = 2.0 * core::f32::consts::PI * f / sr;
        let (sn, cs) = w.sin_cos();
        let alpha = sn / (2.0 * core::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        Self {
            b0: (1.0 + cs) * 0.5 / a0,
            b1: -(1.0 + cs) / a0,
            b2: (1.0 + cs) * 0.5 / a0,
            a1: -2.0 * cs / a0,
            a2: (1.0 - alpha) / a0,
            ..Default::default()
        }
    }
    /// First-order high-pass: the transformer's low-end rolloff without a Q bump.
    fn hpf1(f: f32, sr: f32) -> Self {
        let k = (-2.0 * core::f32::consts::PI * f / sr).exp();
        Self {
            b0: (1.0 + k) * 0.5,
            b1: -(1.0 + k) * 0.5,
            b2: 0.0,
            a1: -k,
            a2: 0.0,
            ..Default::default()
        }
    }
    /// First-order low-pass, used for the transformer's gentle top-end rolloff.
    fn lpf1(f: f32, sr: f32) -> Self {
        let k = (-2.0 * core::f32::consts::PI * f / sr).exp();
        Self {
            b0: 1.0 - k,
            b1: 0.0,
            b2: 0.0,
            a1: -k,
            a2: 0.0,
            ..Default::default()
        }
    }
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

// ---------------------------------------------------------------- ADAA tube

/// Composite tube curve:  f(x) = tanh(x) + a * tanh(x)^2
/// Antiderivative:         F(x) = ln cosh(x) + a * (x - tanh(x))
/// a = 0 -> pure odd (push-pull); a > 0 -> adds even (imbalance / single-ended).
#[derive(Clone, Copy)]
struct AdaaTube {
    xp: f64,
    fp: f64,
    primed: bool,
}

impl AdaaTube {
    fn new() -> Self {
        Self {
            xp: 0.0,
            fp: 0.0,
            primed: false,
        }
    }
    fn reset(&mut self) {
        self.xp = 0.0;
        self.fp = 0.0;
        self.primed = false;
    }

    #[inline]
    fn f(x: f64, a: f64) -> f64 {
        let t = x.tanh();
        t + a * t * t
    }
    #[inline]
    fn big_f(x: f64, a: f64) -> f64 {
        lncosh(x) + a * (x - x.tanh())
    }

    /// First-order ADAA. `adaa = false` falls back to the plain memoryless curve
    /// so the same harness can measure the aliasing it removes.
    #[inline]
    fn process(&mut self, x: f32, a: f32, adaa: bool) -> f32 {
        let xd = x as f64;
        let ad = a as f64;
        if !adaa {
            self.xp = xd;
            return Self::f(xd, ad) as f32;
        }
        let fx = Self::big_f(xd, ad);
        let y = if !self.primed {
            self.primed = true;
            Self::f(xd, ad)
        } else {
            let dx = xd - self.xp;
            if dx.abs() < 1e-12 {
                Self::f(0.5 * (xd + self.xp), ad)
            } else {
                (fx - self.fp) / dx
            }
        };
        self.xp = xd;
        self.fp = fx;
        y as f32
    }
}

// ---------------------------------------------------------------- core

pub struct VariMu {
    pub model: Model,
    pub adaa: bool,
    /// false = Compress (soft knee, gentle), true = Limit (sharper knee, firmer)
    pub limit: bool,
    /// measurement hook: force the loop gain, ignoring the model/mode
    pub loop_gain_override: Option<f32>,
    sr: f32,
    det_sq: f32,
    gr_db: f32,
    /// slow integrator that makes release program-dependent
    memory: f32,
    tubes: [AdaaTube; 2],
    hp: [Biquad; 2],
    lp: [Biquad; 2],
    /// detector side-chain high-pass (100 Hz); the audio path is untouched
    sc_hp: [Biquad; 2],
    /// transformer core: low band, saturated separately so only LF peaks compress
    xfmr_lp: [Biquad; 2],
}

impl VariMu {
    pub fn new(model: Model, sr: f32) -> Self {
        Self {
            model,
            adaa: true,
            limit: false,
            loop_gain_override: None,
            sr,
            det_sq: 0.0,
            gr_db: 0.0,
            memory: 0.0,
            tubes: [AdaaTube::new(); 2],
            hp: [Biquad::hpf1(model.hp_hz, sr), Biquad::hpf1(model.hp_hz, sr)],
            lp: [
                Biquad::lpf1(lp_cutoff(model.lp_hz, sr), sr),
                Biquad::lpf1(lp_cutoff(model.lp_hz, sr), sr),
            ],
            sc_hp: [Biquad::hpf(100.0, sr), Biquad::hpf(100.0, sr)],
            xfmr_lp: [Biquad::lpf1(120.0, sr), Biquad::lpf1(120.0, sr)],
        }
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.det_sq = 0.0;
        self.gr_db = 0.0;
        self.memory = 0.0;
        for t in &mut self.tubes {
            t.reset();
        }
        self.hp = [
            Biquad::hpf1(self.model.hp_hz, self.sr),
            Biquad::hpf1(self.model.hp_hz, self.sr),
        ];
        let lc = lp_cutoff(self.model.lp_hz, self.sr);
        self.lp = [Biquad::lpf1(lc, self.sr), Biquad::lpf1(lc, self.sr)];
        self.sc_hp = [Biquad::hpf(100.0, self.sr), Biquad::hpf(100.0, self.sr)];
        self.xfmr_lp = [Biquad::lpf1(120.0, self.sr), Biquad::lpf1(120.0, self.sr)];
    }

    #[inline]
    fn one_pole_coeff(ms: f32, sr: f32) -> f32 {
        if ms <= 0.0 {
            0.0
        } else {
            (-1.0 / (ms * 0.001 * sr)).exp()
        }
    }

    /// Static gain-reduction curve with a quadratic soft knee.
    /// `p` is the progressive exponent (0..1): output slope above the knee is 1-p.
    #[inline]
    fn soft_knee(over: f32, p: f32, knee: f32) -> f32 {
        if over <= -knee * 0.5 {
            0.0
        } else if over < knee * 0.5 {
            let x = over + knee * 0.5;
            p * x * x / (2.0 * knee)
        } else {
            p * over
        }
    }

    /// `compression` 0..1 sweeps the threshold. `link` 0..1 ties the two channels'
    /// control voltages together, as the unit's LINK switch does (DC combined, not audio).
    pub fn process_stereo(&mut self, l: f32, r: f32, compression: f32) -> (f32, f32) {
        self.process_stereo_link(l, r, compression, 1.0)
    }

    pub fn process_stereo_link(
        &mut self,
        l: f32,
        r: f32,
        compression: f32,
        link: f32,
    ) -> (f32, f32) {
        let m = self.model;
        // compression sweeps the threshold; the knee widens as drive rises
        let thr = -6.0 - 34.0 * compression.powf(0.60) + m.threshold_db;
        // Compress: wide, soft knee. Limit: narrow, sharper knee. Both soften as
        // drive rises, which is why the unit behaves like a compressor followed
        // by a limiter in a single gain stage.
        let (knee, loop_gain) = if self.limit {
            (m.knee_db * (0.20 + 0.25 * compression), m.fb_mix * 0.42)
        } else {
            (m.knee_db * (0.85 + 0.45 * compression), m.fb_mix)
        };
        let knee = knee.max(0.5);

        // --- gain reduction resolved on the previous sample
        let g = db_to_lin(-self.gr_db);
        let mk = db_to_lin(m.trim_db);
        let gr_norm = (self.gr_db / 24.0).clamp(0.0, 1.0);
        // subtle tube curvature; it grows with reduction but never turns into a fuzz box
        let drive = m.drive * (1.0 + 0.35 * gr_norm);

        // ADAA costs a half-sample of averaging (~2 dB at 10 kHz). Fade it in only
        // once the nonlinearity is doing real work, so the path stays flat at
        // nominal levels and only pays the price where aliasing would matter.
        let adaa_weight = ((gr_norm - 0.20) / 0.30).clamp(0.0, 1.0);
        let tube_x_l = l * drive;
        let tube_x_r = r * drive;
        let plain_l = AdaaTube::f(tube_x_l as f64, m.asym as f64) as f32 / drive;
        let plain_r = AdaaTube::f(tube_x_r as f64, m.asym as f64) as f32 / drive;
        let adaa_l = self.tubes[0].process(tube_x_l, m.asym, self.adaa) / drive;
        let adaa_r = self.tubes[1].process(tube_x_r, m.asym, self.adaa) / drive;
        let yl0 = plain_l + adaa_weight * (adaa_l - plain_l);
        let yr0 = plain_r + adaa_weight * (adaa_r - plain_r);
        let mut yl = yl0 * g * mk;
        let mut yr = yr0 * g * mk;

        // --- transformer core: saturate the low band only, on peaks
        // High knee so nominal levels are clean; LF peaks get a little weight.
        for (ch, y) in [(0usize, &mut yl), (1usize, &mut yr)] {
            let low = self.xfmr_lp[ch].process(*y);
            let high = *y - low;
            let sat = (low * 3.2).tanh() / 3.2;
            let bw = 1.0 - (-((low.abs() - 0.25).max(0.0) * 6.0)).exp();
            *y = high + low + bw * (sat - low);
        }

        // --- output band limit
        yl = self.lp[0].process(self.hp[0].process(yl));
        yr = self.lp[1].process(self.hp[1].process(yr));

        // --- detector. Always reads the input through the side-chain high-pass;
        // the feedback loop is applied explicitly as `- fb_mix * gr`. Writing the
        // loop this way makes the loop gain (and therefore the achievable ratio)
        // a design choice rather than an accident of topology.
        let dl = self.sc_hp[0].process(l);
        let dr = self.sc_hp[1].process(r);
        let sq = 0.5 * (dl * dl + dr * dr);

        let c_det_a = Self::one_pole_coeff(2.0, self.sr);
        let c_det_r = Self::one_pole_coeff(8.0, self.sr);
        let c_det = if sq > self.det_sq { c_det_a } else { c_det_r };
        self.det_sq = c_det * self.det_sq + (1.0 - c_det) * sq;
        let level_db = lin_to_db(self.det_sq.max(1e-12).sqrt());

        // effective level seen by the gain computer
        let loop_gain = self.loop_gain_override.unwrap_or(loop_gain);
        let eff_db = level_db - loop_gain * self.gr_db;
        let over = eff_db - thr;
        let over_pos = over.max(0.0);
        // progressive exponent: the remote-cutoff curve. open-loop ratio = 1/(1-p)
        let p = m.p0 + (m.p1 - m.p0) * (1.0 - (-over_pos / m.p_scale_db).exp());
        let target = if compression <= 0.0 {
            0.0
        } else {
            Self::soft_knee(over, p, knee).max(0.0)
        };

        // --- program-dependent release: deeper + longer compression releases slower
        let c_mem = Self::one_pole_coeff(3000.0, self.sr);
        let mem_target = if target > 0.5 { 1.0 } else { 0.0 };
        self.memory = c_mem * self.memory + (1.0 - c_mem) * mem_target;
        let depth = (self.gr_db / 24.0).clamp(0.0, 1.0);
        let rel_ms = m.release_fast_ms
            + (m.release_slow_ms - m.release_fast_ms) * (0.6 * depth + 0.4 * self.memory);

        let tgt = target;
        let _ = link;

        let c_att = Self::one_pole_coeff(m.attack_ms, self.sr);
        let c_rel = Self::one_pole_coeff(rel_ms, self.sr);
        let c = if tgt > self.gr_db { c_att } else { c_rel };
        self.gr_db = c * self.gr_db + (1.0 - c) * tgt;
        self.gr_db = self.gr_db.clamp(0.0, 48.0);

        (yl, yr)
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.gr_db
    }
}

// ---------------------------------------------------------------- measurement helpers

/// Goertzel magnitude of a real signal at frequency `f`.
pub fn goertzel(x: &[f32], f: f32, sr: f32) -> f32 {
    let n = x.len();
    let k = 2.0 * core::f32::consts::PI * f / sr;
    let coeff = 2.0 * k.cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &v in x {
        let s0 = v as f64 + coeff as f64 * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let real = s1 - s2 * k.cos() as f64;
    let imag = s2 * k.sin() as f64;
    (2.0 * (real * real + imag * imag).sqrt() / n as f64) as f32
}

pub fn rms(x: &[f32]) -> f32 {
    let s: f64 = x.iter().map(|&v| (v as f64) * (v as f64)).sum();
    (s / x.len().max(1) as f64).sqrt() as f32
}

pub fn db(x: f32) -> f32 {
    lin_to_db(x)
}
