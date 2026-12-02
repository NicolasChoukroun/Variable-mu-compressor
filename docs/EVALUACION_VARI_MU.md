# Is it a Vari-Mu? An honest evaluation of the VARIABLE MU engine

> **Status, 2026-11-23.** This document evaluates the *original JUCE processor* and the
> first Rust rewrite of it, and it is kept as the record of why the engine was rebuilt.
> Parts of it describe code that no longer exists. In particular, the "progressive
> exponent" `p0`/`p1` and its wording, and the `fb_mix` blend of input level into the
> detector, were both replaced on 2026-11-23 by a per-valve ratio schedule integrated from
> the reference manual's published curve — the `fb_mix` blend was a workaround for a
> linear gain law, which is what capped it at 2:1. See `engine/src/ratio.rs`, the README's
> "Where weight comes from", and the changelog. The wider analysis below — feedback vs
> feed-forward, the need to remove the ratio knob, odd-order dominance — still stands, and
> the engine now meets it.


I read `PluginProcessor.cpp` line by line, read your own measurement files in `resultados/`, and then rebuilt the core in Rust so the answer would rest on numbers instead of opinion. Everything below is measured at 48 kHz against the specifications you sent: Compress 1.5:1, Limit 4:1 rising to 20:1, attack 25–70 ms, recovery 0.2/0.4/0.6/4/8 s, under 0.1 % THD at 1 kHz, flat 20 Hz–25 kHz, fully differential.

Short answer: **it is a good-sounding character compressor, but it is not a vari-mu.** It is a feed-forward soft-knee compressor with a tube-flavoured waveshaper bolted on the output. That is a legitimate design, and people have shipped hits with worse. But it means the two things that make a vari-mu sound like a vari-mu are both missing.

---

## The five things that make it not a vari-mu

### 1. The detector reads the input, not the output

This is the big one. In your `processBlock`, the envelope is measured from `buffer` before the gain is applied (line 131), which is a **feed-forward** topology. A real vari-mu — Fairchild, Gates, Manley — is **feedback**: the side-chain listens *after* the gain stage, so the gain reduction feeds back into its own detector.

That single wire changes the behaviour far more than any of the five valve profiles. A feedback loop is self-limiting: it converges instead of overshooting, its ratio is set by the loop instead of a knob, and it leaves program-dependent traces that feed-forward designs don't have. You can hear it as "glue" rather than "grab". Your code cannot produce it, no matter how the profiles are tuned.

My prototype proves the difference is real and measurable. At the same settings, a feedback loop and a feed-forward loop diverge by 20 dB:

| Input | Feedback loop (out) | Feed-forward (out) |
|---|---|---|
| −24 dBFS | −32.98 | −41.58 |
| −18 dBFS | −30.02 | −41.70 |
| −6 dBFS | −24.12 | −41.56 |
| 0 dBFS | −21.16 | −41.37 |

The feedback version tracks the input. The feed-forward version slams everything to the same ceiling. Those are different instruments.

### 2. It has a ratio knob, which a vari-mu does not have

Line 92 computes `ratio = 1.25 + (maximumRatio − 1.25) · compression^exponent`, and the 6386U profile caps `maximumRatio` at **2.0**. So no matter how hard you push it, the 6386U can never compress harder than 2:1. On a real unit the ratio is a *consequence* of the tube curve at the current bias: it starts around 1.5:1 in Compress and climbs toward 20:1 in Limit. Yours is a fixed number chosen by a knob position.

Worse, this is why the plugin can never do limiting. At 100 % Compression and +6 dB of input it will always pass roughly +3 dB. A vari-mu at that drive is supposed to stop the signal moving.

### 3. The harmonics are backwards

Your own `resultados/armonicos.csv` is the clearest evidence in the whole repository. At −18 dBFS the 6386U shows **H2 at −44.3 dB and H3 at −63.9 dB** — the second harmonic sits *19.6 dB above* the third. At −6 dBFS it is −41.8 versus −51.0, still even-dominant.

A 6386 in a Fairchild, and the Manley stage, are **push-pull into a transformer**. Push-pull cancels even-order distortion by construction. The signature is odd-dominant, and the Manley is specified at *under 0.1 % THD at 1 kHz* precisely because the topology is clean until you drive it. Your measured THD is 0.611 % to 0.858 % — six to nine times the reference figure — and it is the wrong *kind* of distortion.

So the plugin adds a warm, single-ended, triode-ish colour where the real thing adds a cleaner, odd-order, transformer-ish weight. That is not a tuning problem; it is the wrong transfer function. It is also why the unit sounds more like a saturation box than a glue compressor.

### 4. The release is not program-dependent, though the documentation says it is

`README.md` claims "la recuperación varía con el nivel de la señal". The code does not do that. It runs two fixed followers, one at `fastReleaseMs` and one at `slowReleaseMs`, and mixes them with a **constant** `slowReleaseMix` (line 153). That is a two-stage release, not a level-dependent one: the split never changes with signal, history or depth.

A real vari-mu (and any T4-style opto) releases more slowly the longer and deeper it has been compressing, because the control capacitor charges through a tube whose resistance rises with bias. That is the mechanism behind the "slow reaction that people hear as glue". You can see it in the dynamics-main collection you sent: its opto model carries a `memory` integrator that stretches release up to 7× (`opto.js` lines 15, 61–63). That is the missing circuit.

### 5. There is no detector high-pass

The Manley v9 has a **HP SC** switch that high-passes the side-chain at 100 Hz so bass doesn't trigger the compressor, while leaving the audio path untouched. You have nothing equivalent, so a bass-heavy mix will pump the whole bus.

---

## Things the current code does well

I want to be fair, because this is not a bad codebase.

The real-time discipline is solid: no allocations in `processBlock`, a precomputed 6001-entry gain table, coefficients computed once per block rather than per sample, and chunked processing for blocks larger than the prepared size. The model fade (`modelFadeLength = 512`) is a genuinely good touch — switching valves without a click is harder than it looks. The parameter set is small and honest, and the UI work is well beyond what most hobby plugins achieve.

The structure of `ValveModel` is also well chosen: threshold offset, ratio cap, exponent, knee, attack, dual release, harmonic drive, even/odd balance, tone cutoff, split band. That is the right *set of things* for a valve model. The problem is what the numbers are wired into, not the existence of the numbers.

---

## What I built instead, and what it measures

The prototype in `prototype/` is a single Rust file (`src/dsp.rs`, roughly 400 lines) with no dependencies. It runs five measurements and writes CSVs plus the charts below. It is not a finished product — it is a demonstration that the topology can be fixed and that the fix is measurable.

### Topology

The detector always reads the input through a 100 Hz side-chain high-pass, and the feedback loop is applied explicitly as `effective_level = level − loop_gain · gain_reduction`. Writing it that way turns loop gain into a design choice instead of an accident of wiring. That matters because of a theorem worth knowing: **a pure feedback loop mathematically cannot exceed 2:1.** Work the algebra and the closed-loop slope is `1/(2 − 1/R)`, which tends to 2 as the open-loop ratio tends to infinity. That is why the reference unit's "20:1" implies partial feed-forward, and why I expose a `fb_mix` per model and a Compress/Limit mode. Everything else follows from it.

The gain computer uses a progressive exponent: `p` rises from `p0` to `p1` with the amount over threshold, so the open-loop ratio is `1/(1 − p)` and it climbs as the tube is pushed. The curve then passes through a soft knee whose width *shrinks* in Limit mode — which reproduces Manley's note that the knee sharpens in Limit, and softens again as more limiting is applied.

Release is a single follower whose time constant is modulated by two things: current depth and a 3-second memory of how long compression has persisted. That gives the four-to-five-fold stretch a real unit has.

### Results

Static curve. Compress rises from 1.15:1 at the knee to about 2.5:1 and then holds. Limit starts near 2.9:1, reaches 4.8:1 by −22 dBFS, and settles around 4.3:1 at full scale. Against the target of 1.5:1 and 4:1-to-20:1, Compress is right and Limit is in the right family but does not climb toward 20:1 — the figure my model sustains is about 4.8:1. Closing that last stretch needs either more feed-forward than I was willing to use without listening tests, or a second gain stage, and I would not claim it until it is measured on real material.

![Static gain curve](prototype/measurements/chart_static.png)

Harmonics. With the 6386U set to zero asymmetry — a truly balanced push-pull — H2 drops to about −145 dB and H3 carries the distortion, rising from −120.8 dB at −30 dBFS to −74.5 dB at −6 dBFS. THD runs from 0.0002 % to 0.019 %, comfortably inside the sub-0.1 % specification, and the even-order content is 50 to 70 dB below the odd. That is the correct polarity and the correct order of magnitude, which the current engine has inverted.

![Harmonic balance and THD](prototype/measurements/chart_harmonics.png)

One honest caveat: at 0.019 % the prototype is *clean*. The reference unit is also clean by design, so this is defensible, but if you want the plugin to have audible character at normal settings you will need to raise `drive` per model and then calibrate by ear. This is the one number I would not ship without listening on your own material — measurement can tell you the order is right, not that the amount is musical.

Dynamics. Attacks land at 15.8 to 31.3 ms and recoveries at 0.98 to 3.5 s, with recovery stretching about 5× from its fast value. Across burst depths it moves from 3.13 s at −12 dBFS to 3.70 s at −3 dBFS, so it is genuinely program-dependent rather than a fixed mix.

![Dynamics by model](prototype/measurements/chart_dynamics.png)

Response. Within ±1 dB from 20 Hz to 22 kHz at nominal level, which meets the 20 Hz–25 kHz target in spirit. The ADAA anti-aliasing is deliberately faded in only once gain reduction passes about 20 %, because first-order ADAA is a boxcar average and costs roughly 2 dB at 10 kHz — paying that price at nominal levels to fix aliasing that isn't there would be a bad trade.

![Frequency response](prototype/measurements/chart_response.png)

Cost. About 0.6 % of one core for stereo at 48 kHz on this machine, with the caveat that this is a desktop build measured in a VM.

---

## What I would change in the current engine, in order of importance

If you keep the current architecture and do not rewrite, these are the changes that buy the most sound per line of code.

First, move the detector to the output and close the loop, with an explicit loop gain. This alone changes the feel more than everything else combined, and it is perhaps thirty lines in `processBlock`.

Second, delete `maximumRatio` and `curveExponent` and replace them with the progressive exponent `p0`/`p1`/scale. The ratio should be an output of the curve, not an input to it. This is what lets the plugin limit.

Third, flip the harmonic structure. Set the 6386U asymmetry to zero, make odd-order dominant on every model, and pull THD down toward 0.1 % at nominal level. If you want more colour, scale it with gain reduction rather than adding even-order content.

Fourth, make release a function of depth and history instead of a fixed two-way mix. The `memory` integrator in `dynamics-opto` is a working eight-line example.

Fifth, add a 100 Hz side-chain high-pass. It is a one-pole filter and it will stop bass from pumping the bus.

Sixth, and separately: with Power OFF you return audio without the latency you declare. That is already in your known-limits list; it becomes trivially fixable once the engine has a real bypass path with matched delay.

---

## On the "can you do it better" question

Yes, on the specific axis of *being a vari-mu*, and the numbers above are the evidence. No, on the axis of *being finished*: a measured prototype is not a shipping plugin. What is missing between them is calibration by ear, a proper oversampler if you want to push drive harder, preset and state migration, and validation in real hosts.

There is also a strategic point worth more than any of this. Your README says the models are "aproximaciones perceptuales" and not exact emulations, which is honest and legally sensible. The temptation, once the topology is right, will be to claim Fairchild or Manley equivalence. Do not. The better position, and the one the measured data actually supports, is: *this is a vari-mu-topology compressor with five valve characters, built from the same principles as the classic units and measured against their specifications.* That is a stronger claim than a vague "inspired by", and it is defensible in a review.

---

## Files

`prototype/src/dsp.rs` is the engine. `prototype/src/main.rs` is the measurement harness — it produces every table above and is the thing to run after any tuning change. `prototype/charts.py` regenerates the four charts from the CSVs. Build with `cargo run --release` from inside `prototype/`; it needs no dependencies beyond the Rust toolchain.
