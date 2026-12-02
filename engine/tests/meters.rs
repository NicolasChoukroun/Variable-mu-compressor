//! **The meter, as a host receives it.**
//!
//! The panel's two needles read what `process_stereo` returns, one block at a time, so
//! the numbers have to be right for a *stream of host-sized blocks* and not only for one
//! call over a whole buffer. The valve's light reads the same struct, from the level at
//! the valve rather than from the raw input (see `the_valve_is_lit_by_the_signal_after_
//! the_input_control` in `measurements.rs`).

use variablemu_engine::{Engine, Params};

const SR: f32 = 48_000.0;
/// A host's block. Small on purpose: a meter that only works on long buffers would
/// read zero in a host that hands out 512 samples at a time.
const BLOCK: usize = 512;

fn sine(freq: f32, amp: f32, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| amp * (2.0 * std::f32::consts::PI * freq * i as f32 / SR).sin())
        .collect()
}

/// Run `seconds` of a tone through the engine in host-sized blocks, returning the last
/// block's meter — what the needle is painted from.
fn run_in_blocks(p: &Params, seconds: f32) -> variablemu_engine::Meter {
    let n = (SR * seconds) as usize;
    let tone = sine(1_000.0, 0.35, n);
    let mut left = tone.clone();
    let mut right = tone;
    let mut engine = Engine::new(SR);
    engine.prepare(SR, p);
    let mut last = variablemu_engine::Meter::default();
    for start in (0..n - BLOCK + 1).step_by(BLOCK) {
        last = engine.process_stereo(
            &mut left[start..start + BLOCK],
            &mut right[start..start + BLOCK],
            p,
        );
    }
    last
}

#[test]
fn the_needles_get_a_reduction_from_a_stream_of_host_blocks() {
    let p = Params {
        compression: 0.6,
        ..Params::default()
    };
    let meter = run_in_blocks(&p, 2.0);
    println!(
        "60 %: gr {:?} in {:.4} out {:.4}",
        meter.gain_reduction_db, meter.input_rms, meter.output_rms
    );
    assert!(
        meter.gain_reduction_db[0] > 1.0 && meter.gain_reduction_db[1] > 1.0,
        "both needles must read a reduction, got {:?}",
        meter.gain_reduction_db
    );
    assert!(
        meter.output_rms < meter.input_rms,
        "a compressor's output meter must sit below its input meter: {:.4} vs {:.4}",
        meter.output_rms,
        meter.input_rms
    );
}

#[test]
fn driving_the_input_deepens_the_reading() {
    let at = |input_db: f32| {
        run_in_blocks(
            &Params {
                compression: 0.6,
                input_db,
                ..Params::default()
            },
            2.0,
        )
        .gain_reduction_db[0]
    };
    let flat = at(0.0);
    let driven = at(6.0);
    println!("input 0 dB: {flat:.2} dB; +6 dB: {driven:.2} dB");
    assert!(
        driven > flat + 1.0,
        "more input must show more reduction: {flat:.2} -> {driven:.2}"
    );
}

#[test]
fn with_the_compression_at_zero_the_needles_rest() {
    // 0 % is the one setting that cannot compress, by design. The meter must say so
    // rather than invent a reading — and that is what a customer sees before touching
    // any control.
    let meter = run_in_blocks(&Params::default(), 1.0);
    assert_eq!(meter.gain_reduction_db, [0.0, 0.0]);
    assert!(
        meter.input_rms > 0.0,
        "the valve is still lit by the signal"
    );
}

#[test]
fn bypass_reports_no_reduction_and_an_untouched_level() {
    let meter = run_in_blocks(
        &Params {
            compression: 0.9,
            power: false,
            ..Params::default()
        },
        1.0,
    );
    assert_eq!(meter.gain_reduction_db, [0.0, 0.0]);
    assert_eq!(meter.input_rms, meter.output_rms);
}
