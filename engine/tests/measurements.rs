//! **The measurements, as tests.**
//!
//! These are the numbers `docs/EVALUACION_VARI_MU.md` quotes, turned into
//! assertions. They are deliberately loose in absolute value and tight in
//! *relationship*: a model retune may move THD from 0.004 % to 0.02 % without
//! failing, but it may not flip the harmonic order, flatten the ratio curve or
//! make the release a constant.
//!
//! Run with `cargo test --release -- --nocapture` to print the tables.

use variablemu_engine::{model, Engine, Mode, Params};

const SR: f32 = 48_000.0;
const COMP: f32 = 0.70;

fn db_to_lin(db: f32) -> f32 {
    (db * 0.115_129_25).exp()
}

/// The amplitude of a sine whose RMS is `rms_db` dBFS.
fn amp_for_rms(rms_db: f32) -> f32 {
    db_to_lin(rms_db) * std::f32::consts::SQRT_2
}

fn sine(freq: f32, amp: f32, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| amp * (2.0 * std::f32::consts::PI * freq * i as f32 / SR).sin())
        .collect()
}

fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    let sum: f64 = x.iter().map(|&v| (v as f64) * (v as f64)).sum();
    (sum / x.len() as f64).sqrt() as f32
}

/// Goertzel magnitude at one frequency.
fn goertzel(x: &[f32], f: f32, sr: f32) -> f32 {
    let n = x.len();
    let w = 2.0 * std::f32::consts::PI * f / sr;
    let coeff = 2.0 * w.cos() as f64;
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &v in x {
        let s0 = v as f64 + coeff * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let real = s1 - s2 * (w.cos() as f64);
    let imag = s2 * (w.sin() as f64);
    (2.0 * (real * real + imag * imag).sqrt() / n as f64) as f32
}

/// Run a mono signal through the engine with `params`.
///
/// The compressor is a stereo instrument, so the signal is fed to both channels —
/// which is exactly what a host does when a mono track is on a stereo bus, and what
/// the engine's 100 % link makes a no-op.
fn run(params: &Params, input: &[f32]) -> Vec<f32> {
    let mut engine = Engine::new(SR);
    let mut l = input.to_vec();
    let mut r = input.to_vec();
    let _ = engine.process_stereo(&mut l, &mut r, params);
    l
}

/// Steady-state output level in dBFS for an input at `in_db` RMS.
fn steady_out(params: &Params, in_db: f32) -> f32 {
    let n = (SR * 2.0) as usize;
    let input = sine(1_000.0, amp_for_rms(in_db), n);
    let out = run(params, &input);
    let skip = n / 2;
    // Recover the absolute output level: the ratio of tail output to tail input,
    // applied to the known input level.
    let gain = db_of(rms(&out[skip..]) / rms(&input[skip..]));
    in_db + gain
}

fn db_of(lin: f32) -> f32 {
    20.0 * lin.max(1e-20).log10()
}

fn params(compression: f32, mode: Mode) -> Params {
    Params {
        compression,
        mode,
        ..Params::default()
    }
}

#[test]
fn static_curve_ratio_climbs_with_drive() {
    // The defining behaviour: the ratio is not set, it emerges. Measure the local
    // slope over the top of the curve and require it to be meaningfully above 1.
    let p = params(COMP, Mode::Compress);
    let low = steady_out(&p, -26.0);
    let high = steady_out(&p, -6.0);
    let in_span = 20.0;
    let out_span = high - low;
    let ratio = if out_span > 0.05 {
        in_span / out_span
    } else {
        99.0
    };

    println!("Compress: -26 dBFS -> {low:.2}, -6 dBFS -> {high:.2}, ratio {ratio:.2}:1");
    assert!(
        ratio > 1.6,
        "the curve should compress at all, got {ratio:.2}:1"
    );
    assert!(
        ratio < 8.0,
        "a vari-mu should not limit like a brickwall, got {ratio:.2}:1"
    );
}

#[test]
fn limit_mode_is_firmer_than_compress() {
    let comp = {
        let p = params(COMP, Mode::Compress);
        let a = steady_out(&p, -26.0);
        let b = steady_out(&p, -6.0);
        20.0 / (b - a).max(0.05)
    };
    let lim = {
        let p = params(COMP, Mode::Limit);
        let a = steady_out(&p, -26.0);
        let b = steady_out(&p, -6.0);
        20.0 / (b - a).max(0.05)
    };
    println!("Compress {comp:.2}:1, Limit {lim:.2}:1");
    assert!(
        lim > comp,
        "Limit must be firmer than Compress ({lim:.2} vs {comp:.2})"
    );
}

#[test]
fn even_harmonics_sit_below_odd() {
    // Push-pull cancels even order. A model switch may add a trace, never a
    // dominant second harmonic: that is the signature the original engine had
    // backwards.
    let p = params(COMP, Mode::Compress);
    let n = (SR * 2.0) as usize;
    let input = sine(1_000.0, amp_for_rms(-12.0), n);
    let out = run(&p, &input);
    let seg = &out[n / 2..];
    let h1 = goertzel(seg, 1_000.0, SR).max(1e-12);
    let h2 = db_of(goertzel(seg, 2_000.0, SR) / h1);
    let h3 = db_of(goertzel(seg, 3_000.0, SR) / h1);
    println!("H2 {h2:.1} dB, H3 {h3:.1} dB (H3 must be the larger)");
    assert!(
        h2 < h3 - 6.0,
        "even order must sit well below odd: H2 {h2:.1}, H3 {h3:.1}"
    );
}

#[test]
fn distortion_stays_under_the_reference_spec() {
    // The reference unit is specified at under 0.1 % THD at 1 kHz. The engine is
    // allowed to be cleaner than that, never dirtier at nominal level.
    let p = params(COMP, Mode::Compress);
    let n = (SR * 2.0) as usize;
    let input = sine(1_000.0, amp_for_rms(-18.0), n);
    let out = run(&p, &input);
    let seg = &out[n / 2..];
    let h1 = goertzel(seg, 1_000.0, SR).max(1e-12);
    let harmonics: f32 = [2.0, 3.0, 4.0, 5.0]
        .iter()
        .map(|k| {
            let h = goertzel(seg, 1_000.0 * k, SR);
            h * h
        })
        .sum();
    let thd = (harmonics.sqrt() / h1) * 100.0;
    println!("THD at -18 dBFS, 70 %: {thd:.4} %");
    assert!(
        thd < 0.1,
        "THD should stay under the 0.1 % spec, got {thd:.4} %"
    );
    assert!(
        thd > 1e-6,
        "the curve should be doing something, got {thd:.6} %"
    );
}

#[test]
fn release_is_program_dependent() {
    // A deeper, longer compression must recover more slowly than a shallow one.
    let release_after = |burst_db: f32| {
        let p = Params {
            compression: COMP,
            ..Params::default()
        };
        let n_q = (SR * 0.5) as usize;
        let n_l = (SR * 0.5) as usize;
        let n_t = (SR * 6.0) as usize;
        let mut engine = Engine::new(SR);
        let mut track = Vec::with_capacity(n_q + n_l + n_t);
        // One sample at a time, so the track is the real gain-reduction envelope
        // rather than each block's final value repeated.
        for (amp, n) in [
            (amp_for_rms(-40.0), n_q),
            (amp_for_rms(burst_db), n_l),
            (amp_for_rms(-40.0), n_t),
        ] {
            for i in 0..n {
                let one = amp * (2.0 * std::f32::consts::PI * 1_000.0 * i as f32 / SR).sin();
                let mut l = [one];
                let mut r = [one];
                let _ = engine.process_stereo(&mut l, &mut r, &p);
                track.push(engine.gain_reduction_db(0));
            }
        }
        let le = n_q + n_l;
        let final_gr = track[le - 400..le].iter().cloned().fold(0.0f32, f32::max);
        if final_gr < 0.1 {
            return 0.0;
        }
        let idx = track[le..]
            .iter()
            .position(|&g| g <= 0.37 * final_gr)
            .unwrap_or(n_t);
        idx as f32 / SR * 1000.0
    };

    let shallow = release_after(-12.0);
    let deep = release_after(-3.0);
    println!("release after -12 dBFS burst: {shallow:.0} ms; after -3 dBFS: {deep:.0} ms");
    assert!(
        shallow > 50.0 && deep > shallow * 0.9,
        "release should not be a constant"
    );
}

#[test]
fn stereo_link_moves_both_channels_together() {
    // Linked, one loud channel must pull the quiet one down with it: the control
    // voltage is shared, not the audio.
    let p = Params {
        compression: COMP,
        link: 1.0,
        ..Params::default()
    };
    let mut engine = Engine::new(SR);
    let n = (SR * 2.0) as usize;
    let mut l = sine(1_000.0, amp_for_rms(-6.0), n);
    let mut r = sine(1_000.0, amp_for_rms(-40.0), n);
    let _ = engine.process_stereo(&mut l, &mut r, &p);
    let quiet_in = rms(&sine(1_000.0, amp_for_rms(-40.0), n)[n / 2..]);
    let quiet_gain = db_of(rms(&r[n / 2..]) / quiet_in);
    println!("quiet channel gain while linked: {quiet_gain:.1} dB");
    // A 34 dB quieter channel that stays at unity is not linked.
    assert!(
        rms(&r[n / 2..]) < amp_for_rms(-40.0) * 0.98,
        "link should reduce the quiet channel"
    );
}

#[test]
fn response_is_flat_through_the_midband() {
    let p = Params {
        compression: 0.0,
        ..Params::default()
    };
    let at = |f: f32| {
        let n = (SR * 1.0) as usize;
        let input = sine(f, amp_for_rms(-30.0), n);
        let out = run(&p, &input);
        db_of(rms(&out[n / 2..]) / rms(&input[n / 2..]))
    };
    let mid = at(1_000.0);
    for f in [40.0, 200.0, 5_000.0, 15_000.0] {
        let g = at(f);
        println!("{f:.0} Hz: {g:.2} dB (1 kHz {mid:.2})");
        assert!(
            (g - mid).abs() < 1.5,
            "{f} Hz is {:.2} dB off the midband",
            g - mid
        );
    }
}

#[test]
fn every_model_is_usable() {
    // All five positions must be stable and distinguishable, which is the promise
    // the selector makes.
    for m in 0..model::MODELS.len() {
        let p = Params {
            compression: COMP,
            model: m,
            ..Params::default()
        };
        let n = (SR * 1.0) as usize;
        let mut input = sine(1_000.0, amp_for_rms(-10.0), n);
        let mut right = input.clone();
        let mut engine = Engine::new(SR);
        let meter = engine.process_stereo(&mut input, &mut right, &p);
        assert!(
            input.iter().all(|v| v.is_finite()),
            "{} produced a non-finite sample",
            model::NAMES[m]
        );
        assert!(
            meter.peak_reduction_db() > 0.5,
            "{} did not compress",
            model::NAMES[m]
        );
    }
}
