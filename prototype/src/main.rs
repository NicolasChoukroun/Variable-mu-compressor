mod dsp;
use dsp::*;
use std::f32::consts::PI;

const SR: f32 = 48_000.0;
const COMP: f32 = 0.70; // "Compression 70 %" — the setting the plugin's own docs measure at

/// Amplitude for a sine whose RMS is `rms_db` dBFS.
fn amp_for_rms(rms_db: f32) -> f32 {
    (rms_db * 0.115_129_25).exp() * std::f32::consts::SQRT_2
}

fn stereo_run(vm: &mut VariMu, input: &[f32], comp: f32) -> Vec<f32> {
    let mut out = Vec::with_capacity(input.len());
    for &x in input {
        let (l, _r) = vm.process_stereo(x, x, comp);
        out.push(l);
    }
    out
}

fn sine(freq: f32, amp: f32, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| amp * (2.0 * PI * freq * i as f32 / SR).sin())
        .collect()
}

/// Steady-state RMS in/out at a given input RMS level.
fn steady(vm: &mut VariMu, rms_db: f32, freq: f32, comp: f32, secs: f32) -> (f32, f32) {
    let n = (SR * secs) as usize;
    let input = sine(freq, amp_for_rms(rms_db), n);
    let out = stereo_run(vm, &input, comp);
    let skip = n / 2;
    (rms(&out[skip..]), rms(&input[skip..]))
}

fn main() {
    if std::env::var("VMDBG").is_ok() {
        // isolate the path: no compression, sweep level at 1 kHz
        for &ldb in &[-50.0f32, -30.0, -18.0] {
            let amp = amp_for_rms(ldb);
            let n = (SR * 1.0) as usize;
            let input = sine(1000.0, amp, n);
            let mut vm = VariMu::new(M6386, SR);
            let t = std::time::Instant::now();
            let out = stereo_run(&mut vm, &input, 0.0);
            let skip = n / 2;
            println!(
                "L={:.0} dBFS in_rms={:.6} out_rms={:.6} gain={:.2} dB gr={:.2} ({:.3}s)",
                ldb,
                rms(&input[skip..]),
                rms(&out[skip..]),
                dsp::db(rms(&out[skip..]) / rms(&input[skip..])),
                vm.gain_reduction_db(),
                t.elapsed().as_secs_f64()
            );
        }
        // filter-only sweep at -30 dBFS
        for &f in &[20.0f32, 60.0, 100.0, 1000.0, 10000.0] {
            let amp = amp_for_rms(-30.0);
            let n = (SR * 1.0) as usize;
            let input = sine(f, amp, n);
            let mut vm = VariMu::new(M6386, SR);
            let out = stereo_run(&mut vm, &input, 0.0);
            println!(
                "f={:>6.0} Hz gain={:.2} dB",
                f,
                dsp::db(rms(&out[n / 2..]) / rms(&input[n / 2..]))
            );
        }
        return;
    }
    println!(
        "VARI-MU PROTOTYPE — {:.0} Hz, Compression {:.0} %\n",
        SR,
        COMP * 100.0
    );

    // ------------------------------------------------------------------ 1. static curve
    let mut rows: Vec<String> = Vec::new();
    for &limit in &[false, true] {
        println!(
            "=== 1. STATIC CURVE — {} ===",
            if limit {
                "LIMIT (sharp knee)"
            } else {
                "COMPRESS (soft knee)"
            }
        );
        println!("Ratio is not a parameter; it is the local slope, so it climbs with drive.");
        if limit {
            println!("Target: starts near 4:1 and rises under heavy limiting.");
        } else {
            println!("Target: ~1.5:1, soft knee, density without obvious level change.");
        }
        println!();
        println!(
            "{:>9} {:>9} {:>8} {:>8} {:>9}",
            "in dBFS", "out dBFS", "GR dB", "ratio", "p"
        );
        let levels = [
            -50.0f32, -40.0, -34.0, -30.0, -26.0, -22.0, -18.0, -14.0, -10.0, -6.0, -3.0, 0.0,
        ];
        let mut prev: Option<(f32, f32)> = None;
        for &ldb in &levels {
            let mut vm = VariMu::new(M6386, SR);
            vm.limit = limit;
            let (o, i) = steady(&mut vm, ldb, 1000.0, COMP, 2.0);
            let out_db = dsp::db(o / i) + ldb;
            let gr = ldb - out_db;
            let ratio = match prev {
                Some((pin, pout)) if (out_db - pout).abs() > 0.02 => (ldb - pin) / (out_db - pout),
                Some(_) => 99.0,
                None => 0.0,
            };
            let thr = -6.0 - 34.0 * COMP.powf(0.60) + M6386.threshold_db;
            let over = (ldb - gr) - thr;
            let p = M6386.p0
                + (M6386.p1 - M6386.p0) * (1.0 - (-(over.max(0.0)) / M6386.p_scale_db).exp());
            println!(
                "{:>9.1} {:>9.2} {:>8.2} {:>8.2} {:>9.3}",
                ldb, out_db, gr, ratio, p
            );
            rows.push(format!(
                "{},{:.1},{:.3},{:.3},{:.3},{:.3}",
                if limit { "limit" } else { "compress" },
                ldb,
                out_db,
                gr,
                ratio,
                p
            ));
            prev = Some((ldb, out_db));
        }
        println!();
    }

    // ------------------------------------------------------------------ 2. harmonics
    println!("\n=== 2. HARMONIC PROFILE (1 kHz, 6386U) ===");
    println!("Reference unit is fully differential: even harmonics cancel. Spec: <0.1 % THD,");
    println!("odd-dominant. The current plugin runs 0.6-0.86 % with H2 above H3.\n");
    println!(
        "{:>8} {:>9} {:>9} {:>10} {:>9} {:>9}",
        "in dBFS", "H2 dB", "H3 dB", "H2-H3", "THD %", "verdict"
    );
    let mut hrows = Vec::new();
    for &ldb in &[-30.0f32, -24.0, -18.0, -12.0, -6.0] {
        let n = (SR * 2.0) as usize;
        let input = sine(1000.0, amp_for_rms(ldb), n);
        let mut vm = VariMu::new(M6386, SR);
        let out = stereo_run(&mut vm, &input, COMP);
        let seg = &out[n / 2..];
        let h = |f: f32| dsp::goertzel(seg, f, SR);
        let h1 = h(1000.0).max(1e-12);
        let (h2, h3, h4, h5) = (h(2000.0), h(3000.0), h(4000.0), h(5000.0));
        let thd = ((h2 * h2 + h3 * h3 + h4 * h4 + h5 * h5).sqrt() / h1) * 100.0;
        let (a2, a3) = (dsp::db(h2 / h1), dsp::db(h3 / h1));
        let verdict = if thd < 0.1 { "in spec" } else { "hot" };
        println!(
            "{:>8.1} {:>9.1} {:>9.1} {:>10.1} {:>9.3} {:>9}",
            ldb,
            a2,
            a3,
            a2 - a3,
            thd,
            verdict
        );
        hrows.push(format!(
            "{:.1},{:.2},{:.2},{:.2},{:.2},{:.6}",
            ldb,
            a2,
            a3,
            dsp::db(h4 / h1),
            dsp::db(h5 / h1),
            thd
        ));
    }

    // ------------------------------------------------------------------ 3. dynamics
    println!("\n=== 3. ATTACK / RECOVERY (burst -40 -> -6 dBFS) ===");
    println!("Program-dependent: a deeper, longer compression releases more slowly.\n");
    println!(
        "{:>8} {:>10} {:>12} {:>12} {:>10}",
        "model", "GR dB", "attack ms", "release ms", "rel/fast"
    );
    let mut drows = Vec::new();
    for &m in &MODELS {
        let (gr, att, rel) = dynamics(m);
        println!(
            "{:>8} {:>10.2} {:>12.1} {:>12.1} {:>10.1}",
            m.name,
            gr,
            att,
            rel,
            rel / m.release_fast_ms
        );
        drows.push(format!("{},{:.2},{:.1},{:.1}", m.name, gr, att, rel));
    }

    // ------------------------------------------------------------------ 4. program dependence
    println!("\n=== 4. PROGRAM-DEPENDENT RELEASE (6386U) ===");
    println!("Recovery time after bursts of different depth — must not be a constant.\n");
    println!("{:>10} {:>12} {:>12}", "burst dBFS", "GR dB", "release ms");
    for &lv in &[-12.0f32, -9.0, -6.0, -3.0] {
        let (gr, _, rel) = dynamics_at(M6386, lv);
        println!("{:>10.1} {:>12.2} {:>12.1}", lv, gr, rel);
    }

    // ------------------------------------------------------------------ 5. response
    println!("\n=== 5. TRANSFORMER / AMPLIFIER RESPONSE (small signal, -30 dBFS RMS) ===");
    println!("Reference spec: flat 20 Hz - 25 kHz.\n");
    println!("{:>9} {:>10}", "freq Hz", "gain dB");
    let mut frows: Vec<String> = Vec::new();
    for &f in &[
        20.0f32, 25.0, 30.0, 40.0, 60.0, 100.0, 1000.0, 5000.0, 10000.0, 15000.0, 18000.0, 20000.0,
        22000.0,
    ] {
        let mut vm = VariMu::new(M6386, SR);
        let (o, i) = steady(&mut vm, -30.0, f, 0.0, 1.0); // Compression 0: pure path
        let g = dsp::db(o / i);
        println!("{:>9.0} {:>10.2}", f, g);
        frows.push(format!("{:.0},{:.2}", f, g));
    }

    // ------------------------------------------------------------------ 6. feedback
    println!("\n=== 6. FEEDBACK vs FEED-FORWARD (6386U, Compress) ===");
    println!("Loop gain 1.0 = pure feedback (reference topology, ratio caps at 2:1).");
    println!("Lower loop gain blends toward feed-forward and firms the ratio up.\n");
    println!(
        "{:>9} {:>11} {:>11} {:>10} {:>10}",
        "in dBFS", "fb 1.0 dBFS", "ff 0.0 dBFS", "fb GR", "ff GR"
    );
    for &lv in &[-24.0f32, -18.0, -12.0, -6.0, 0.0] {
        let mut fb = VariMu::new(M6386, SR);
        fb.loop_gain_override = Some(1.00);
        let mut ff = VariMu::new(M6386, SR);
        ff.loop_gain_override = Some(0.00);
        let (ofb, i) = steady(&mut fb, lv, 1000.0, COMP, 2.0);
        let (off, _) = steady(&mut ff, lv, 1000.0, COMP, 2.0);
        println!(
            "{:>9.1} {:>11.2} {:>11.2} {:>10.2} {:>10.2}",
            lv,
            dsp::db(ofb / i) + lv,
            dsp::db(off / i) + lv,
            lv - (dsp::db(ofb / i) + lv),
            lv - (dsp::db(off / i) + lv)
        );
    }

    // ------------------------------------------------------------------ 7. aliasing
    println!("\n=== 7. ALIASING (7 kHz, -6 dBFS) ===");
    println!("Non-harmonic energy relative to the fundamental.\n");
    println!(
        "{:>10} {:>10} {:>10} {:>10} {:>10}",
        "mode", "1 kHz", "3 kHz", "5 kHz", "9 kHz"
    );
    for &adaa in &[false, true] {
        let n = (SR * 2.0) as usize;
        let input = sine(7000.0, amp_for_rms(-6.0), n);
        let mut vm = VariMu::new(M6386, SR);
        vm.adaa = adaa;
        let out = stereo_run(&mut vm, &input, COMP);
        let seg = &out[n / 2..];
        let h1 = dsp::goertzel(seg, 7000.0, SR).max(1e-12);
        println!(
            "{:>10} {:>10.1} {:>10.1} {:>10.1} {:>10.1}",
            if adaa { "ADAA" } else { "naive" },
            dsp::db(dsp::goertzel(seg, 1000.0, SR) / h1),
            dsp::db(dsp::goertzel(seg, 3000.0, SR) / h1),
            dsp::db(dsp::goertzel(seg, 5000.0, SR) / h1),
            dsp::db(dsp::goertzel(seg, 9000.0, SR) / h1)
        );
    }

    // ------------------------------------------------------------------ 8. CPU
    println!("\n=== 8. COST ===");
    let n = (SR * 20.0) as usize;
    let input = sine(1000.0, amp_for_rms(-12.0), n);
    let mut vm = VariMu::new(M6386, SR);
    let t = std::time::Instant::now();
    let _ = stereo_run(&mut vm, &input, COMP);
    let el = t.elapsed().as_secs_f64();
    println!(
        "{:.1} s of stereo audio in {:.3} s -> {:.1} % of one core (debug-style build)",
        n as f64 / SR as f64,
        el,
        el / (n as f64 / SR as f64) * 100.0
    );

    use std::fs;
    let _ = fs::create_dir_all("out");
    let _ = fs::write(
        "out/static_curve.csv",
        format!("mode,in_dbfs,out_dbfs,gr_db,ratio,p\n{}\n", rows.join("\n")),
    );
    let _ = fs::write(
        "out/armonicos.csv",
        format!(
            "in_dbfs,h2_db,h3_db,h4_db,h5_db,thd_pct\n{}\n",
            hrows.join("\n")
        ),
    );
    let _ = fs::write(
        "out/respuesta.csv",
        format!("freq_hz,gain_db\n{}\n", frows.join("\n")),
    );
    let _ = fs::write(
        "out/dinamica.csv",
        format!("model,gr_db,attack_ms,release_ms\n{}\n", drows.join("\n")),
    );
}

// ---------------------------------------------------------------------- helpers

fn dynamics_at(m: Model, loud_db: f32) -> (f32, f32, f32) {
    let n_q = (SR * 0.5) as usize;
    let n_l = (SR * 0.5) as usize;
    let n_t = (SR * 8.5) as usize;
    let qa = amp_for_rms(-40.0);
    let la = amp_for_rms(loud_db);
    let mut vm = VariMu::new(m, SR);
    let mut track: Vec<f32> = Vec::with_capacity(n_q + n_l + n_t);
    let mut ph = 0.0f32;
    for (amp, n) in [(qa, n_q), (la, n_l), (qa, n_t)] {
        for _ in 0..n {
            let x = amp * ph.sin();
            ph += 2.0 * PI * 1000.0 / SR;
            if ph > 2.0 * PI {
                ph -= 2.0 * PI;
            }
            let _ = vm.process_stereo(x, x, COMP);
            track.push(vm.gain_reduction_db());
        }
    }
    let ls = n_q;
    let le = n_q + n_l;
    let final_gr = track[le - 400..le].iter().cloned().fold(0.0f32, f32::max);
    if final_gr < 0.1 {
        return (final_gr, 0.0, 0.0);
    }
    let att = track[ls..le]
        .iter()
        .position(|&g| g >= 0.63 * final_gr)
        .unwrap_or(n_l) as f32
        / SR
        * 1000.0;
    let rel = track[le..]
        .iter()
        .position(|&g| g <= 0.37 * final_gr)
        .unwrap_or(n_t) as f32
        / SR
        * 1000.0;
    (final_gr, att, rel)
}

fn dynamics(m: Model) -> (f32, f32, f32) {
    dynamics_at(m, -6.0)
}
