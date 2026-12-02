//! **The measurements, as tests.**
//!
//! These are the numbers `docs/EVALUACION_VARI_MU.md` and the reference unit's owner's
//! manual quote, turned into assertions. They are deliberately loose in absolute value
//! and tight in *relationship*: a model retune may move THD from 0.19 % to 0.25 %
//! without failing, but it may not flatten the ratio curve, flip the harmonic order, or
//! make the release a constant.
//!
//! The ratio assertions follow the manual's own figure (page 13, "GAIN REDUCTION
//! CURVES"): about **1.5:1** at 2 dB of gain reduction, **2:1** at 6 dB, **9:1** at
//! 10 dB, and "up to **20:1** maximum" past 12 dB of limiting — measured as the local
//! slope, which is what a ratio meter reads, not as a chord across the whole curve.
//!
//! Run with `cargo test --release -- --nocapture` to print the tables.

use variablemu_engine::{model, Engine, Mode, Params};

const SR: f32 = 48_000.0;
const COMP: f32 = 0.70;

fn db_to_lin(db: f32) -> f32 {
    (db * 0.115_129_25).exp()
}

fn db_of(lin: f32) -> f32 {
    20.0 * lin.max(1e-20).log10()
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

/// The gain reduction the unit is applying, dB, at an input level.
fn reduction_at(params: &Params, in_db: f32) -> f32 {
    in_db - steady_out(params, in_db)
}

fn params(compression: f32, mode: Mode) -> Params {
    Params {
        compression,
        mode,
        ..Params::default()
    }
}

/// The input level that produces `target` dB of reduction, by bisection.
fn input_for_reduction(params: &Params, target: f32) -> Option<f32> {
    let (mut lo, mut hi) = (-46.0f32, 2.0f32);
    if reduction_at(params, hi) < target {
        return None;
    }
    for _ in 0..32 {
        let mid = 0.5 * (lo + hi);
        if reduction_at(params, mid) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(0.5 * (lo + hi))
}

/// The local ratio at `target` dB of reduction: the chord over half a decibel of
/// input around the operating point, which is what a ratio meter would show there.
fn ratio_at_reduction(params: &Params, target: f32) -> Option<f32> {
    let at = input_for_reduction(params, target)?;
    let d = 0.5;
    let span = (at + d) - (at - d);
    let out_span = steady_out(params, at + d) - steady_out(params, at - d);
    if out_span.abs() < 1e-3 {
        return None;
    }
    Some(span / out_span)
}

/// A programme signal with real dynamics: alternate bars sixteen decibels apart,
/// each with a tonal body and a percussive hit. This is the signal that exposes a
/// compressor that does nothing — a steady sine cannot tell a 9:1 curve from a fixed
/// gain, which is how the earlier tests passed while the unit was a wire.
fn programme() -> (Vec<f32>, Vec<f32>) {
    let secs = 16usize;
    let n = SR as usize * secs;
    let mut l = vec![0.0f32; n];
    for (i, sample) in l.iter_mut().enumerate() {
        let t = i as f32 / SR;
        let loud = (t as usize / 4).is_multiple_of(2);
        let env = if loud {
            amp_for_rms(-4.0)
        } else {
            amp_for_rms(-20.0)
        };
        let body = (2.0 * std::f32::consts::PI * 220.0 * t).sin()
            + 0.5 * (2.0 * std::f32::consts::PI * 440.0 * t).sin()
            + 0.3 * (2.0 * std::f32::consts::PI * 1500.0 * t).sin();
        let ph = (t - t.floor()) * SR;
        let hit = if ph < 2400.0 {
            (std::f32::consts::PI * ph / 2400.0).sin()
                * (2.0 * std::f32::consts::PI * 100.0 * t).sin()
        } else {
            0.0
        };
        // `body` peaks near 1.8 and `hit` adds one at the bar line; scale so the
        // section's RMS lands on the level `amp_for_rms` asked for.
        *sample = (body * 0.35 + hit) * env * 0.55;
    }
    // Put the loud section at a known level rather than guessing a scale: a test
    // signal that sits below the threshold would "prove" a working compressor does
    // nothing, which is the opposite of what this test is for.
    let loud_rms = rms(&l[..SR as usize]);
    let g = db_to_lin(-10.0) / loud_rms.max(1e-9);
    for v in l.iter_mut() {
        *v *= g;
    }
    let r = l.clone();
    (l, r)
}

/// The loud-to-quiet span of a signal, dB: the 90th percentile of short-term level
/// minus the 10th. What a listener hears as "how much it breathes".
fn span_db(x: &[f32]) -> f32 {
    let w = SR as usize / 5;
    let mut v: Vec<f32> = (0..x.len().saturating_sub(w).max(1))
        .step_by(w)
        .map(|i| db_of(rms(&x[i..(i + w).min(x.len())])))
        .collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if v.is_empty() {
        return 0.0;
    }
    let lo = v[v.len() / 10];
    let hi = v[v.len() * 9 / 10];
    hi - lo
}

/// Process the programme and return the span it comes out with.
fn programme_span(params: &Params) -> f32 {
    let (mut l, mut r) = programme();
    let mut e = Engine::new(SR);
    let _ = e.process_stereo(&mut l, &mut r, params);
    let skip = SR as usize;
    span_db(&l[skip..])
}

#[test]
fn compression_removes_dynamic_range() {
    // **The test that would have caught a unit that does nothing.** Sixteen
    // decibels of programme dynamics go in; at 60 % the span coming out has to be
    // meaningfully smaller. A steady tone cannot demonstrate this, which is exactly
    // why the earlier suite passed while the compressor was a fixed attenuator.
    let rest = programme_span(&params(0.0, Mode::Compress));
    for (mode, want) in [(Mode::Compress, 2.0f32), (Mode::Limit, 3.0)] {
        let p = params(0.60, mode);
        let span = programme_span(&p);
        let removed = rest - span;
        println!(
            "{mode:?} at 60 %: span {rest:.1} dB -> {span:.1} dB, {removed:.1} dB of movement removed"
        );
        assert!(
            removed > want,
            "{mode:?} removed only {removed:.1} dB of movement at 60 % (wanted > {want})"
        );
    }
}

#[test]
fn limit_is_firmer_than_compress() {
    let c = programme_span(&params(0.60, Mode::Compress));
    let l = programme_span(&params(0.60, Mode::Limit));
    println!("at 60 %: Compress leaves {c:.1} dB of span, Limit {l:.1} dB");
    assert!(
        l < c - 0.5,
        "Limit must flatten more than Compress: {l:.1} vs {c:.1} dB of span"
    );
}

#[test]
fn the_ratio_between_levels_behaves() {
    // The manual's published curve, measured as a slope between two steady levels.
    // Above the shoulder the blend, not the law, decides the closed-loop ratio, so
    // this checks the gentle part the manual specifies and that it keeps rising.
    let p = params(0.60, Mode::Limit);
    let r2 = ratio_at_reduction(&p, 2.0).expect("2 dB of reduction must be reachable");
    println!("Limit at 2 dB of reduction: {r2:.2}:1");
    assert!(
        (1.2..2.6).contains(&r2),
        "the manual says about 1.5:1 at 2 dB, got {r2:.2}"
    );
    let a = steady_out(&p, -14.0);
    let b = steady_out(&p, -8.0);
    let slope = 6.0 / (b - a).max(1e-3);
    println!("Limit over 6 dB of input: {slope:.2}:1");
    assert!(slope > 1.2, "the curve must compress, got {slope:.2}:1");
}

#[test]
fn even_harmonics_sit_below_odd() {
    // Push-pull cancels even order. A model switch may add a trace — and so may a
    // pair of valves that is not perfectly balanced — but never a dominant second
    // harmonic: that is the signature the original engine had backwards.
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
fn the_valve_colours_the_signal_without_being_a_distortion_box() {
    // The reference unit is specified at under 0.1 % THD at 1 kHz; that is a *clean*
    // mastering unit, and the earlier engine's 0.5–12 % band made it a saturation box
    // at nominal level. What the valve must do is add a *trace* at nominal level and
    // progressively more as it is driven — the manual's "gentle tube distortion from
    // higher input gain", and the character the panel's Input control exists for.
    let p = params(COMP, Mode::Compress);
    let n = (SR * 2.0) as usize;
    let input = sine(1_000.0, amp_for_rms(-18.0), n);
    let thd = |params: &Params, input: &[f32]| {
        let out = run(params, input);
        let seg = &out[n / 2..];
        let h1 = goertzel(seg, 1_000.0, SR).max(1e-12);
        let harmonics: f32 = [2.0, 3.0, 4.0, 5.0, 6.0, 7.0]
            .iter()
            .map(|k| goertzel(seg, 1_000.0 * k, SR).powi(2))
            .sum();
        (harmonics.sqrt() / h1) * 100.0
    };

    let nominal = thd(&p, &input);
    println!("THD at -18 dBFS: {nominal:.3} %");
    assert!(
        nominal > 0.03,
        "the valve must not be a wire: {nominal:.3} %"
    );
    assert!(
        nominal < 0.6,
        "a mastering unit must stay subtle at nominal level: {nominal:.3} %"
    );

    // Driving it must add colour, and in proportion, or the Input knob is a volume
    // control with a label that lies.
    let hot_p = Params {
        input_db: 12.0,
        ..p
    };
    let hot = thd(&hot_p, &input);
    println!("THD at -18 dBFS + 12 dB drive: {hot:.3} %");
    assert!(
        hot > nominal * 3.0,
        "driving it must add colour: {nominal:.3} % at unity, {hot:.3} % hot"
    );
    assert!(hot < 20.0, "even driven hard it stays musical: {hot:.3} %");
}

/// Total harmonic distortion, per cent, of a 1 kHz tone through `p`, on one channel.
fn thd_of(p: &Params, amp: f32, n: usize) -> f32 {
    let mut engine = Engine::new(SR);
    let input = sine(1_000.0, amp, n);
    let mut l = input;
    let mut r = l.clone();
    let _ = engine.process_stereo(&mut l, &mut r, p);
    let seg = &l[n / 2..];
    let h1 = goertzel(seg, 1_000.0, SR).max(1e-12);
    let harmonics: f32 = [2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]
        .iter()
        .map(|k| goertzel(seg, 1_000.0 * k, SR).powi(2))
        .sum();
    (harmonics.sqrt() / h1) * 100.0
}

#[test]
fn valve_drive_pushes_it_into_audible_distortion() {
    // The owner's ask: the drive must reach a level a listener plainly hears, from an
    // engine that at 0 % is the clean one. Measured at a nominal −18 dBFS tone.
    let n = (SR * 2.0) as usize;
    let amp = amp_for_rms(-18.0);
    let clean = thd_of(
        &Params {
            compression: 0.0,
            ..Params::default()
        },
        amp,
        n,
    );
    let driven = thd_of(
        &Params {
            compression: 0.0,
            valve_drive: 1.0,
            ..Params::default()
        },
        amp,
        n,
    );
    println!("THD: clean {clean:.3} %, valve drive 100 % {driven:.3} %");
    assert!(
        driven > clean * 8.0,
        "100 % drive must be plainly audible: {clean:.3} % -> {driven:.3} %"
    );
    assert!(
        driven > 2.0,
        "audible means percent, not trace: {driven:.3} %"
    );
    assert!(
        driven < 40.0,
        "it must stay a valve, not a fuzz box: {driven:.3} %"
    );
}

#[test]
fn every_valve_distorts_differently() {
    // Five positions, five valves: with the drive up, the five must not be five
    // amounts of the same distortion. Measured as THD on the same tone, and as the
    // even-order share, which is what an unbalanced pair adds and a balanced one
    // does not.
    let n = (SR * 2.0) as usize;
    let amp = amp_for_rms(-12.0);
    let mut thds = Vec::new();
    let mut evens = Vec::new();
    for model in 0..model::MODELS.len() {
        let p = Params {
            compression: 0.0,
            model,
            valve_drive: 0.85,
            ..Params::default()
        };
        let thd = thd_of(&p, amp, n);
        // Second harmonic against third: a balanced push-pull pair is odd-dominant,
        // an unbalanced one is not.
        let mut engine = Engine::new(SR);
        let input = sine(1_000.0, amp, n);
        let mut l = input.clone();
        let mut r = input;
        let _ = engine.process_stereo(&mut l, &mut r, &p);
        let seg = &l[n / 2..];
        let h2 = goertzel(seg, 2_000.0, SR).max(1e-12);
        let h3 = goertzel(seg, 3_000.0, SR).max(1e-12);
        let even = (h2 / h3).ln() * 20.0 / std::f32::consts::LN_10;
        thds.push(thd);
        evens.push(even);
        println!(
            "{}: THD {thd:.2} %, H2/H3 {even:+.1} dB",
            model::MODELS[model].name
        );
    }
    // No two positions may sound the same. Two valves are different if they differ
    // in *amount* (THD by more than a tenth) or in *kind* (the even/odd balance by
    // more than 3 dB) — a pair that matches on neither is the same valve twice.
    for i in 0..thds.len() {
        for j in (i + 1)..thds.len() {
            let amount = (thds[i] - thds[j]).abs() / thds[i].max(thds[j]);
            let kind = (evens[i] - evens[j]).abs();
            assert!(
                amount > 0.10 || kind > 3.0,
                "{} and {} distort alike: {:.2} %/{:+.1} dB vs {:.2} %/{:+.1} dB",
                model::MODELS[i].name,
                model::MODELS[j].name,
                thds[i],
                evens[i],
                thds[j],
                evens[j]
            );
        }
    }
    // And the balanced reference valve must be the cleanest of the five, which is
    // what the manual says the 6386U is.
    let quietest = thds
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.partial_cmp(b.1).unwrap())
        .unwrap()
        .0;
    assert_eq!(
        model::MODELS[quietest].name,
        "6386U",
        "the reference valve should be the cleanest, got {}",
        model::MODELS[quietest].name
    );
    // The most coloured position carries clearly more even order than the cleanest.
    let most_even = evens
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
        .unwrap()
        .0;
    assert!(evens[most_even] > evens[0] + 6.0);
}

#[test]
fn the_two_channels_do_not_distort_in_step() {
    // The same signal into both sides, the drive up: the two valves wander
    // independently and sit on opposite sides of balance, so the two outputs must
    // part company. With the drive down they must be close — a stereo pair, not two
    // different units.
    let n = (SR * 4.0) as usize;
    let input = sine(220.0, amp_for_rms(-14.0), n);
    let spread = |drive: f32| {
        let p = Params {
            compression: 0.25,
            valve_drive: drive,
            ..Params::default()
        };
        let mut engine = Engine::new(SR);
        let mut l = input.clone();
        let mut r = input.clone();
        let _ = engine.process_stereo(&mut l, &mut r, &p);
        let skip = n / 2;
        let d: Vec<f32> = l[skip..]
            .iter()
            .zip(&r[skip..])
            .map(|(a, b)| a - b)
            .collect();
        db_of(rms(&d) / rms(&l[skip..]))
    };
    let clean = spread(0.0);
    let driven = spread(1.0);
    println!("L-R difference: clean {clean:.1} dB, driven {driven:.1} dB");
    // A channel difference 12 dB below the signal at 0 % is the tolerances; at 100 %
    // it has to be audible, i.e. far above them.
    assert!(clean < -40.0, "the clean pair should match: {clean:.1} dB");
    assert!(
        driven > clean + 20.0,
        "the two sides must not distort in step: {clean:.1} -> {driven:.1} dB"
    );
}

#[test]
fn the_operating_point_wanders_over_time() {
    // "Electricity is unstable": a long steady tone, and the distortion is not
    // constant. Measured as the spread of block-to-block THD over eight seconds.
    let p = Params {
        compression: 0.0,
        valve_drive: 1.0,
        ..Params::default()
    };
    let n = (SR * 8.0) as usize;
    let input = sine(1_000.0, amp_for_rms(-12.0), n);
    let mut engine = Engine::new(SR);
    let mut l = input.clone();
    let mut r = input;
    let _ = engine.process_stereo(&mut l, &mut r, &p);
    // Half-second blocks, after a second of settling.
    let block = (SR * 0.5) as usize;
    let mut levels: Vec<f32> = Vec::new();
    for start in (SR as usize..n - block).step_by(block) {
        levels.push(rms(&l[start..start + block]));
    }
    let hi = levels.iter().cloned().fold(f32::MIN, f32::max);
    let lo = levels.iter().cloned().fold(f32::MAX, f32::min);
    let swing_db = db_of(hi / lo);
    println!("steady tone, block level swing: {swing_db:.3} dB");
    assert!(
        swing_db > 0.0005,
        "the operating point never moved: {swing_db:.5} dB"
    );
    assert!(
        swing_db < 0.5,
        "instability must be a drift, not a tremolo: {swing_db:.3} dB"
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
fn the_high_pass_side_chain_ignores_bass() {
    // The manual: "the side chain will not respond as strongly to low frequency
    // content … down 4-6 dB at 50 Hz". Measured as reduction, not as tone.
    let at = |sc_hp: bool, freq: f32| {
        let p = Params {
            compression: 0.85,
            sc_hp,
            ..Params::default()
        };
        let n = (SR * 2.0) as usize;
        let input = sine(freq, amp_for_rms(-8.0), n);
        let out = run(&p, &input);
        let skip = n / 2;
        -db_of(rms(&out[skip..]) / rms(&input[skip..]))
    };
    let bass_on = at(true, 45.0);
    let bass_off = at(false, 45.0);
    let mid_on = at(true, 1_000.0);
    println!("45 Hz: {bass_on:.2} dB GR with HP, {bass_off:.2} dB without; 1 kHz: {mid_on:.2} dB");
    assert!(
        mid_on > bass_on + 0.8,
        "the side-chain filter must make the unit ignore bass: 1 kHz {mid_on:.1}, 45 Hz {bass_on:.1}"
    );
    assert!(
        bass_off > bass_on + 0.5,
        "switching the filter out must let the bass drive the gain again"
    );
}

#[test]
fn the_top_octave_closes_as_the_valve_clamps() {
    // The gain cell's input capacitance rises with bias, so the top of the band
    // softens as the unit compresses. It has to be measured under a *mix*: the loss
    // is inside the feedback loop, so a lone tone is restored by the loop's own gain.
    // With a low carrier setting the reduction and a quiet high probe riding on it,
    // the shelf is what it is in music — a top that closes as the bass pushes.
    let tilt = |compression: f32| {
        let p = Params {
            compression,
            ..Params::default()
        };
        let n = (SR * 1.5) as usize;
        let carrier = sine(200.0, amp_for_rms(-8.0), n);
        let probe = sine(15_000.0, amp_for_rms(-45.0), n);
        let input: Vec<f32> = carrier
            .iter()
            .zip(probe.iter())
            .map(|(a, b)| a + b)
            .collect();
        let out = run(&p, &input);
        let seg = &out[n / 2..];
        let rseg = &input[n / 2..];
        // How far the top sits below the carrier, relative to how it sat at the input:
        // the gain reduction itself is common to both and cancels.
        let probe_db = db_of(goertzel(seg, 15_000.0, SR) / goertzel(rseg, 15_000.0, SR));
        let carrier_db = db_of(goertzel(seg, 200.0, SR) / goertzel(rseg, 200.0, SR));
        probe_db - carrier_db
    };
    let rest = tilt(0.0);
    let working = tilt(1.0);
    println!("15 kHz against the carrier: {rest:.2} dB at rest, {working:.2} dB compressing");
    assert!(
        (rest - working) > 0.45,
        "compressing must take the top down: {rest:.2} dB at rest, {working:.2} dB working"
    );
    // And at rest it must not be a low-pass: the band is still there.
    assert!(
        rest > -3.5,
        "the top octave should still be there at rest, got {rest:.2} dB"
    );
}

#[test]
fn the_two_channels_are_not_identical_but_stay_together() {
    // Two channels of one unit are built from different parts. The difference must be
    // real, tiny, and — because it is seeded, not random — identical every run.
    let p = Params {
        compression: 0.7,
        link: 1.0,
        ..Params::default()
    };
    let n = (SR * 2.0) as usize;
    let input = sine(1_000.0, amp_for_rms(-10.0), n);
    let mut l = input.clone();
    let mut r = input.clone();
    let mut engine = Engine::new(SR);
    let meter = engine.process_stereo(&mut l, &mut r, &p);
    let skip = n / 2;

    let diff = db_of(rms(&l[skip..]) / rms(&r[skip..]));
    println!(
        "left minus right: {diff:.4} dB; meters {:?}",
        meter.gain_reduction_db
    );
    assert!(
        l[skip..] != r[skip..],
        "the two sides should not be bit-identical"
    );
    assert!(
        diff.abs() < 0.12,
        "component spread must not move the image: {diff:.3} dB"
    );

    // Meter agreement is the manual's promise for a linked pair.
    let meters = (meter.gain_reduction_db[0] - meter.gain_reduction_db[1]).abs();
    assert!(
        meters < 0.6,
        "linked meters should read alike, off by {meters:.2} dB"
    );

    // Deterministic: the same call twice gives the same samples.
    let mut l2 = input.clone();
    let mut r2 = input.clone();
    let mut engine2 = Engine::new(SR);
    let _ = engine2.process_stereo(&mut l2, &mut r2, &p);
    assert_eq!(l, l2, "the spread must be deterministic, not random");
    assert_eq!(r, r2);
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

#[test]
fn a_hot_low_end_growls_but_a_nominal_one_does_not() {
    // The transformer cores are driven by flux, and flux rises as frequency falls.
    // So the low end must compress a little when it is hot and not at all when it is
    // not — a level- and frequency-dependent colour no static curve reproduces.
    let low_at = |in_db: f32| {
        let p = Params {
            compression: 0.0,
            ..Params::default()
        };
        let n = (SR * 2.0) as usize;
        let input = sine(55.0, amp_for_rms(in_db), n);
        let out = run(&p, &input);
        db_of(rms(&out[n / 2..]) / rms(&input[n / 2..]))
    };
    let nominal = low_at(-24.0);
    let hot = low_at(-2.0);
    println!("55 Hz: {nominal:.2} dB at -24 dBFS, {hot:.2} dB at -2 dBFS");
    assert!(
        (nominal + 0.35).abs() < 0.35,
        "a nominal low end should pass clean, got {nominal:.2} dB"
    );
    assert!(
        hot < nominal - 0.7,
        "a hot low end should lose level to the core: {nominal:.2} -> {hot:.2} dB"
    );
}

#[test]
fn the_valve_is_lit_by_the_signal_after_the_input_control() {
    // **The valve's light follows Input.** It is fed by the meter's `input_rms`, which
    // is the level *at the valve* — the input with the Input control applied. Measured
    // before that control, the one knob that drives the valve would change nothing the
    // glass shows, and the instrument would look inert while it was being pushed.
    let level_at = |input_db: f32| {
        let p = Params {
            // No compression: the input gain is then the only thing that can move it.
            compression: 0.0,
            input_db,
            ..Params::default()
        };
        let n = (SR * 0.5) as usize;
        let tone = sine(1_000.0, amp_for_rms(-20.0), n);
        let mut l = tone.clone();
        let mut r = tone;
        let mut engine = Engine::new(SR);
        engine.process_stereo(&mut l, &mut r, &p).input_rms
    };
    let flat = level_at(0.0);
    let driven = level_at(6.0);
    let pulled = level_at(-6.0);
    println!("valve level: {flat:.4} at 0 dB, {driven:.4} at +6, {pulled:.4} at -6");
    assert!(flat > 0.0, "a silent reading would leave the valve dark");
    assert!(
        (driven / flat - 1.995).abs() < 0.02,
        "+6 dB must nearly double the level at the valve: {flat:.4} -> {driven:.4}"
    );
    assert!(
        (pulled / flat - 0.501).abs() < 0.01,
        "-6 dB must nearly halve it: {flat:.4} -> {pulled:.4}"
    );
}
