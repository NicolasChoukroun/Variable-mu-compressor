//! Render a stereo mix through the real engine, twice: as a bypass and compressed.
//!
//! This is the tool behind the site's "hear it" page. It exists so the A/B a customer
//! listens to is **the same DSP the plug-in runs**, not a hand-tuned imitation: it
//! builds the same `Engine` and the same `Params` the plugin builds and feeds them a
//! file.
//!
//! ```text
//! cargo run --release -p variablemu-engine --example ab_render -- \
//!     --in  mix.wav --out-dir renders/ --name rock \
//!     --compression 0.55 --input-db 3 --output-db 6 --valve-drive 30 \
//!     --level-match peak
//! ```
//!
//! It writes `<name>-bypass.wav` and `<name>-on.wav` — **the same length, sample for
//! sample**, both starting at the first sample of the input, so a browser can cross
//! between them without a gap. The bypass is the engine's own power-off path (a true
//! bypass). `--level-match` decides how the two are brought to a comparable level:
//! `rms` (the default) makes them equally loud so only character differs, and `peak`
//! puts both at the same ceiling so the compressed take keeps the loudness the makeup
//! won. The gains applied are printed either way.
//!
//! Measurements are printed as one line of JSON on stdout: peak and RMS of each
//! channel before and after, the deepest reduction the meter saw, and the net gain.
//!
//! ## Why the WAV code is here and not a crate
//!
//! The engine crate deliberately has **no dependencies** — that is what lets it be
//! tested, fuzzed and embedded anywhere. A tool that reads a file does not justify
//! breaking that, and the format it needs is small: RIFF/WAVE, PCM 16/24/32-bit or
//! IEEE float, stereo or mono. Anything else is refused with a message rather than
//! guessed at.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use variablemu_engine::{Engine, Mode, Params};

/// The block size the engine is fed, frames. A host's usual buffer; large enough that
/// the per-block work is negligible, small enough that it is realistic.
const BLOCK: usize = 512;

/// The loudest peak either take may reach, dBFS. A decibel of headroom is enough for a
/// reader's system volume, and low enough that the A/B is never a comparison of
/// clipping. A card may ask for more room with `--ceiling-db`: MP3 encoding overshoots,
/// and a heavily driven valve puts enough energy above 10 kHz that the decoded file can
/// land above 0 dBFS even when the WAV was cut at −1.
const DEFAULT_CEILING_DB: f32 = -1.0;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ab_render: {e}");
            ExitCode::FAILURE
        }
    }
}

/// How the two takes are brought to a comparable level.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LevelMatch {
    /// Both takes at the same RMS. The switch then compares character and movement
    /// with volume taken out of the comparison — a null-test match.
    Rms,
    /// Both takes at the same **peak**. The compressed take keeps whatever loudness the
    /// compression and the Output control won, which is what a mastering engineer hears
    /// when they raise the makeup: same ceiling, more density. This is the mode the
    /// site's cards use when the point is to hear the unit working.
    Peak,
    /// **The Output control is a gain, not a starting point for a normaliser.** The
    /// bypass is brought to the ceiling as the reference; the compressed take is left
    /// at the level the unit actually produced, and is only ever pulled *down* if it
    /// would clip. Raising Output therefore makes the compressed file louder, which is
    /// what the control does in the hardware.
    ///
    /// `Peak` looks like the same thing and is not: normalising each take to the ceiling
    /// divides out whatever makeup was added, so +10 dB and +12 dB render identically
    /// as long as the peak is set by a transient the compressor did not catch. That was
    /// measured on these very cards, and it is the trap this mode exists to avoid.
    Makeup,
}

/// What the command line asked for.
struct Args {
    input: PathBuf,
    out_dir: PathBuf,
    name: String,
    params: Params,
    /// Which level the two takes are matched to.
    level_match: LevelMatch,
    /// The peak ceiling both takes are brought to, dBFS.
    ceiling_db: f32,
    /// When set, the valve drive is **moved** over the excerpt instead of held: it
    /// rises from zero to this value at the middle of the kept region and comes back to
    /// zero at the end. This is how a card can demonstrate the valve — the colour is
    /// heard arriving and leaving, and the bypass can be compared at both ends where the
    /// two files are the same setting.
    valve_sweep: Option<f32>,
    /// Seconds to drop from the front of **both** takes, after processing.
    ///
    /// An engine that starts cold has no gain reduction yet, so its first few
    /// milliseconds pass at full level — and a large makeup then lifts that opening
    /// transient far above everything after it. The fix is not to hide the peak but to
    /// start the excerpt on a **warm** engine: the caller feeds a run-up of the source
    /// before the cut, and this many seconds of it are discarded from the output. Both
    /// takes lose exactly the same frames, so they stay sample-aligned.
    skip_s: f32,
}

fn run() -> Result<(), String> {
    let args = parse_args(std::env::args().skip(1))?;
    let wav = read_wav(&args.input)?;
    let frames = wav.left.len();
    let rate = wav.sample_rate as f32;

    fs::create_dir_all(&args.out_dir)
        .map_err(|e| format!("cannot create {}: {e}", args.out_dir.display()))?;

    // --- the bypass take ---------------------------------------------------
    //
    // Through the engine with the power switch off: the same code path a customer
    // gets, so nothing about the file changes — not even a sample of delay.
    let mut bypass_l = wav.left.clone();
    let mut bypass_r = wav.right.clone();
    let mut engine = Engine::new(rate);
    let off = Params {
        power: false,
        ..args.params
    };
    engine.prepare(rate, &off);
    for (l, r) in bypass_l.chunks_mut(BLOCK).zip(bypass_r.chunks_mut(BLOCK)) {
        let _ = engine.process_stereo(l, r, &off);
    }

    // --- the compressed take -----------------------------------------------
    let mut on_l = wav.left.clone();
    let mut on_r = wav.right.clone();
    let mut engine = Engine::new(rate);
    engine.prepare(rate, &args.params);
    // Every block's reduction is kept, not just the deepest: the *deepest* number alone
    // says nothing about what a listener hears. A single transient can pin it at 14 dB
    // while the unit does nothing the rest of the time, which is exactly how a set of
    // settings that sound identical came to be reported as producing 14 dB. The mean is
    // the number that describes level control; the peak describes the loudest instant.
    //
    // The run-up is known now, because a swept valve needs to know where the **kept**
    // region starts: the sweep must begin at zero on the first sample a listener hears,
    // not somewhere inside the discarded preroll.
    let skip = ((args.skip_s.max(0.0) * rate) as usize).min(frames);
    let kept_len = frames.saturating_sub(skip).max(1);
    let mut per_block: Vec<f32> = Vec::with_capacity(on_l.len() / BLOCK + 1);
    let mut valve_peak = 0.0f32;
    for (block, (l, r)) in on_l
        .chunks_mut(BLOCK)
        .zip(on_r.chunks_mut(BLOCK))
        .enumerate()
    {
        let mut p = args.params;
        if let Some(peak) = args.valve_sweep {
            // Triangular: 0 at the first kept sample, `peak` at the middle, 0 at the
            // end. Measured at the centre of the block, so the ends are exactly zero.
            let centre = block * BLOCK + l.len() / 2;
            let position = centre.saturating_sub(skip) as f32 / kept_len as f32;
            let triangle = 1.0 - (2.0 * position.clamp(0.0, 1.0) - 1.0).abs();
            p.valve_drive = (peak * triangle).clamp(0.0, 1.0);
            valve_peak = valve_peak.max(p.valve_drive);
        }
        let meter = engine.process_stereo(l, r, &p);
        per_block.push(meter.peak_reduction_db());
    }

    // --- the warm start ----------------------------------------------------
    //
    // Both takes came from a cold engine, so drop the run-up the caller supplied: the
    // engine has settled by the cut, and neither file carries its first-block transient.
    // The same frames come off both, so they remain sample-aligned.
    if skip > 0 {
        bypass_l.drain(..skip);
        bypass_r.drain(..skip);
        on_l.drain(..skip);
        on_r.drain(..skip);
    }
    let kept = on_l.len();

    // Statistics over the **kept** region only — the preroll is run-up, not excerpt.
    let first_kept_block = skip / BLOCK;
    let kept_blocks = &per_block[first_kept_block.min(per_block.len())..];
    let deepest = kept_blocks.iter().copied().fold(0.0f32, f32::max);
    let mean_reduction = if kept_blocks.is_empty() {
        0.0
    } else {
        kept_blocks.iter().sum::<f32>() / kept_blocks.len() as f32
    };

    // --- mastering level ----------------------------------------------------
    //
    // **Both takes are brought to the same peak ceiling, and nothing else.** That is
    // what mastering does with a compressor: the unit holds the peaks, which leaves
    // headroom, and the gain is then raised until the loudest sample is back at the
    // ceiling. The difference between the two files is therefore the thing a purchaser
    // is buying — the compressed take is *louder at the same peak*, because its
    // internal movement was reduced.
    //
    // The first version of this tool matched the two by RMS instead. That is the right
    // way to compare *character* in a null test, and the wrong way to demonstrate a
    // mastering chain: it pulls the compressed take back down by exactly the gain the
    // compression won, so the two files sound the same and the demonstration shows
    // nothing. (It was reported as "there is no difference" — correctly.)
    let ceiling = args.ceiling_db.clamp(-6.0, 0.0);
    let peak_bypass = peak(&bypass_l, &bypass_r);
    let peak_on = peak(&on_l, &on_r);
    let (trim_bypass, trim_on) = match args.level_match {
        LevelMatch::Rms => {
            // **Loudness-matched**, and the guard trims both takes, never one.
            //
            // A vari-mu with a slow attack lets transients through, so peak-only
            // matching leaves the compressed take several decibels *quieter* — which
            // reads as a volume change, not as compression. Matching RMS puts both
            // takes where the ear hears them as equally loud, so what the switch
            // changes is density and movement: the quiet passages ride up, the loud
            // ones sit down. If that matched take would overshoot the ceiling, **both**
            // are trimmed, so the match survives.
            let trim_bypass0 = if peak_bypass > 0.0 {
                ceiling - db(peak_bypass)
            } else {
                0.0
            };
            let target_rms = db(rms(&bypass_l, &bypass_r)) + trim_bypass0;
            let mut trim_on = if peak_on > 0.0 {
                target_rms - db(rms(&on_l, &on_r))
            } else {
                0.0
            };
            let mut trim_both = 0.0;
            let peak_after = db(peak_on) + trim_on;
            if peak_after > ceiling {
                trim_both = ceiling - peak_after;
                trim_on += trim_both;
            }
            (trim_bypass0 + trim_both, trim_on)
        }
        LevelMatch::Peak => {
            // **Each take to the same peak ceiling, nothing else.** This is how a
            // mastering chain is actually auditioned: the Output control is the makeup,
            // both files are finished at −1 dBFS, and the compressed one is louder and
            // denser by exactly what the unit won. The measurement printed below
            // (`louder_db`) is then a real reading of that, not a leftover.
            let tb = if peak_bypass > 0.0 {
                ceiling - db(peak_bypass)
            } else {
                0.0
            };
            let to = if peak_on > 0.0 {
                ceiling - db(peak_on)
            } else {
                0.0
            };
            (tb, to)
        }
        LevelMatch::Makeup => {
            // The bypass is the reference and goes to the ceiling. The ON take keeps the
            // level the unit produced — Output included — and is only trimmed if it
            // would clip. Never boosted: a take that came out quiet stays quiet, which
            // is information.
            let tb = if peak_bypass > 0.0 {
                ceiling - db(peak_bypass)
            } else {
                0.0
            };
            let to = if peak_on > 0.0 {
                (ceiling - db(peak_on)).min(0.0)
            } else {
                0.0
            };
            (tb, to)
        }
    };
    // Applied **either way**: a take that needs bringing down is brought down too, so
    // nothing the encoder sees is over the ceiling.
    if trim_bypass.abs() > 0.001 {
        let g = 10f32.powf(trim_bypass / 20.0);
        for s in bypass_l.iter_mut().chain(bypass_r.iter_mut()) {
            *s *= g;
        }
    }
    if trim_on.abs() > 0.001 {
        let g = 10f32.powf(trim_on / 20.0);
        for s in on_l.iter_mut().chain(on_r.iter_mut()) {
            *s *= g;
        }
    }
    let makeup_db = trim_on;
    let pair_db = 0.0f32;

    let dr_bypass = dynamics_db(&bypass_l, &bypass_r, rate);
    let dr_on = dynamics_db(&on_l, &on_r, rate);
    let dynamic_range_change_db = dr_on - dr_bypass;

    let base = args.out_dir.join(&args.name);
    write_wav(
        &base.with_file_name(format!("{}-bypass.wav", args.name)),
        &bypass_l,
        &bypass_r,
        wav.sample_rate,
    )?;
    write_wav(
        &base.with_file_name(format!("{}-on.wav", args.name)),
        &on_l,
        &on_r,
        wav.sample_rate,
    )?;

    let report = Report {
        name: &args.name,
        sample_rate: wav.sample_rate,
        frames: kept,
        seconds: kept as f32 / rate,
        // Measured from the two files as written, after the pair gain: the report is
        // about what a listener will actually hear, not about the source.
        peak_in_db: db(peak(&bypass_l, &bypass_r)),
        peak_out_db: db(peak(&on_l, &on_r)),
        rms_in_db: db(rms(&bypass_l, &bypass_r)),
        rms_out_db: db(rms(&on_l, &on_r)),
        louder_db: db(rms(&on_l, &on_r)) - db(rms(&bypass_l, &bypass_r)),
        dynamic_range_change_db,
        makeup_db,
        pair_db,
        max_reduction_db: deepest,
        mean_reduction_db: mean_reduction,
        valve_drive_peak: valve_peak,
    };
    println!("{}", report.to_json());
    Ok(())
}

/// One file's measurements, printed for the build script to fold into the manifest.
struct Report<'a> {
    name: &'a str,
    sample_rate: u32,
    frames: usize,
    seconds: f32,
    peak_in_db: f32,
    peak_out_db: f32,
    rms_in_db: f32,
    rms_out_db: f32,
    makeup_db: f32,
    /// Kept at 0: the pair is no longer attenuated together.
    pair_db: f32,
    /// How much louder the compressed take sits at the same peak, dB.
    louder_db: f32,
    /// How much the excerpt's 400 ms dynamic range moved, dB. Negative = compressed.
    dynamic_range_change_db: f32,
    max_reduction_db: f32,
    /// Mean block reduction over the excerpt, dB. The number that describes level
    /// control; the peak describes the loudest instant and can be wildly unrepresentative.
    mean_reduction_db: f32,
    /// The highest Valve Drive the take actually used, 0…1. Equal to the setting for a
    /// held value; the peak of the sweep for a moved one.
    valve_drive_peak: f32,
}

impl Report<'_> {
    fn to_json(&self) -> String {
        format!(
            "{{\"name\":{},\"rate\":{},\"frames\":{},\"seconds\":{:.2},\
             \"peak_in_db\":{:.2},\"peak_out_db\":{:.2},\"rms_in_db\":{:.2},\
             \"rms_out_db\":{:.2},\"makeup_db\":{:.2},\"pair_db\":{:.2},\
             \"louder_db\":{:.2},\"dynamic_range_change_db\":{:.2},\
             \"max_reduction_db\":{:.2},\
             \"mean_reduction_db\":{:.2},\
             \"valve_drive_peak\":{:.3}}}",
            json_str(self.name),
            self.sample_rate,
            self.frames,
            self.seconds,
            self.peak_in_db,
            self.peak_out_db,
            self.rms_in_db,
            self.rms_out_db,
            self.makeup_db,
            self.pair_db,
            self.louder_db,
            self.dynamic_range_change_db,
            self.max_reduction_db,
            self.mean_reduction_db,
            self.valve_drive_peak,
        )
    }
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn db(v: f32) -> f32 {
    if v > 0.0 {
        20.0 * v.log10()
    } else {
        -120.0
    }
}

/// Dynamic range as a listener would describe it: the spread between the loud and
/// quiet 400 ms blocks of the excerpt, dB. The span between the 90th and 10th
/// percentiles of the short-term level — a number a compressor is *supposed* to move,
/// and the one that tells whether the switch is doing anything audible.
fn dynamics_db(l: &[f32], r: &[f32], rate: f32) -> f32 {
    let win = (rate * 0.4) as usize;
    if win == 0 || l.len() < win * 4 {
        return 0.0;
    }
    let mut levels: Vec<f32> = l
        .chunks(win)
        .zip(r.chunks(win))
        .map(|(a, b)| {
            let sum: f32 = a.iter().chain(b.iter()).map(|s| s * s).sum();
            let n = (a.len() + b.len()).max(1) as f32;
            db((sum / n).sqrt().max(1e-9))
        })
        .collect();
    levels.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let at = |q: f32| {
        let i = ((levels.len() - 1) as f32 * q).round() as usize;
        levels[i.min(levels.len() - 1)]
    };
    at(0.90) - at(0.10)
}

fn peak(l: &[f32], r: &[f32]) -> f32 {
    l.iter().chain(r.iter()).fold(0.0f32, |m, s| m.max(s.abs()))
}

fn rms(l: &[f32], r: &[f32]) -> f32 {
    let n = l.len().min(r.len());
    if n == 0 {
        return 0.0;
    }
    let sum: f32 = l[..n].iter().chain(r[..n].iter()).map(|s| s * s).sum();
    (sum / (2.0 * n as f32)).sqrt()
}

// ---------------------------------------------------------------------------
// The command line
// ---------------------------------------------------------------------------

fn parse_args<I: Iterator<Item = String>>(mut it: I) -> Result<Args, String> {
    let mut input: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut name: Option<String> = None;
    let mut skip_s = 0.0f32;
    let mut level_match = LevelMatch::Rms;
    let mut ceiling_db = DEFAULT_CEILING_DB;
    let mut valve_sweep: Option<f32> = None;
    let mut params = Params {
        // A sensible starting point for a full mix: enough compression to hear, not
        // enough to squash — the build script overrides what it wants per file.
        compression: 0.55,
        input_db: 0.0,
        ..Params::default()
    };

    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--in" => input = Some(PathBuf::from(value()?)),
            "--out-dir" => out_dir = Some(PathBuf::from(value()?)),
            "--name" => name = Some(value()?),
            "--input-db" => params.input_db = num(value()?)?,
            "--compression" => params.compression = num(value()?)?,
            "--attack" => params.attack_ms = num(value()?)?,
            "--recovery" => params.recovery_ms = num(value()?)?,
            "--output-db" => params.output_db = num(value()?)?,
            // The panel speaks percent; the engine takes 0…1.
            "--valve-drive" => params.valve_drive = (num::<f32>(value()?)? / 100.0).clamp(0.0, 1.0),
            // 0 → this → 0 across the kept excerpt. The panel's percent; the engine
            // takes 0…1.
            "--valve-drive-sweep" => {
                valve_sweep = Some((num::<f32>(value()?)? / 100.0).clamp(0.0, 1.0))
            }
            "--model" => params.model = num::<f32>(value()?)? as usize,
            "--mode" => {
                params.mode = match value()?.as_str() {
                    "limit" => Mode::Limit,
                    "compress" => Mode::Compress,
                    other => return Err(format!("--mode takes compress or limit, not {other}")),
                }
            }
            "--level-match" => {
                level_match = match value()?.as_str() {
                    "rms" => LevelMatch::Rms,
                    "peak" => LevelMatch::Peak,
                    "makeup" => LevelMatch::Makeup,
                    other => {
                        return Err(format!(
                            "--level-match takes rms, peak or makeup, not {other}"
                        ))
                    }
                }
            }
            "--ceiling-db" => ceiling_db = num(value()?)?,
            "--skip" => skip_s = num(value()?)?,
            "--unlinked" => params.link = 0.0,
            "--no-sc-hp" => params.sc_hp = false,
            other => return Err(format!("unknown flag {other}")),
        }
    }

    Ok(Args {
        input: input.ok_or("--in is required")?,
        out_dir: out_dir.ok_or("--out-dir is required")?,
        name: name.ok_or("--name is required")?,
        params,
        level_match,
        ceiling_db,
        valve_sweep,
        skip_s,
    })
}

fn num<T: std::str::FromStr>(s: String) -> Result<T, String> {
    s.parse::<T>().map_err(|_| format!("not a number: {s}"))
}

// ---------------------------------------------------------------------------
// WAV, minimally
// ---------------------------------------------------------------------------

/// A stereo file at one rate, de-interleaved.
struct Wav {
    sample_rate: u32,
    left: Vec<f32>,
    right: Vec<f32>,
}

fn read_wav(path: &Path) -> Result<Wav, String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(format!("{} is not a RIFF/WAVE file", path.display()));
    }

    let mut cursor = 12usize;
    let mut fmt: Option<(u16, u16, u32, u16)> = None; // tag, channels, rate, bits
    let mut data: Option<&[u8]> = None;

    while cursor + 8 <= bytes.len() {
        let id = &bytes[cursor..cursor + 4];
        let len =
            u32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into().unwrap_or([0; 4])) as usize;
        let body_start = cursor + 8;
        let body_end = body_start.saturating_add(len).min(bytes.len());
        let body = &bytes[body_start..body_end];

        if id == b"fmt " && body.len() >= 16 {
            let tag = u16::from_le_bytes([body[0], body[1]]);
            let channels = u16::from_le_bytes([body[2], body[3]]);
            let rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
            let bits = u16::from_le_bytes([body[14], body[15]]);
            // WAVE_FORMAT_EXTENSIBLE (0xFFFE) keeps the real tag in its first two
            // bytes of the extension; treat it as the tag it says it is.
            let tag = if tag == 0xFFFE && body.len() >= 26 {
                u16::from_le_bytes([body[24], body[25]])
            } else {
                tag
            };
            fmt = Some((tag, channels, rate, bits));
        } else if id == b"data" {
            data = Some(body);
        }

        // Chunks are padded to an even length.
        cursor = body_start + len + (len & 1);
    }

    let (tag, channels, rate, bits) = fmt.ok_or("the file has no fmt chunk")?;
    let data = data.ok_or("the file has no data chunk")?;
    if channels == 0 || channels > 2 {
        return Err(format!(
            "{channels} channels: this tool takes mono or stereo"
        ));
    }

    let frames = data.len() / (channels as usize * (bits as usize / 8).max(1));
    let mut left = Vec::with_capacity(frames);
    let mut right = Vec::with_capacity(frames);
    let ch = channels as usize;

    for frame in 0..frames {
        let mut pair = [0.0f32; 2];
        for (c, slot) in pair.iter_mut().take(ch).enumerate() {
            let i = (frame * ch + c) * (bits as usize / 8).max(1);
            *slot = match (tag, bits) {
                (3, 32) => f32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]),
                // Float padded into 64 bits, which some writers emit.
                (3, 64) => f32::from_le_bytes([data[i + 4], data[i + 5], data[i + 6], data[i + 7]]),
                (1, 16) => i16::from_le_bytes([data[i], data[i + 1]]) as f32 / 32768.0,
                (1, 24) => {
                    let v = i32::from_le_bytes([0, data[i], data[i + 1], data[i + 2]]);
                    v as f32 / 8_388_608.0
                }
                (1, 32) => {
                    i32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as f32
                        / 2_147_483_648.0
                }
                (t, b) => return Err(format!("unsupported sample format: tag {t}, {b} bits")),
            };
        }
        // A mono file feeds both channels, so a customer hears it as its host would.
        if ch == 1 {
            pair[1] = pair[0];
        }
        left.push(pair[0]);
        right.push(pair[1]);
    }

    Ok(Wav {
        sample_rate: rate,
        left,
        right,
    })
}

/// Write a 32-bit float WAV. Float in, float out: no dither, no clipping, and the
/// encoder that follows does the only lossy step.
fn write_wav(path: &Path, left: &[f32], right: &[f32], rate: u32) -> Result<(), String> {
    let n = left.len().min(right.len());
    let data_len = (n * 2 * 4) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);

    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");

    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2 * 4).to_le_bytes()); // byte rate
    out.extend_from_slice(&8u16.to_le_bytes()); // block align
    out.extend_from_slice(&32u16.to_le_bytes()); // bits

    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        out.extend_from_slice(&left[i].to_le_bytes());
        out.extend_from_slice(&right[i].to_le_bytes());
    }

    fs::write(path, &out).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wav_round_trips_through_the_writer_and_reader() {
        let dir = std::env::temp_dir().join("vmu-ab-render-test");
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("tone.wav");

        let n = 480;
        let left: Vec<f32> = (0..n).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let right: Vec<f32> = left.iter().map(|s| s * 0.8).collect();
        write_wav(&path, &left, &right, 48_000).expect("write");

        let back = read_wav(&path).expect("read");
        assert_eq!(back.sample_rate, 48_000);
        assert_eq!(back.left.len(), n);
        for (a, b) in left.iter().zip(back.left.iter()) {
            assert!((a - b).abs() < 1e-6, "float samples must survive exactly");
        }
    }

    #[test]
    fn a_mono_file_is_fed_to_both_channels() {
        let dir = std::env::temp_dir().join("vmu-ab-render-mono");
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("mono.wav");

        // hand-build a 16-bit mono file
        let n = 4;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + (n * 2) as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&44_100u32.to_le_bytes());
        out.extend_from_slice(&88_200u32.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&((n * 2) as u32).to_le_bytes());
        for v in [0i16, 16384, -16384, 0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        fs::write(&path, &out).expect("write mono");

        let back = read_wav(&path).expect("read mono");
        assert_eq!(back.left, back.right);
        assert_eq!(back.left.len(), n);
    }

    #[test]
    fn the_report_is_one_line_of_json() {
        let r = Report {
            name: "rock & roll",
            sample_rate: 48_000,
            frames: 100,
            seconds: 0.002,
            peak_in_db: -1.0,
            peak_out_db: -1.2,
            rms_in_db: -14.0,
            rms_out_db: -14.1,
            makeup_db: 0.5,
            pair_db: 0.0,
            louder_db: 4.2,
            dynamic_range_change_db: -2.5,
            max_reduction_db: 3.2,
            mean_reduction_db: 1.1,
            valve_drive_peak: 0.5,
        };
        let j = r.to_json();
        assert!(!j.contains('\n'));
        assert!(j.contains("\"name\":\"rock & roll\""));
        assert!(j.contains("\"max_reduction_db\":3.20"));
        assert!(j.contains("\"valve_drive_peak\":0.500"), "{j}");
    }

    /// The sweep the valve card uses: zero at both ends of the excerpt, the peak in the
    /// middle. Checked as arithmetic rather than by rendering, because the shape is the
    /// claim: a listener must be able to compare the two files where the valve is *out*
    /// of the way.
    #[test]
    fn the_valve_sweep_starts_and_ends_at_zero() {
        let triangle = |position: f32, peak: f32| {
            (peak * (1.0 - (2.0 * position.clamp(0.0, 1.0) - 1.0).abs())).clamp(0.0, 1.0)
        };
        assert_eq!(triangle(0.0, 0.5), 0.0);
        assert_eq!(triangle(1.0, 0.5), 0.0);
        assert!((triangle(0.5, 0.5) - 0.5).abs() < 1e-6);
        assert!((triangle(0.25, 0.5) - 0.25).abs() < 1e-6);
        // Never past the panel's ceiling, whatever it is asked for.
        assert_eq!(triangle(0.5, 3.0), 1.0);
    }

    #[test]
    fn the_sweep_is_optional_and_takes_percent() {
        assert_eq!(parse(&[]).valve_sweep, None);
        assert!((parse(&["--valve-drive-sweep", "50"]).valve_sweep.unwrap() - 0.5).abs() < 1e-6);
        // A held value and a sweep are different instructions and both may be given:
        // the sweep wins while it runs.
        let a = parse(&["--valve-drive", "20", "--valve-drive-sweep", "50"]);
        assert!((a.params.valve_drive - 0.2).abs() < 1e-6);
        assert!((a.valve_sweep.unwrap() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_bad_flag_is_an_error_not_a_panic() {
        let args = vec!["--nonsense".to_string()];
        assert!(parse_args(args.into_iter()).is_err());
    }

    fn parse(extra: &[&str]) -> Args {
        let mut argv: Vec<String> = ["--in", "a.wav", "--out-dir", "o", "--name", "n"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        argv.extend(extra.iter().map(|s| s.to_string()));
        parse_args(argv.into_iter()).expect("valid arguments")
    }

    /// The two switches the Hear it page uses to make the unit audible: the makeup on
    /// the Output control and the valve drive, both in the panel's own units.
    #[test]
    fn output_and_valve_drive_reach_the_params() {
        let a = parse(&["--output-db", "6.5", "--valve-drive", "35"]);
        assert_eq!(a.params.output_db, 6.5);
        assert_eq!(parse(&[]).ceiling_db, DEFAULT_CEILING_DB);
        assert!((a.params.valve_drive - 0.35).abs() < 1e-6);
        // The panel's 0-100 % cannot drive the engine past its own ceiling.
        let b = parse(&["--valve-drive", "250"]);
        assert_eq!(b.params.valve_drive, 1.0);
    }

    #[test]
    fn the_ceiling_is_a_number_the_caller_owns() {
        assert_eq!(parse(&["--ceiling-db", "-2.5"]).ceiling_db, -2.5);
        // A caller cannot ask for headroom above full scale.
        assert_eq!(
            parse(&["--ceiling-db", "3"]).ceiling_db.clamp(-6.0, 0.0),
            0.0
        );
    }

    #[test]
    fn the_level_mode_is_explicit_and_checked() {
        assert!(parse(&[]).level_match == LevelMatch::Rms);
        assert!(parse(&["--level-match", "peak"]).level_match == LevelMatch::Peak);
        assert!(parse(&["--level-match", "makeup"]).level_match == LevelMatch::Makeup);
        assert!(parse_args(
            [
                "--in",
                "a.wav",
                "--out-dir",
                "o",
                "--name",
                "n",
                "--level-match",
                "loud"
            ]
            .iter()
            .map(|s| s.to_string())
            .into_iter()
        )
        .is_err());
    }
}
