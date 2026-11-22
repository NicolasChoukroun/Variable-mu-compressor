# Vari-Mu prototype

A dependency-free Rust implementation of the engine I would replace the current DSP with. It is a measurement instrument as much as a DSP core: `cargo run --release` prints every table quoted in `../docs/EVALUACION_VARI_MU.md` and writes the CSVs and charts in `measurements/`.

## What it demonstrates

The detector closes a feedback loop whose gain is explicit, so the ratio emerges from the tube curve instead of a knob. A progressive exponent makes the open-loop ratio climb with drive. Release is a single follower modulated by depth and a three-second memory of how long compression has persisted. The nonlinearity is push-pull with zero even-order content for the 6386U, anti-aliased by first-order ADAA that fades in only once gain reduction is doing real work.

## Build and measure

```
cargo run --release
```

Writes `out/*.csv`, then regenerate the charts with `python3 charts.py` (needs matplotlib). Charts are committed under `measurements/`.

## Structure

`src/dsp.rs` is the engine: `VariMu` with the five models, the loop, the biquads and the ADAA nonlinearity. `src/main.rs` is the harness: static curve, harmonic profile, dynamics, program dependence, response, feedback comparison, aliasing and CPU cost.

## What this is not

It is a calibrated prototype, not a plugin. There is no oversampling beyond ADAA, no state serialisation, no MIDI or sample-accurate automation, and the per-model character values have been set against measured targets rather than against listening tests. The remaining work is in `../docs/EVALUACION_VARI_MU.md`.
