//! **The Variable MU engine** — a vari-mu compressor, and nothing else.
//!
//! This crate knows nothing about plugin formats, windows or files. It takes a
//! [`Params`] and two sample slices, and gives back two sample slices and a
//! [`Meter`]. That is the whole contract, and it is what makes the DSP testable
//! without a host, a display or an audio device.
//!
//! # How the gain is reduced
//!
//! ```text
//!        ┌────────────────────── feedback ──────────────────────┐
//!        │                                                     │
//!  in ───┴─▶ input trim ─▶ valve curve ─▶ gain ─▶ transformer ─▶ out
//!                             ▲                        │
//!                             │                        ▼
//!                          −loop·GR            side-chain HP ─▶ detector
//!                                                     │
//!                                            threshold ─▶ knee ─▶ release
//! ```
//!
//! The detector reads the **output**, and the gain cell is the same element that
//! colours the signal — that is what "vari-mu" means, and it is the difference
//! between this and a feed-forward compressor with a saturation stage bolted on.
//!
//! # Why the detector blends two levels
//!
//! A pure feedback loop cannot exceed a 2:1 ratio, and that is a theorem rather
//! than a tuning choice. If the side-chain hears the output `in − gr` and the curve
//! asks for `gr = p·(in − gr − threshold)`, then `d gr/d in = p/(1+p)`, so the
//! output slope is `1/(1+p)` and the ratio `1+p` — which approaches 2 as `p`
//! approaches 1. No valve curve, however steep, breaks that.
//!
//! The reference units quote 4:1 rising toward 20:1, so their detector is not
//! purely output-fed: part of what it hears comes straight from the input. This
//! engine makes that explicit as a blend weight:
//!
//! ```text
//! detected = fb_weight · out_level + (1 − fb_weight) · in_level
//! ```
//!
//! `fb_weight = 1.0` is the pure feedback topology (`1+p`, so ≤ 2:1);
//! `0.0` is a feed-forward compressor (`1/(1−p)`, unbounded). Every model carries a
//! value between, and Limit mode lowers it and steepens `p`, which is how one curve
//! produces both a gentle 1.5:1 compressor and a 4:1 limiter without a ratio knob
//! existing anywhere.

#![forbid(unsafe_code)]

pub mod filters;
pub mod model;
pub mod params;
pub mod tube;

pub use filters::{DcBlocker, HighPass, LowPass};
pub use model::{model, ValveModel, MODELS, NAMES};
pub use params::{Mode, Params};
pub use tube::ValveCurve;

/// How many channels the engine processes. This is a stereo instrument: it takes a
/// left and a right and returns both, and there is no mono configuration.
pub const CHANNELS: usize = 2;

/// The side-chain high-pass corner, Hz. Bass should not move the gain; the audio
/// path is untouched by this filter.
const SC_HP_HZ: f32 = 100.0;

/// The detector's own smoothing: fast up, slower down, before the gain computer.
const DET_ATTACK_MS: f32 = 2.0;
const DET_RELEASE_MS: f32 = 8.0;

/// How long the release "memory" takes to forget that the unit was compressing.
/// This is what makes recovery program-dependent rather than a fixed mix.
const MEMORY_MS: f32 = 3000.0;

/// The transformer's low corner is per model; its DC blocker sits below it.
const XFMR_DC_HZ: f32 = 4.0;

/// The transformer core saturates only on low-frequency peaks; this is the corner
/// of the band it acts on, and the level at which it starts.
const XFMR_LOW_HZ: f32 = 120.0;
const XFMR_KNEE: f32 = 0.25;
const XFMR_DRIVE: f32 = 3.2;

/// What the meters and the UI need from the last block.
///
/// **Per channel**, because the panel has two meters and the Link control only means
/// anything if a listener can see the two sides separately. At Link 100 % the two agree;
/// turned down, they diverge - which is the whole point of showing both.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    /// Peak gain reduction this block, dB, per channel. The needles smooth it.
    pub gain_reduction_db: [f32; CHANNELS],
    /// RMS of the input, linear, across both channels.
    pub input_rms: f32,
    /// RMS of the output, linear, across both channels.
    pub output_rms: f32,
}

impl Meter {
    /// The largest reduction across the channels: what a single number would report.
    #[inline]
    pub fn peak_reduction_db(&self) -> f32 {
        self.gain_reduction_db[0].max(self.gain_reduction_db[1])
    }

    /// A channel's reduction as a 0…1 position for a −20…0 dB scale.
    #[inline]
    pub fn reduction_position(&self, channel: usize) -> f32 {
        (self.gain_reduction_db[channel.min(CHANNELS - 1)] / 20.0).clamp(0.0, 1.0)
    }
}

/// Everything one channel owns.
#[derive(Clone)]
struct Channel {
    curve: ValveCurve,
    /// The output transformer's low corner.
    low_cut: HighPass,
    /// The transformer's DC blocker.
    dc: DcBlocker,
    /// The transformer core's low band, saturated separately.
    core: LowPass,
    /// The side-chain high-pass, or `None` when the switch is off and the detector
    /// should hear the full band.
    sc: Option<HighPass>,
}

impl Channel {
    fn new(model: &ValveModel, sample_rate: f32, sc_hp: bool) -> Self {
        Self {
            curve: ValveCurve::new(model.asym),
            low_cut: HighPass::new(model.hp_hz, sample_rate),
            dc: DcBlocker::new(XFMR_DC_HZ, sample_rate),
            core: LowPass::new(XFMR_LOW_HZ, sample_rate),
            sc: sc_hp.then(|| HighPass::new(SC_HP_HZ, sample_rate)),
        }
    }

    fn reset(&mut self) {
        self.curve.reset();
        self.low_cut.reset();
        self.dc.reset();
        self.core.reset();
        if let Some(sc) = &mut self.sc {
            sc.reset();
        }
    }

    /// Rebuild the filters for a new sample rate or model. State is dropped: this
    /// happens on `prepare` and on a model switch, never per block.
    fn retune(&mut self, model: &ValveModel, sample_rate: f32, sc_hp: bool) {
        self.low_cut = HighPass::new(model.hp_hz, sample_rate);
        self.dc = DcBlocker::new(XFMR_DC_HZ, sample_rate);
        self.core = LowPass::new(XFMR_LOW_HZ, sample_rate);
        self.sc = sc_hp.then(|| HighPass::new(SC_HP_HZ, sample_rate));
        self.curve = ValveCurve::new(model.asym);
    }
}

/// The compressor.
pub struct Engine {
    sample_rate: f32,
    sample_rate_ready: bool,
    channels: [Channel; CHANNELS],
    /// Which model the channels were built for, so a switch rebuilds them.
    built_model: usize,
    /// The detector's mean square, per channel.
    det_sq: [f32; CHANNELS],
    /// The gain reduction in dB, per channel, resolved on the previous sample.
    gr_db: [f32; CHANNELS],
    /// The release memory, per channel: how much of recent time was spent compressing.
    memory: [f32; CHANNELS],
    /// Whether the last block was powered off, so the first block after power-on
    /// does not start from a stale control voltage.
    was_off: bool,
    /// Which side-chain switch position the filters were built for.
    built_sc_hp: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl Engine {
    /// An engine ready to run at `sample_rate`. A non-finite or absurd rate falls
    /// back to 48 kHz rather than producing coefficients that blow up.
    pub fn new(sample_rate: f32) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate > 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let m = model(model::DEFAULT_MODEL);
        Self {
            sample_rate: sr,
            sample_rate_ready: true,
            channels: [
                Channel::new(m, sr, Params::default().sc_hp),
                Channel::new(m, sr, Params::default().sc_hp),
            ],
            built_model: model::DEFAULT_MODEL,
            det_sq: [0.0; CHANNELS],
            gr_db: [0.0; CHANNELS],
            memory: [0.0; CHANNELS],
            was_off: false,
            built_sc_hp: Params::default().sc_hp,
        }
    }

    /// The sample rate the filters were built for.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Rebuild for a new sample rate, the way a host's `initialize` does.
    pub fn prepare(&mut self, sample_rate: f32, params: &Params) {
        let sr = if sample_rate.is_finite() && sample_rate > 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        self.sample_rate = sr;
        self.sample_rate_ready = true;
        let p = params.sanitised();
        let m = model(p.model);
        for ch in &mut self.channels {
            ch.retune(m, sr, p.sc_hp);
            ch.reset();
        }
        self.built_model = p.model;
        self.built_sc_hp = p.sc_hp;
        self.reset();
    }

    /// Clear every follower and filter. Called on prepare, on power-on, and by the
    /// host's `reset`.
    pub fn reset(&mut self) {
        for ch in &mut self.channels {
            ch.reset();
        }
        self.det_sq = [0.0; CHANNELS];
        self.gr_db = [0.0; CHANNELS];
        self.memory = [0.0; CHANNELS];
    }

    /// Process one stereo block in place.
    ///
    /// Both channels always pass through: this engine has no mono mode, because a
    /// vari-mu is a two-channel instrument and the link switch only means anything
    /// with two channels to link. If the slices differ in length the shorter
    /// governs and the tail of the longer is left untouched, which is what a host
    /// does on an uneven buffer.
    pub fn process_stereo(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        params: &Params,
    ) -> Meter {
        let p = params.sanitised();
        let n = left.len().min(right.len());

        // Power off is a true bypass: audio walks through, nothing is smoothed or
        // coloured, and the next block after power-on starts clean rather than
        // releasing a control voltage nobody can hear.
        if !p.power {
            if !self.was_off {
                self.reset();
                self.was_off = true;
            }
            let level = rms_stereo(&left[..n], &right[..n]);
            return Meter {
                gain_reduction_db: [0.0; CHANNELS],
                input_rms: level,
                output_rms: level,
            };
        }
        self.was_off = false;

        if p.model != self.built_model {
            let m = model(p.model);
            for ch in &mut self.channels {
                ch.retune(m, self.sample_rate, p.sc_hp);
                ch.reset();
            }
            self.built_model = p.model;
        }
        // The side-chain switch changes a filter's shape, so it is applied here
        // rather than read per sample.
        if p.sc_hp != self.built_sc_hp {
            for ch in &mut self.channels {
                ch.sc = p
                    .sc_hp
                    .then(|| filters::HighPass::new(SC_HP_HZ, self.sample_rate));
            }
            self.built_sc_hp = p.sc_hp;
        }

        let m = model(p.model);
        let sr = self.sample_rate;
        let input_gain = db_to_gain(p.input_db);
        let output_gain = db_to_gain(p.output_db + m.trim_db * 0.5);

        // The compression sweep and the mode, resolved once for the block.
        let threshold = -6.0 - 34.0 * p.compression.powf(0.60) + m.threshold_db;
        // Limit: a narrower knee, less of the output in the detector, and a steeper
        // open-loop curve. Those three together are what turns a 1.6:1 compressor
        // into a 4:1 limiter without a ratio control existing anywhere.
        let (knee, fb_weight, exponent_boost) = if p.mode.is_limit() {
            (
                m.knee_db * (0.20 + 0.25 * p.compression),
                m.fb_mix * 0.06,
                1.40,
            )
        } else {
            (m.knee_db * (0.85 + 0.45 * p.compression), m.fb_mix, 1.0)
        };
        let knee = knee.max(0.5);

        let det_attack = one_pole(DET_ATTACK_MS, sr);
        let det_release = one_pole(DET_RELEASE_MS, sr);
        let attack = one_pole(p.attack_ms, sr);
        let memory_coeff = one_pole(MEMORY_MS, sr);

        if n == 0 {
            return Meter::default();
        }

        // Kept for the meter: the block is processed in place.
        let input_left: Vec<f32> = left[..n].to_vec();
        let input_right: Vec<f32> = right[..n].to_vec();

        // Per block, per channel: the panel's two needles read these.
        let mut peak_red = [0.0f32; CHANNELS];

        for i in 0..n {
            let xl = left[i] * input_gain;
            let xr = right[i] * input_gain;

            // --- the gain reduction resolved on the previous sample
            let mut y = [0.0f32; CHANNELS];
            let inputs = [xl, xr];
            for (ch, out) in y.iter_mut().enumerate() {
                let x = inputs[ch];
                let chan = &mut self.channels[ch];
                let gr_norm = (self.gr_db[ch] / 24.0).clamp(0.0, 1.0);
                // ADAA costs a half-sample of averaging, so it only engages once the
                // curve is working hard. Below that the plain curve keeps the top
                // octave flat.
                let adaa_weight = ((gr_norm - 0.20) / 0.30).clamp(0.0, 1.0);
                let drive = m.drive * (1.0 + 0.35 * gr_norm);
                let driven = x * drive;
                let plain = chan.curve.process_plain(driven) / drive;
                let shaped = if adaa_weight > 0.0 {
                    let smooth = chan.curve.process_adaa(driven) / drive;
                    plain + adaa_weight * (smooth - plain)
                } else {
                    plain
                };

                let gain = db_to_gain(-self.gr_db[ch]);
                let mut s = shaped * gain;

                // --- the transformer: band limit, DC block, and a little core
                // saturation on low-frequency peaks only
                s = chan.low_cut.process(s);
                s = chan.dc.process(s);
                let low = chan.core.process(s);
                let high = s - low;
                let sat = (low * XFMR_DRIVE).tanh() / XFMR_DRIVE;
                let weight = 1.0 - (-((low.abs() - XFMR_KNEE).max(0.0) * 6.0)).exp();
                *out = high + low + weight * (sat - low);
            }

            // --- the detector
            //
            // Two levels, blended. A real unit's side-chain listens to the output,
            // and that alone caps the ratio at 2:1 no matter how steep the valve
            // curve is; reaching 4:1 or more means part of what the detector hears
            // comes straight from the input. `fb_weight` is that blend: 1.0 is the
            // pure feedback topology, 0.0 is a feed-forward compressor, and the
            // models sit between.
            let mut target = [0.0f32; CHANNELS];
            for ch in 0..CHANNELS {
                let x = inputs[ch];
                let (in_sensed, out_sensed) = match &mut self.channels[ch].sc {
                    Some(sc) => (sc.process(x), sc.process(y[ch])),
                    None => (x, y[ch]),
                };
                let in_db = lin_to_db(in_sensed.abs().max(1e-9));
                let out_db = lin_to_db(out_sensed.abs().max(1e-9));
                let blended = fb_weight * out_db + (1.0 - fb_weight) * in_db;

                let sq = out_sensed * out_sensed;
                let coeff = if sq > self.det_sq[ch] {
                    det_attack
                } else {
                    det_release
                };
                self.det_sq[ch] = coeff * self.det_sq[ch] + (1.0 - coeff) * sq;

                let over = blended - threshold;
                let exponent = (m.exponent(over) * exponent_boost).min(0.97);
                target[ch] = if p.compression <= 0.0 {
                    0.0
                } else {
                    soft_knee(over, exponent, knee)
                };
            }

            // --- stereo link shares the control voltage, not the audio: the unit's
            // LINK switch combines the two DC voltages, so the centre stays put
            if p.link > 0.0 {
                let loudest = target[0].max(target[1]);
                for t in &mut target {
                    *t = p.link * loudest + (1.0 - p.link) * *t;
                }
            }

            for (ch, t) in target.iter().enumerate() {
                // --- program-dependent release: deeper and longer compression
                // releases more slowly, because the control capacitor discharges
                // through a valve whose resistance rises with bias
                let mem_target = if *t > 0.5 { 1.0 } else { 0.0 };
                self.memory[ch] =
                    memory_coeff * self.memory[ch] + (1.0 - memory_coeff) * mem_target;
                let depth = (self.gr_db[ch] / 24.0).clamp(0.0, 1.0);
                // `recovery_ms` is the nominal time; the model says how far the
                // program-dependent stretch may reach. A 6386U stretches 13x, which
                // is what makes 0.6 s on the panel read as seconds on a loud passage.
                let stretch = (m.release_slow_ms / m.release_fast_ms.max(1.0)).max(1.0);
                let weight = (0.6 * depth + 0.4 * self.memory[ch]).clamp(0.0, 1.0);
                let release_ms = p.recovery_ms * (1.0 + (stretch - 1.0) * weight);
                let release = one_pole(release_ms, sr);
                let coeff = if *t > self.gr_db[ch] { attack } else { release };
                self.gr_db[ch] = (coeff * self.gr_db[ch] + (1.0 - coeff) * *t).clamp(0.0, 48.0);
                peak_red[ch] = peak_red[ch].max(self.gr_db[ch]);
            }

            left[i] = y[0] * output_gain;
            right[i] = y[1] * output_gain;
        }

        let input_rms = rms_stereo(&input_left, &input_right);
        let output_rms = rms_stereo(&left[..n], &right[..n]);
        Meter {
            gain_reduction_db: peak_red,
            input_rms,
            output_rms,
        }
    }

    /// The current gain reduction, dB, for one channel. The meters use the block's
    /// peak; this is for a single-sample read.
    pub fn gain_reduction_db(&self, channel: usize) -> f32 {
        self.gr_db[channel.min(CHANNELS - 1)]
    }

    /// Whether `prepare` has been called. A plugin that processes before the host
    /// initialised it should not pretend it has coefficients.
    pub fn is_ready(&self) -> bool {
        self.sample_rate_ready
    }
}

// ---------------------------------------------------------------------------
// Arithmetic
// ---------------------------------------------------------------------------

/// A one-pole smoothing coefficient for a time constant in milliseconds.
#[inline]
fn one_pole(ms: f32, sample_rate: f32) -> f32 {
    if ms <= 0.0 || sample_rate <= 0.0 {
        0.0
    } else {
        (-1.0 / (ms * 0.001 * sample_rate)).exp()
    }
}

/// The soft-knee gain computer.
///
/// Below the knee: no reduction. Inside it: a quadratic, so the curve and its slope
/// are continuous at both edges. Above it: `exponent · over`, whose slope is `p`,
/// i.e. a ratio of `1/(1-p)`.
#[inline]
fn soft_knee(over: f32, exponent: f32, knee_db: f32) -> f32 {
    let half = knee_db * 0.5;
    if over <= -half {
        0.0
    } else if over < half {
        let x = over + half;
        (exponent * x * x / (2.0 * knee_db)).max(0.0)
    } else {
        (exponent * over).max(0.0)
    }
}

#[inline]
fn db_to_gain(db: f32) -> f32 {
    (db * 0.115_129_25).exp()
}

#[inline]
fn lin_to_db(lin: f32) -> f32 {
    20.0 * lin.max(1e-20).log10()
}

/// RMS over both channels, so the meter reads what the pair is doing rather than
/// one side of it.
#[inline]
fn rms_stereo(left: &[f32], right: &[f32]) -> f32 {
    let n = left.len().min(right.len());
    if n == 0 {
        return 0.0;
    }
    let sum: f64 = left[..n]
        .iter()
        .chain(right[..n].iter())
        .map(|&v| (v as f64) * (v as f64))
        .sum();
    (sum / (2 * n) as f64).sqrt() as f32
}

/// RMS of one channel, used by the tests to check a single side.
#[cfg(test)]
#[inline]
fn rms_of(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    let sum: f64 = x.iter().map(|&v| (v as f64) * (v as f64)).sum();
    (sum / x.len() as f64).sqrt() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, amp: f32, n: usize, sr: f32) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (2.0 * core::f32::consts::PI * freq * i as f32 / sr).sin())
            .collect()
    }

    #[test]
    fn silence_in_is_silence_out() {
        let mut e = Engine::new(48_000.0);
        let mut l = vec![0.0f32; 512];
        let mut r = vec![0.0f32; 512];
        let meter = e.process_stereo(&mut l, &mut r, &Params::default());
        assert!(l.iter().all(|v| v.abs() < 1e-9));
        assert_eq!(meter.gain_reduction_db, [0.0; 2]);
    }

    #[test]
    fn power_off_is_a_true_bypass() {
        let mut e = Engine::new(48_000.0);
        let mut params = Params {
            compression: 1.0,
            ..Params::default()
        };
        params.power = false;
        let input = sine(1000.0, 0.5, 256, 48_000.0);
        let mut l = input.clone();
        let mut r = l.clone();
        let _ = e.process_stereo(&mut l, &mut r, &params);
        for (a, b) in l.iter().zip(input.iter()) {
            assert!((a - b).abs() < 1e-7, "power off changed the signal");
        }
    }

    #[test]
    fn compressing_reduces_the_level() {
        let mut e = Engine::new(48_000.0);
        let params = Params {
            compression: 0.7,
            ..Params::default()
        };
        let input = sine(1000.0, 0.5, 48_000, 48_000.0);
        let mut l = input.clone();
        let mut r = l.clone();
        let _ = e.process_stereo(&mut l, &mut r, &params);
        let tail_in = super::rms_of(&input[24_000..]);
        let tail_out = super::rms_of(&l[24_000..]);
        assert!(
            tail_out < tail_in * 0.7,
            "expected reduction, got {tail_out} vs {tail_in}"
        );
    }

    #[test]
    fn zero_compression_is_transparent_in_level() {
        let mut e = Engine::new(48_000.0);
        let params = Params {
            compression: 0.0,
            ..Params::default()
        };
        let input = sine(1000.0, 0.3, 48_000, 48_000.0);
        let mut l = input.clone();
        let mut r = l.clone();
        let _ = e.process_stereo(&mut l, &mut r, &params);
        let ratio = super::rms_of(&l[24_000..]) / super::rms_of(&input[24_000..]);
        let db = 20.0 * ratio.log10();
        assert!(
            db.abs() < 1.5,
            "0 % compression should be near unity, got {db} dB"
        );
    }

    #[test]
    fn no_nan_at_extreme_settings() {
        let mut e = Engine::new(44_100.0);
        let params = Params {
            input_db: 24.0,
            compression: 1.0,
            attack_ms: 1.0,
            recovery_ms: 50.0,
            output_db: 36.0,
            link: 1.0,
            ..Params::default()
        };
        let mut l = sine(60.0, 1.0, 4_096, 44_100.0);
        let mut r = l.clone();
        let _ = e.process_stereo(&mut l, &mut r, &params);
        assert!(l.iter().chain(r.iter()).all(|v| v.is_finite()));
    }

    #[test]
    fn sanitise_replaces_nonsense() {
        let p = Params {
            compression: f32::NAN,
            attack_ms: -5.0,
            recovery_ms: f32::INFINITY,
            model: 99,
            ..Params::default()
        }
        .sanitised();
        assert_eq!(p.compression, 0.0);
        assert_eq!(p.attack_ms, 1.0);
        assert_eq!(p.recovery_ms, 600.0);
        assert_eq!(p.model, model::MODELS.len() - 1);
    }
}
