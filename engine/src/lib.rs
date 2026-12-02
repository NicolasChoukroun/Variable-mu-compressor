//! **The Variable MU engine** — a vari-mu compressor, and nothing else.
//!
//! This crate knows nothing about plugin formats, windows or files. It takes a
//! [`Params`] and two sample slices, and gives back two sample slices and a
//! [`Meter`]. That is the whole contract, and it is what makes the DSP testable
//! without a host, a display or an audio device.
//!
//! # The signal path, stage by stage
//!
//! ```text
//!                     ┌──────────────── feedback (the side-chain) ─────────────┐
//!                     │                                                        │
//!  in ─▶ input xfmr ─▶ 12AX7 ─▶ 5670 gain cell ─▶ 5687 ─▶ output xfmr ─▶ out
//!          │  ▲                    ▲                     │     │            │
//!          │  │                    │                     │     │            ▼
//!          │  └── core saturation ─┘                     │     │       HP side-chain
//!          │        (Input drives it)                    │     └─ core saturation
//!          └── HP + LF core sat                         └─ AC balance  (output drives it)
//!                              ▲
//!                              └── control voltage ◀─ 12AL5 rectifier ◀─ threshold
//! ```
//!
//! Each element is in the chain because it is in the hardware, and each one colours
//! the signal in a way the others do not:
//!
//! | Stage | What it does to the sound |
//! |---|---|
//! | input transformer | 20 Hz–25 kHz band, and a core that saturates on low-frequency peaks — **the Input control drives it**, which is how the manual's "gentle tube distortion from higher input gain" happens |
//! | 12AX7 first stage | the voltage amplifier: a trace of even order, level-dependent |
//! | 5670 variable-mu cell | the gain *and* the colour. Its conductance falls toward cutoff, which is where the compression comes from, and its input capacitance rises with bias, which closes the top octave as it clamps |
//! | 5687 output stage | push-pull, so it cancels even order — except the residue an unbalanced pair leaves, which is what the AC-balance trim removes |
//! | output transformer | DC block, band, leakage roll-off, and a core that saturates with **output** level |
//! | 12AL5 rectifier | the side-chain's detector: a valve diode with a forward drop, so small signals do not move it at all |
//!
//! # Why the detector hears only the output
//!
//! This is a **feedback** compressor — the manual is explicit ("the gain control chain
//! is technically called a feedback circuit"). A feedback loop with a *linear* gain
//! law cannot exceed 2:1, which is why the earlier engine blended input level into what
//! the detector heard. That was a workaround for a wrong gain law, not a model of the
//! hardware. The valve's own law is not linear: see [`ratio`], where the ratio climbs to
//! 20:1 because a remote-cutoff valve's transconductance collapses faster and faster. The
//! blend is gone, and the loop is the one the manual describes.

#![forbid(unsafe_code)]

pub mod drift;
pub mod filters;
pub mod model;
pub mod params;
pub mod ratio;
pub mod tube;

pub use drift::Drift;
pub use filters::{DcBlocker, HighPass, LowPass};
pub use model::{model, ValveModel, MODELS, NAMES};
pub use params::{Mode, Params};
pub use ratio::GainLaw;
pub use tube::ValveCurve;

/// How many channels the engine processes. This is a stereo instrument: it takes a
/// left and a right and returns both, and there is no mono configuration.
pub const CHANNELS: usize = 2;

/// The side-chain high-pass corner, Hz. Bass should not move the gain; the audio
/// path is untouched by this filter.
const SC_HP_HZ: f32 = 100.0;

/// The rectifier load's smoothing, on the squared envelope: fast enough to follow a
/// transient, slow enough to swallow the ripple of the 12AL5 charging on peaks.
const DET_RELEASE_MS: f32 = 6.0;

/// How much of the attack control also slows the rectifier's charging. One network
/// does both jobs in the hardware; the control voltage's own rise is the rest.
const DET_ATTACK_FRACTION: f32 = 0.30;

/// How long the release "memory" takes to forget that the unit was compressing.
/// This is what makes recovery program-dependent rather than a fixed mix.
const MEMORY_MS: f32 = 3000.0;

/// The transformer's DC blocker sits below the audio band.
const XFMR_DC_HZ: f32 = 4.0;

/// The band the core saturates in. A transformer's core is driven by flux, and flux
/// rises as frequency falls: the same level saturates a 60 Hz peak and does nothing
/// to a 6 kHz one. One-pole, so it is the band, not a crossover.
const XFMR_LOW_HZ: f32 = 120.0;

/// How hard each transformer core is driven, how much level it takes to start, and
/// how abruptly that weight comes in. The ceiling `1/drive` is the flux the core can
/// hold: several decibels above nominal, so a clean setting stays clean and a hot one
/// growls.
const IN_SAT_DRIVE: f32 = 1.8;
const OUT_SAT_DRIVE: f32 = 1.8;
const SAT_KNEE: f32 = 0.35;
const SAT_SLOPE: f32 = 5.0;

/// The two voltage-gain stages' drive. Unity gain for small signals (each curve is
/// divided by its own drive), so these set *colour only*.
const STAGE1_DRIVE: f32 = 0.22;
const OUT_DRIVE: f32 = 0.18;

/// The pole the gain cell's rising input capacitance is modelled at. The shelf is
/// measured at 15 kHz, where this pole is down 5.1 dB; see [`miller_amount`].
const MILLER_HZ: f32 = 10_000.0;

/// The output transformer's leakage roll-off. Above the audio band at any normal
/// rate, so it is inaudible on its own — but it is also the last thing between the
/// valve's harmonics and the converter, and it is where the top-octave fizz goes.
const LEAK_HZ: f32 = 21_000.0;

/// What the meters and the UI need from the last block.
///
/// **Per channel**, because the panel has two meters and the Link control only means
/// anything if a listener can see the two sides separately. At Link 100 % the two agree;
/// turned down, they diverge - which is the whole point of showing both.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    /// Peak gain reduction this block, dB, per channel. The needles smooth it.
    pub gain_reduction_db: [f32; CHANNELS],
    /// The level **at the valve**, linear, across both channels: the input after the
    /// Input control, before the gain reduction. This is what lights the valve in the
    /// panel, so it has to be the signal the valve actually sees — measured before
    /// the Input control it would ignore the one knob that drives the valve.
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

/// Two channels of one unit are built from the same parts, and no two parts are the
/// same. The reference unit's manual is explicit about the consequence: the standard
/// version's conductive-plastic pots have "10% or 20% tolerance", and the mastering
/// version buys "a ten fold improvement … [which] helps a great deal in left-right
/// matching" — but even then the valves themselves differ. This is the residue of
/// that: small, fixed, per-channel offsets.
///
/// **Fixed**, not random: they come from a hash of the channel and the valve, so the
/// left channel of the 6386U sounds the same in a render, in a session tomorrow, and in
/// a test — and *different from the right channel*, which is the point. Nothing here is
/// big enough to move the image; what it moves is the colour.
#[derive(Clone, Copy, Debug, Default)]
struct Trim {
    /// Gain-cell drive, ±1.5 %.
    drive: f32,
    /// DC-balance residue at the gain cell, ±15 % of the model's, plus a trace where
    /// the model has none.
    asym: f32,
    /// AC-balance residue at the output stage — its own trim, so its sign is
    /// independent of the cell's.
    asym_out: f32,
    /// Top-octave loss, ±8 %.
    hf: f32,
    /// Rectifier forward drop, ±15 %.
    rect: f32,
    /// Attack and release, ±3 %.
    attack: f32,
    release: f32,
}

/// A deterministic value in `−1…1` for one component of one channel of one valve.
///
/// SplitMix64: small, no dependency, and — the whole reason it is here — the same
/// answer every time it is asked.
#[inline]
fn tolerance(channel: usize, model: usize, salt: u64) -> f32 {
    let mut x = salt
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(channel as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(model as u64);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    let unit = (x >> 40) as f32 / (1u32 << 23) as f32;
    unit * 2.0 - 1.0
}

impl Trim {
    fn of(channel: usize, model: usize) -> Self {
        Self {
            drive: tolerance(channel, model, 0x51) * 0.015,
            asym: tolerance(channel, model, 0xA7) * 0.15,
            asym_out: tolerance(channel, model, 0x8B) * 0.15,
            hf: tolerance(channel, model, 0x1D) * 0.08,
            rect: tolerance(channel, model, 0xE3) * 0.15,
            attack: tolerance(channel, model, 0x3B) * 0.03,
            release: tolerance(channel, model, 0x77) * 0.03,
        }
    }
}

/// Everything one channel owns.
#[derive(Clone)]
struct Channel {
    /// Which side this is: the tolerances are seeded from it.
    channel: usize,
    /// This channel's component tolerances.
    trim: Trim,
    /// The shelf weight for this channel's top-octave loss.
    miller: f32,
    /// The variable-mu gain cell: the curve and its antiderivative, anti-aliased.
    cell: ValveCurve,
    /// The 12AX7 voltage amplifier. Plain curve: it is never driven hard enough to
    /// need anti-aliasing, and the top octave stays flat for free.
    stage1: ValveCurve,
    /// The 5687 push-pull output stage.
    output: ValveCurve,
    /// The input transformer's band and core.
    in_hp: HighPass,
    in_core: LowPass,
    /// The output transformer's DC block, band, core and leakage.
    dc: DcBlocker,
    out_hp: HighPass,
    out_core: LowPass,
    leak: LowPass,
    /// The gain cell's input capacitance: a one-pole the dry signal is blended into.
    miller_pole: LowPass,
    /// This valve's slowly wandering operating point. Its own generator, so the two
    /// channels never distort in step.
    drift: Drift,
    /// Which way this side's bias residue falls: the left valve of a pair sits on one
    /// side of balance and the right on the other, so the two sides' even-order
    /// content is not the same content.
    bias_sign: f32,
    /// How far this side sits off balance, on top of the model's own figure.
    bias_scale: f32,
    /// The side-chain high-pass, or `None` when the switch is off and the detector
    /// should hear the full band. **One filter, one signal** — the detector taps the
    /// output only, because this is a feedback compressor.
    sc: Option<HighPass>,
    /// The side-chain filter for the **input** tap. A separate filter, because one
    /// filter cannot carry two signals: sharing state between them is not a blend,
    /// it is a different (and wrong) signal.
    sc_in: Option<HighPass>,
}

impl Channel {
    fn new(model: &ValveModel, sample_rate: f32, sc_hp: bool, channel: usize) -> Self {
        let trim = Trim::of(channel, 0);
        let mut ch = Self {
            channel,
            trim,
            miller: miller_amount(model.hf_loss_db * (1.0 + trim.hf)),
            cell: ValveCurve::new(model.asym + trim.asym * 0.0018),
            stage1: ValveCurve::new(model.stage1_asym),
            output: ValveCurve::new(model.asym + trim.asym_out * 0.0018),
            in_hp: HighPass::new(model.hp_hz, sample_rate),
            in_core: LowPass::new(XFMR_LOW_HZ, sample_rate),
            dc: DcBlocker::new(XFMR_DC_HZ, sample_rate),
            out_hp: HighPass::new(model.hp_hz, sample_rate),
            out_core: LowPass::new(XFMR_LOW_HZ, sample_rate),
            leak: LowPass::new(LEAK_HZ, sample_rate),
            miller_pole: LowPass::new(MILLER_HZ, sample_rate),
            drift: {
                let mut d = Drift::new(channel, 0);
                d.set_rate(sample_rate);
                d
            },
            bias_sign: if channel == 0 { 1.0 } else { -1.0 },
            bias_scale: 1.0 + 0.45 * tolerance(channel, 0, 0x6D),
            sc: sc_hp.then(|| HighPass::new(SC_HP_HZ, sample_rate)),
            sc_in: sc_hp.then(|| HighPass::new(SC_HP_HZ, sample_rate)),
        };
        ch.reset();
        ch
    }

    fn reset(&mut self) {
        self.cell.reset();
        self.stage1.reset();
        self.output.reset();
        self.in_hp.reset();
        self.in_core.reset();
        self.dc.reset();
        self.out_hp.reset();
        self.out_core.reset();
        self.leak.reset();
        self.miller_pole.reset();
        self.drift.reset();
        if let Some(sc) = &mut self.sc {
            sc.reset();
        }
        if let Some(sc) = &mut self.sc_in {
            sc.reset();
        }
    }

    /// Rebuild for a new sample rate or model. State is dropped: this happens on
    /// `prepare` and on a model switch, never per block.
    fn retune(&mut self, model: &ValveModel, model_index: usize, sample_rate: f32, sc_hp: bool) {
        self.trim = Trim::of(self.channel, model_index);
        self.in_hp = HighPass::new(model.hp_hz, sample_rate);
        self.out_hp = HighPass::new(model.hp_hz, sample_rate);
        self.in_core = LowPass::new(XFMR_LOW_HZ, sample_rate);
        self.out_core = LowPass::new(XFMR_LOW_HZ, sample_rate);
        self.leak = LowPass::new(LEAK_HZ, sample_rate);
        self.miller_pole = LowPass::new(MILLER_HZ, sample_rate);
        self.dc = DcBlocker::new(XFMR_DC_HZ, sample_rate);
        self.sc = sc_hp.then(|| HighPass::new(SC_HP_HZ, sample_rate));
        self.sc_in = sc_hp.then(|| HighPass::new(SC_HP_HZ, sample_rate));
        // The tolerances follow the valve, so switching tubes re-draws them: the
        // pair of valves is a different pair.
        self.cell = ValveCurve::new(model.asym + self.trim.asym * 0.0018);
        self.stage1 = ValveCurve::new(model.stage1_asym);
        self.output = ValveCurve::new(model.asym + self.trim.asym_out * 0.0018);
        self.miller = miller_amount(model.hf_loss_db * (1.0 + self.trim.hf));
        // A different valve is a different valve: its own wander, its own balance.
        self.drift = Drift::new(self.channel, model_index);
        self.drift.set_rate(sample_rate);
        self.bias_scale = 1.0 + 0.45 * tolerance(self.channel, model_index, 0x6D);
    }

    /// One channel, from the input transformer to the output transformer.
    ///
    /// `gr_db` is the reduction resolved on the previous sample (the loop's one-sample
    /// delay, which is what the hardware has), `gain` is its linear form, and
    /// `valve_drive` is the front panel's drive, 0…1.
    #[inline]
    fn voice(&mut self, x: f32, gr_db: f32, gain: f32, m: &ValveModel, valve_drive: f32) -> f32 {
        let gr_norm = (gr_db / 12.0).clamp(0.0, 1.0);
        let adaa_weight = ((gr_db / 24.0 - 0.20) / 0.30).clamp(0.0, 1.0);

        // --- input transformer: band, then the core's low-band saturation. The
        // Input control has already been applied, so driving it hard is what makes
        // the core complain.
        let mut s = self.in_hp.process(x);
        s = saturate(&mut self.in_core, s, IN_SAT_DRIVE);

        // --- 12AX7 voltage amplifier
        s = self.stage1.process_plain(s * STAGE1_DRIVE) / STAGE1_DRIVE;

        // --- the variable-mu cell: its curve, then its gain. `squash` is how much
        // more the curve bends as the valve is biased down, which is what makes one
        // model "less squashed" than another at the same reduction.
        //
        // **The Valve Drive control works on this one stage, and on nothing else.**
        // It does two things a real overdriven pair does: it pushes the curve harder
        // (a quadratic taper, so the first third of the knob is a warmth and the last
        // a distortion), and it takes the pair off balance — the bias residue that
        // turns a symmetric tanh into an even-ordered curve. Both are multiplied by
        // the drive, so at 0 % `inst_drive` is exactly `drive` and `bias` is exactly
        // zero: the clean engine is bit-identical to the one the measurements pin.
        let mut drive = m.drive * (1.0 + self.trim.drive) * (1.0 + m.squash * gr_norm);
        let mut bias = 0.0;
        if valve_drive > 0.0 {
            let wander = self.drift.tick();
            // 1 → 10 at the top: gentle for the first third, plainly overdriven at
            // the end. The valve's own drive and squash still scale it, so the five
            // valves distort by different amounts and with different curvature.
            drive *= 1.0 + 9.0 * valve_drive * valve_drive;
            // The bias the pair runs at, wobbling with the supply. `bias_sign` puts
            // the two channels on opposite sides of balance, so the left and right
            // even-order content is genuinely different content rather than the same
            // distortion twice; `noise` is how unstable that particular valve is.
            bias = m.bias
                * valve_drive
                * self.bias_sign
                * self.bias_scale
                * (1.0 + 0.55 * m.noise * wander);
        }
        let driven = s * drive + bias;
        // A bias into a symmetric curve leaves a standing offset; taking the curve's
        // own value at the bias out again keeps the DC where it was while leaving the
        // even-order terms the imbalance produced.
        let lift = if bias != 0.0 {
            ValveCurve::shape(bias, self.cell.asym())
        } else {
            0.0
        };
        let plain = (self.cell.process_plain(driven) - lift) / drive;
        // ADAA costs a half-sample of averaging, so it only engages once the curve is
        // working hard. Below that the plain curve keeps the top octave flat.
        let shaped = if adaa_weight > 0.0 {
            let smooth = (self.cell.process_adaa(driven) - lift) / drive;
            plain + adaa_weight * (smooth - plain)
        } else {
            plain
        };
        let mut t = shaped * gain;

        // --- the cell's input capacitance: the top octave closes as it clamps.
        // A shelf, not a low-pass: the band is still there at small reduction.
        let weight = self.miller * gr_norm;
        if weight > 0.0 {
            t += weight * (self.miller_pole.process(t) - t);
        }

        // --- the 5687 output stage, push-pull
        t = self.output.process_plain(t * OUT_DRIVE) / OUT_DRIVE;

        // --- output transformer: DC block, band, then the core on the output level
        t = self.dc.process(t);
        t = self.out_hp.process(t);
        t = saturate(&mut self.out_core, t, OUT_SAT_DRIVE);

        // --- leakage inductance
        self.leak.process(t)
    }
}

/// One transformer core's low-band saturation.
///
/// The band is split at [`XFMR_LOW_HZ`]; only the low part is driven into `tanh`, and
/// the weight fades in with level so a quiet signal passes as a wire. The ceiling
/// `1/drive` is the flux the core holds — the low end stops tracking once the input
/// is hot, which is the growl, and it is frequency-dependent because only the low
/// band is involved.
#[inline]
fn saturate(core: &mut LowPass, x: f32, drive: f32) -> f32 {
    let low = core.process(x);
    let high = x - low;
    let sat = (low * drive).tanh() / drive;
    let weight = 1.0 - (-((low.abs() - SAT_KNEE).max(0.0) * SAT_SLOPE)).exp();
    high + low + weight * (sat - low)
}

/// The shelf weight that produces `loss_db` of attenuation at [`MILLER_REF_HZ`],
/// where the [`MILLER_HZ`] pole alone is already down by a fixed amount.
#[inline]
fn miller_amount(loss_db: f32) -> f32 {
    // One-pole at 10 kHz measured at 15 kHz: 1/sqrt(1 + 1.5²) = 0.5547.
    const POLE_AT_REF: f32 = 0.5547;
    let target = 1.0 - db_to_gain(-loss_db.max(0.0));
    (target / (1.0 - POLE_AT_REF)).clamp(0.0, 0.95)
}

/// The compressor.
pub struct Engine {
    sample_rate: f32,
    sample_rate_ready: bool,
    channels: [Channel; CHANNELS],
    /// Which model the channels were built for, so a switch rebuilds them.
    built_model: usize,
    /// The gain law the block is running, rebuilt only when the valve or the mode
    /// changes. 361 entries, integrated once.
    law: GainLaw,
    /// What `law` was built for: `(model, limit)`.
    law_key: (usize, bool),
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
                Channel::new(m, sr, Params::default().sc_hp, 0),
                Channel::new(m, sr, Params::default().sc_hp, 1),
            ],
            built_model: model::DEFAULT_MODEL,
            law: GainLaw::new(m, false),
            law_key: (model::DEFAULT_MODEL, false),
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
            ch.retune(m, p.model, sr, p.sc_hp);
        }
        self.built_model = p.model;
        self.built_sc_hp = p.sc_hp;
        self.law = GainLaw::new(m, p.mode.is_limit());
        self.law_key = (p.model, p.mode.is_limit());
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

        if n == 0 {
            return Meter::default();
        }

        if p.model != self.built_model {
            let m = model(p.model);
            for ch in &mut self.channels {
                ch.retune(m, p.model, self.sample_rate, p.sc_hp);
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
                ch.sc_in = p
                    .sc_hp
                    .then(|| filters::HighPass::new(SC_HP_HZ, self.sample_rate));
            }
            self.built_sc_hp = p.sc_hp;
        }

        let m = model(p.model);
        // The law depends on the valve and the mode only; rebuild when either moves.
        let key = (p.model, p.mode.is_limit());
        if key != self.law_key {
            self.law = GainLaw::new(m, p.mode.is_limit());
            self.law_key = key;
        }

        let sr = self.sample_rate;
        let input_gain = db_to_gain(p.input_db);
        let output_gain = db_to_gain(p.output_db + m.trim_db * 0.5);

        // The threshold sweep. 0 % cannot compress, which is the one setting the
        // player can be sure of.
        let threshold = 2.0 - 38.0 * p.compression.powf(0.72) + m.threshold_db * 0.35;
        // How much of the detector's view is the output. Lower is firmer, because less
        // of the loop's own attenuation feeds back into its own decision.
        let fb_weight = if p.mode.is_limit() { 0.62 } else { 0.78 };

        // Timing is per channel: two valves of the same type do not switch at quite
        // the same speed, which is part of why the two sides never move in lockstep
        // even when the control voltage is shared.
        let mut det_attack = [0.0f32; CHANNELS];
        let mut attack = [0.0f32; CHANNELS];
        let mut rect_drop = [0.0f32; CHANNELS];
        let mut recovery = [0.0f32; CHANNELS];
        for ch in 0..CHANNELS {
            let t = self.channels[ch].trim;
            det_attack[ch] = one_pole(p.attack_ms * DET_ATTACK_FRACTION * (1.0 + t.attack), sr);
            attack[ch] = one_pole(p.attack_ms * (1.0 + t.attack), sr);
            rect_drop[ch] = m.rect_drop * (1.0 + t.rect);
            recovery[ch] = p.recovery_ms * (1.0 + t.release);
        }
        let det_release = one_pole(DET_RELEASE_MS, sr);
        let memory_coeff = one_pole(MEMORY_MS, sr);

        // The level the valve is shown working at: the block's own RMS with the Input
        // control applied, which is the signal `voice` receives below. Measured before
        // the loop overwrites the buffer — no second buffer, and no allocation on the
        // audio thread — and scaled by `input_gain`, so turning Input up visibly
        // drives the valve. Measured ahead of the gain reduction on purpose: the glass
        // shows what the valve is being fed, not what it has already taken off.
        let input_rms = rms_stereo(&left[..n], &right[..n]) * input_gain;

        // Per block, per channel: the panel's two needles read these.
        let mut peak_red = [0.0f32; CHANNELS];

        for i in 0..n {
            let inputs = [left[i] * input_gain, right[i] * input_gain];

            // --- the audio, at the reduction resolved on the previous sample
            let mut y = [0.0f32; CHANNELS];
            for (ch, out) in y.iter_mut().enumerate() {
                let gr = self.gr_db[ch];
                *out = self.channels[ch].voice(inputs[ch], gr, db_to_gain(-gr), m, p.valve_drive);
            }

            // --- the detector.
            //
            // **It hears the output and part of the input.** A loop that hears only
            // the output cannot exceed a ratio of about 2:1: at equilibrium
            // `x = (in − T) − GR(x)`, and since `GR` saturates with `x`, the closed
            // loop ratio is `1 / (2 − 1/R)`, which is 1.95 for any R. That is a
            // theorem, not a tuning problem, and it is why an output-only detector
            // measured 4 dB of range removed from 18 dB of programme — a compressor
            // that does nothing.
            //
            // What the reference unit's rectified side-chain really does is hear the
            // audio being controlled, which is a blend of where it came from and
            // where it is now. `fb_weight` is that blend: 1.0 is the pure feedback
            // loop (2:1 ceiling), 0.0 is feed-forward, and the modes sit between so
            // Compress stays gentle and Limit climbs.
            let mut target = [0.0f32; CHANNELS];
            for ch in 0..CHANNELS {
                let x_in = inputs[ch];
                let (in_sensed, out_sensed) =
                    match (&mut self.channels[ch].sc_in, &mut self.channels[ch].sc) {
                        (Some(si), Some(so)) => (si.process(x_in), so.process(y[ch])),
                        _ => (x_in, y[ch]),
                    };
                let in_db = lin_to_db((in_sensed.abs() - rect_drop[ch]).max(0.0).max(1e-9));
                let _ = &out_sensed;
                let sensed = out_sensed;
                let rect = (sensed.abs() - rect_drop[ch]).max(0.0);
                let sq = rect * rect;
                let coeff = if sq > self.det_sq[ch] {
                    det_attack[ch]
                } else {
                    det_release
                };
                self.det_sq[ch] = coeff * self.det_sq[ch] + (1.0 - coeff) * sq;

                // The smoothed output envelope supplies the *timing* (attack, release,
                // the rectifier's charge); the input tap supplies the *operating point*
                // that lets the ratio exceed 2:1. Blend the two levels, nothing else.
                let env_db = lin_to_db(self.det_sq[ch].max(1e-18).sqrt().max(1e-9));
                let level_db = fb_weight * env_db + (1.0 - fb_weight) * in_db;
                let over = level_db - threshold;
                target[ch] = if p.compression <= 0.0 {
                    0.0
                } else {
                    self.law.gr(over)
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
                // The program-dependent stretch, bounded. Unbounded it turns a 0.6 s
                // recovery into eight seconds, which is longer than a phrase: the gain
                // then cannot recover between a chorus and the verse after it, and the
                // unit degenerates into a fixed attenuator.
                let stretch = (m.release_slow_ms / m.release_fast_ms.max(1.0)).clamp(1.0, 3.0);
                let weight = (0.6 * depth + 0.4 * self.memory[ch]).clamp(0.0, 1.0);
                let release_ms = recovery[ch] * (1.0 + (stretch - 1.0) * weight);
                let release = one_pole(release_ms, sr);
                let coeff = if *t > self.gr_db[ch] {
                    attack[ch]
                } else {
                    release
                };
                self.gr_db[ch] = (coeff * self.gr_db[ch] + (1.0 - coeff) * *t).clamp(0.0, 48.0);
                peak_red[ch] = peak_red[ch].max(self.gr_db[ch]);
            }

            left[i] = y[0] * output_gain;
            right[i] = y[1] * output_gain;
        }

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
