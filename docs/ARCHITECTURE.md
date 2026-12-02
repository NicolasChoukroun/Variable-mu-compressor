# Architecture: TypeScript frontend, Rust engine, Tauri packaging, four plugin formats

> **Built.** This plan is implemented at the repository root, modelled on NikVerb. The
> engine, the plugin shell, the panel and the app's commands are written and pass 32
> tests; a real VST3 and CLAP bundle come out of it. `README.md` is how to build it and
> `docs/PORTING.md` is the honest list of what is still unbuilt — AU, the macOS editor,
> and the Tauri app itself. The plan below is kept because it explains **why** each
> decision was made, which the code cannot.

This is the plan I would actually build, including the parts that are awkward. There is one significant correction to the brief up front, and one structural decision that determines whether the project succeeds.

---

## First, the two things to settle before any code

### Audio Units only exist on macOS

"AU on PC and Unix" is not possible, and it is not a tooling problem — Audio Units is an Apple `AudioComponent` API that ships with CoreAudio. Windows and Linux have no AU host and no AU loader. The realistic matrix is:

| Platform | Formats |
|---|---|
| Windows (x64, arm64) | VST3, CLAP, standalone |
| macOS (arm64, x64) | VST3, CLAP, AUv2, AUv3, standalone |
| Linux (x64, arm64) | VST3, CLAP, standalone |

That matches what you already ship, plus CLAP, plus standalone on all three. AAX stays out for the reason in your AGENTS.md.

### Tauri cannot be the plugin UI

This is the structural decision, and getting it wrong costs months. Tauri is a standalone application shell: it owns a process, an async runtime, a resource protocol and a window. A plugin editor is the opposite — it is a child window the *host* owns and pumps messages for, inside the host's process, often under a stricter thread model than a normal app. Trying to instantiate Tauri inside an Ableton, Logic or Pro Tools plugin editor is where these projects die.

The correct split is: **Tauri for the standalone app only.** The plugin editor uses a plain webview created by the plugin's own editor (`wry`, the same crate Tauri is built on) and loads the same TypeScript bundle. You get one UI codebase, two shells. The TypeScript build produces a static bundle; both shells load it from disk or embedded bytes.

If you would rather not run a webview inside the host at all, the alternative is a Rust-native UI (egui or vizia) for the plugin and the web UI only in the standalone. That is more code and less visual freedom, but it removes an entire class of host-compatibility bugs. Given that your current panel is seventeen layered PNGs with rotation and fades, the webview is the better fit — the web stack is genuinely good at exactly that.

---

## The crate layout

Four crates, with a strict dependency direction. Nothing below `vm-core` may know that plugins exist.

```
repository root/
├── crates/
│   ├── vm-core/            pure DSP. no_std-friendly. zero deps.
│   │   ├── src/lib.rs
│   │   ├── src/valve.rs        the five models as data
│   │   ├── src/detector.rs     feedback loop, side-chain HP, memory
│   │   ├── src/tube.rs         ADAA nonlinearity
│   │   ├── src/transformers.rs biquads, LF core saturation
│   │   └── src/params.rs       the single source of truth for parameters
│   ├── vm-params/          generates TS types + JSON schema from params.rs
│   ├── vm-plugin/          format adapters (nih-plug or truce)
│   └── vm-ui/              wry editor + asset bundling
├── ui/                     TypeScript + Vite
├── app/                    Tauri standalone shell
└── xtask/                  build, bundle, validate, test-render
```

The critical rule: `vm-core` has **no platform, no allocator, no logging, no serde** in the processing path. It takes a parameter struct and a buffer, and returns a buffer. That is what makes it testable, portable, and impossible to accidentally block on I/O in the audio thread.

### Parameters as one source of truth

Every parameter lives once, in `params.rs`, as a struct with range, default, unit and display name. A small generator (`ts-rs` or `specta`) emits the TypeScript types and the JSON metadata the UI uses to build controls. This kills the most common plugin bug class in this architecture — the UI and the DSP disagreeing about a range after a refactor.

The parameter set I would ship, matching the front panel you sent:

| ID | Range | Notes |
|---|---|---|
| `input` | −12 to +12 dB | drive into the transformer; continuous |
| `threshold` | 0 to 100 % | mapped to the threshold sweep; MIN is most extreme |
| `attack` | 5 to 70 ms | 50 ms at centre; the 5 ms floor is what catches a peak |
| `recovery` | 5 steps | 0.2 / 0.4 / 0.6 / 4 / 8 s |
| `mode` | Compress / Limit | knee and loop gain |
| `link` | 0 to 100 % | DC control voltage combined, not audio |
| `hp_sc` | off / 100 Hz | side-chain only; audio path untouched |
| `output` | −12 to +24 dB | T-pad after the output transformer |
| `tube` | 5 models | 6386U, 6BA6, 6BC8, 6K7, 6SK7 |
| `valve` | 0 to 100 % | valve drive: the gain cell's own curve, off-balance pair; 0 % is the measured engine |
| `power` | on / off | true bypass with matched delay |

Note what is absent: there is no ratio control, because a vari-mu does not have one. That is not a limitation to apologise for; it is the identity of the product.

---

## Choosing the plugin framework

Three viable routes in 2026, with honest trade-offs.

**nih-plug** gives CLAP, VST3 and standalone out of the box, one macro per format, sample-accurate automation, SIMD helpers and a real-time-safe background task system. It has no AU export — issue #63 on the original repository is explicit that AUv2 is low priority. You get AU by wrapping the CLAP build with `clap-wrapper` (CMake, free-audio) or `clap-wrapper-rs` (a Cargo-native alternative). One caveat to verify yourself rather than trust: the original `robbert-vdh/nih-plug` repository is no longer maintained and development moved to a hard fork at `codeberg.org/BillyDM/nih-plug`, with a read-only GitHub mirror. Check which one you are pinning before you commit, and pin an exact version.

**truce** (truce.audio) is the most complete single-crate option: CLAP, VST3, VST2, LV2, AUv2, AUv3, AAX and standalone from one `Plugin` trait, plus CLI tooling for signing, notarisation and installers. That is exactly your format matrix, natively, with no wrapper step. The trade-off is that it is a younger, smaller ecosystem than nih-plug, and you are betting on one maintainer's roadmap for the formats you most need to be bulletproof — AU especially.

**clap-first with an explicit wrapper** (CLAP is the portable intermediate, `clap-wrapper` produces VST3 and AUv2 from it) is what the NovoNotes ADC 2026 talk describes for a commercial product with 15k+ users: Rust DSP, web UI, zero C++. It is the most battle-tested pattern for "Rust plus webview", and the wrapper is C++ but you never touch it.

My recommendation is **nih-plug for VST3/CLAP/standalone, plus `clap-wrapper` for AU, with a spike of truce alongside it**. Build the same `vm-core` against both, measure how each handles AU validation and host quirks on macOS, and keep the one that ships. The DSP does not change either way, because it never knows which adapter called it. That spike costs a week and saves an unquantifiable amount of pain later.

### AU is the format that will cost you the most time

Budget for it honestly. AUv2 is a `.component` bundle with an `Info.plist` carrying four-character manufacturer and subtype codes, and it must pass `auval`. Logic and GarageBand only speak AU, so it is not optional on macOS. Expect to iterate against `auval` and to need `killall -9 AudioComponentRegistrar` to flush the AU cache during development. AUv3 is an app extension with its own sandboxing rules; ship AUv2 first and treat AUv3 as a separate milestone.

Also note the parameter metadata must be identical between VST3, CLAP and AU. Because your parameters come from one Rust struct, this is free — which is a concrete argument for the `vm-core` design above.

---

## The UI bridge

The audio thread must never wait for anything, ever. The bridge is therefore one-directional per concern, with no locks anywhere near the audio callback.

Audio thread to UI: the engine writes gain reduction, input and output meter values into a lock-free single-producer ring (`rtrb`) at most once per block. The UI polls it on `requestAnimationFrame`. Dropping samples is fine; blocking is not.

UI to audio thread: parameter changes are `AtomicU32` bits of the `f32` value, written by the UI and read once per block into the engine's parameter struct. Smoothing happens in `vm-core`, not in the UI and not in the adapter, so it behaves identically in every host and in the standalone.

State save and restore is a versioned binary blob produced by `vm-core` and never parsed on the audio thread. The host calls `getState` on the message thread; the engine serialises from atomics. Version the format from day one — you will change the model table, and an old session must still load.

Enforce the audio-thread rules mechanically rather than by discipline: a CI clippy pass with `clippy::disallowed_types` banning `Mutex`, `RwLock`, `Vec` push and `println!` inside `vm-core`'s processing modules.

---

## Licensing

**Decided: $49, one licence per person, closed source.** The application, the plug-in and
the panel artwork are © 2026 Nicolas Choukroun, all rights reserved. They are not
redistributable; the source is not published and the repository is private. The terms
published on the product's site govern. The application carries no copyleft obligation
from any dependency, which is the point of the Rust + nih-plug + CLAP stack recorded
above.

Two things this decides for us, and they are easy to get wrong. The **VST3 SDK** is
dual-licensed (GPLv3 or a Steinberg agreement); a closed-source VST3 build relies on the
Steinberg arm, so the VST3 binary is distributed under those terms and not as open
source. And the **UI assets** — the plate and knob photographs, the panel artwork — were
never part of any source licence; they stay with the copyright holder and must not be
published with the code.

---

## Build, test, ship

The CI matrix is Windows x64 and arm64, macOS arm64 and x64, Linux x64 and arm64, and each builds all applicable formats plus the standalone. Beyond compiling, each platform runs the validator it actually has: `pluginval` at strictness 10 for VST3 on all three, `clap-validator` for CLAP. There is no AU in the matrix because there is no AU: the product ships VST3, CLAP and the standalone only.

The test that will save you the most time is not in the list above: **golden renders**. A small `xtask` command renders a fixed set of signals through `vm-core` at fixed settings and compares against committed reference buffers with a tolerance. Every DSP change then has a diff, so you can see what a model tweak actually did instead of arguing about it in a DAW. The measurement harness in `prototype/src/main.rs` is the seed of this — promote its five measurements to assertions and you have a regression suite for the sound itself.

Packaging: `cargo-truce`-style installers if you go that route, or your existing Inno Setup and `pkg` scripts if you keep them. Tauri's own bundler handles the standalone app (MSI/NSIS, DMG, `.deb`/AppImage), which is one of the genuine benefits of using it at all. Keep the plugin and the app as separate artefacts in the same release; users expect the plugin, and the standalone is a bonus for tracking.

---

## Order of work

Phase one is `vm-core` alone, no plugins, no UI: the feedback loop, the five models, the measurement harness, and golden renders. Get the numbers right while the only feedback loop is the one in the DSP. This is also where the remaining calibration lives — the Limit mode reaching toward 20:1 rather than 4.8:1, and the per-model drive values that decide how much character you want.

Phase two is one format, VST3 on Windows, with the Wry editor wired to the TypeScript bundle. One format, one platform, until it loads in FL Studio and in `pluginval` without complaint. This is where you discover whether the webview editor behaves inside a host, and it is much cheaper to discover it here than after four formats exist.

Phase three adds CLAP and the Tauri standalone, which should be nearly free because neither touches the engine.

Phase four is AU on macOS, and it should be last because it is the format most likely to consume time and the least likely to change the product.

Do not parallelise the formats. The abstraction only holds if the first one is genuinely solid — and if `vm-core` is right, the second and third are adapters.

---

## What I would tell you if you only read one paragraph

The rewrite is worth doing, but the rewrite is not the interesting part. Moving from JUCE to Rust, TypeScript and Tauri changes how the plugin is built and shipped; it does not by itself change how it sounds. The sound change comes from three decisions I measured in the prototype: closing the detector loop, letting the ratio emerge from the tube curve instead of a knob, and getting the harmonic order right. Do those first, in the language you already have, and you will know within a week whether the product is what you want. Then do the rewrite, because at that point you are porting something you trust rather than one you are still discovering.
