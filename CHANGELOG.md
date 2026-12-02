# Variable MU Compressor changelog

- **0.1.22 build 13** (2026-12-02, Windows): VST3 + CLAP + Standalone + installer built and staged.

## [Unreleased]

### The licence key pair is in place (2026-12-01)

- **This build can be registered.** `core/src/license_pubkey.rs` carried the all-zero
  placeholder, so `verify()` refused every key with "this copy was built without its
  licence key" — correct, but the product could not sell. The pair now exists:
  `license_manager/keys/variablemu-private.key` (secret) and the matching public key
  compiled here.
- `the_build_carries_a_real_key` fails if the placeholder is ever put back, and
  `key_matches_reference_vector` pins the algorithm to a licence actually issued with
  this key, the way Nikkomander and Nikkosynth do.
- A licence covers three computers per seat (one seat here), so three machines.

### Valve drive: 20 % on a master, and one card that moves it (2026-11-24)

- **The second take is named per card.** "Compressed" is the wrong word on the valve
  card, which applies no gain reduction at all: its switch now reads **Valve Distortion**.
  The plan (`mixes.json`) carries an optional `take`, `render_audio.py` copies it into
  `index.json`, and `build.py` uses it for the button and the no-JavaScript link. Every
  other card still says Compressed. The blind test needed no change: it captures both
  labels from the markup and swaps them for A/B itself.
- **Owner: "Valve drive is too harsh in the master. Don't put more than 20 % valve drive
  on master."** The two master cards are now at **20 %** (they were 50 %). Measured, the
  harshness was real: at 50 % the master cards put 6.8 % → 11.9 % of the energy above
  3 kHz — nearly double — where at 20 % it is 6.7 % → 8.7 %.
- **The drum cards are unchanged** at 45 %: the owner asked for the loop to stay, and its
  span is only 5.7 → 8.5 %, so the same drive is colour rather than grit there.
- **The "Valve driven" card now moves the valve** instead of holding it: `ab_render`
  gained `--valve-drive-sweep <percent>`, which ramps 0 → the value → 0 across the kept
  excerpt (triangular, measured at each block's centre, so the first and last block are
  exactly zero). The card is Compression at 0 with the valve opening to 50 % at the
  middle of the 45 s. Verified against a held-0 % render: the difference starts at
  −45.7 dB, reaches −12.4 dB at 21–24 s, and returns to −60.4 dB at 42–45 s — a clean
  arrival and departure. The report now carries `valve_drive_peak`.
- **The card facts are measured, and no longer over-claim.** A limiter holds peaks rather
  than removing crest, so at the same ceiling the Limit master card comes out −0.8 dB:
  the fact now reads "level at the same peak" when the number does not support "louder".
  The swept card prints the gesture and the dynamic-range change instead of a reduction
  figure that would average to nothing.
- Current numbers: drum glue 5.7 dB avg / +4.8 dB louder / DR −3.9; drum limit 4.5 /
  +3.5 / −4.0; master glue 7.8 / +1.4 / −10.7; master limit 5.0 / −0.8 / −8.4; valve
  sweep 0 / −0.1 / −5.1 (average / louder / DR). Both master cards still show the right
  2 s profile: quiet **+3.9 / +2.1 dB**, loud **−0.5 / −0.3 dB**.

### The Hear it page, rebuilt so the switch is obvious (2026-11-24)

- **Five cards, two sources.** The 140 bpm drum loop twice (glue and limit) and the set
  twice as a master (glue at 13:56, limit at 5:57) plus the same passage with the
  compressor out and the valve driven. The set excerpts are 45 s, the loop 30 s.
- **The Output control is a real gain on this page.** The renderer used to normalise the
  compressed take back to the bypass's RMS, which divides out the makeup exactly; then
  its peak mode normalised both takes to the ceiling, which divides out the makeup again
  — measured: Output +10 and +12 dB rendered **identically**. `ab_render` now takes
  `--level-match makeup`: the bypass goes to the ceiling, the compressed take keeps the
  level the unit produced and is only pulled down if it would clip. Raising Output is
  audible, as it is on the hardware.
- **`render_audio.py` was dropping two settings.** It never passed `output_db` at all
  (the renderer accepted `--output-db` and every card's value did nothing) and had no
  Valve Drive flag. Both are passed now, and `ab_render` gained `--valve-drive`.
- **A per-card ceiling.** MP3 encoding overshoots, and a heavily driven valve puts enough
  energy above 10 kHz that the decoded file landed at +0.5 dBFS from a WAV cut at −1. The
  valve card is rendered at −2.5 dBFS; every encoded file now peaks below −0.8 dBFS.
- **Measured, not asserted.** Average reduction 5.7 / 4.5 / 5.9 / 3.5 / 0.0 dB; louder at
  the same peak +4.8 / +3.5 / +4.0 / +2.6 / +5.0 dB; short-term dynamic range −3.9 / −4.0
  / −12.0 / −9.1 / −8.5 dB. On both master cards the 2 s profile moves the right way:
  quiet bars **+4.5 / +2.3 dB**, loud bars −0.7 / −0.4 dB, correlation −0.99. The A/B is
  not a volume trick and the two files are not the same file: RMS-matched residual −3.5 to
  −7 dB, correlation 0.77–0.90.
- The page no longer claims both takes are equally loud; it says both are finished at a
  common ceiling with the makeup included, and prints how much louder each one is. The
  settings grid now shows Output and Valve Drive, five columns wide.
- **Leftover files.** The mount refuses deletes, so `website/assets/audio/` and `dist`
  still carry the old `passage-*.mp3` and `rough-test-*.mp3`. Nothing references them;
  they can be deleted from Windows.

### Nothing compressed in Cubase: the plug-in was reading values the host never applied (2026-11-24)

- **The symptom.** On a stereo track in Cubase, with music playing and Compression at
  maximum, the valve lit but both gain-reduction needles stayed on **0.0**, nothing was
  compressed, and the Compression knob read 0 % again the next time the window was
  opened. The standalone app was fine.
- **The cause was nih-plug's VST3 GUI write path, and this product was relying on
  something it does not promise.** `raw_set_parameter_normalized` forwards an edit to
  the host with `performEdit`, but it writes the value into the plug-in's own parameter
  object **only when the host is not processing audio**:
  `if !self.inner.is_processing.load(..) { set_normalized_value_by_hash(..) }`. While
  audio is running it leaves the parameter alone and expects the host to send the edit
  back through the process call's parameter queue. Cubase does not do that for an edit
  made in the plug-in's own window, so the parameters were never updated: the DSP read
  the defaults — 0 % compression — and the panel, which is painted from the same
  parameters, drew the knob back at 0 %.
- **The fix is a mirror of the panel's values that the audio thread reads.**
  `core/src/mirror.rs` (`PanelMirror`) owns a `Store` — atomics, the same one the
  standalone app already uses — and the page's writes go there **first**, then to the
  host exactly as before, so automation lanes and the host's model still follow. The
  host is not ignored: each block compares its snapshot with the one it reported last
  time and adopts any value it moved, which carries automation, a preset and a restored
  session. `Editor::param_values_changed` (the host's "a preset was loaded" signal, not
  sent while dragging) adopts the whole set, because a patch may leave a control on a
  number the host already had.
- **The editor is drawn from the mirror too**, so the plate and the audio can no longer
  disagree; `ready` and a saved patch carry the values the DSP is running on.
- **The new tests fail on the old code.** `the_audio_path_reads_the_page_and_not_the_stale_host`
  asserts on `VariableMu::block_params` — the object the host really drives — that a page
  write is what the block runs on while `params.threshold.value()` still reads 0. A fake
  `GuiContext` that behaves like Cubase (accepts `performEdit`, applies nothing) covers
  the whole panel → DSP path in `plugin/src/host.rs`. Verified by restoring the old line
  and watching the test fail.

### The Our Apps menu had no button, and the title takes two lines (2026-11-23)

- **The Our Apps menu had no button to open it.** The header carried the menu's rows but
  not the button that opens them, so there was nothing to click and the list could not be
  shown at all, on any of the eight pages. The button and its frame are back on all of them.
- **The menu's rows are styled again.** The rows are drawn by the shared menu component
  every Nikkoid site loads, and it had begun using different names for its three row types
  than this site's stylesheet expected. Both spellings are covered now, each app's type
  sits at the right of its row, and a bordered aside in the page's prose can no longer
  draw a brass stripe inside a menu row.
- **The name is set on two lines**, "Variable MU" over "Compressor": the same words at half
  the width, which is the room the Our Apps trigger needs in the bar.
- A fallback link to the Nikkoid Network sits inside the menu, in case the shared menu
  cannot be loaded; it is replaced the moment the menu arrives.

### The meters that never moved, and the valve lit before the Input (2026-11-23)

- **A page the engine thinks is hidden gets no animation frames.** The needles and the
  valve were both driven from `requestAnimationFrame`, and the meter poll was gated on
  `!document.hidden` as well. In a host's editor a webview can be left with its visibility
  flag off — a child view created inside the host's window — and then the browser grants no
  animation frames at all and throttles timers to about one a minute: both needles sit at
  rest and the valve stays dark for as long as the window is open, while every knob, which
  works off pointer events, keeps responding. The editor now marks the webview visible
  after it is built, and the panel's clock is a plain 30 Hz interval that no longer asks
  whether the page is visible or waits for an animation frame.
- **One malformed meter can no longer stop the clock.** The needle reads
  `reduction[channel]` on every tick, so a reading without it threw inside the loop and
  ended it for the session. Readings are validated now, and a bad one is dropped with the
  last good one left on the dials.
- **The valve is lit after the Input control, not before it.** The meter's `input_rms` is
  the level *at the valve*, so it is now measured with the Input gain applied — measured
  0.100 at 0 dB, 0.1995 at +6 dB, 0.0501 at −6 dB — instead of the raw input, which made
  the one knob that drives the valve change nothing the glass showed.
- The editor writes one line to `editor.log` at boot recording the page's
  `visibilityState`, so a report of dead meters can be diagnosed from the customer's
  machine rather than guessed at.

### The knobs that would not stay put — in a host only (2026-11-23)

- **Every knob snapped back to its default when the mouse was released.** The plate paints
  the value the host echoes back, and the echo was a *read-back of the parameter* taken in
  the same call that made the write. Inside a host that value is not there yet: VST3 hands
  the edit to the host and the parameter only moves when the host passes the new value back
  in a later process block, and CLAP queues the edit as an output event applied at the end
  of a block. Every echo therefore said "the default", and on release the plate painted it.
  The standalone app writes into its own store synchronously, which is why the same panel
  always held its values there.
- **The echo is now the value the host actually stored**, rounded to the parameter's own
  range and step, so what the plate shows is what the compressor is running. Nothing reads a
  parameter back in the same call that wrote it.
- **The host's own changes now reach the plate.** A value applied a block late, a loaded
  preset and automation all arrive as the same echo, and the page still skips any control
  the pointer is holding, so a drag is never fought.

### The valve is lit by the signal, and only by the signal (2026-11-23)

- **No sound, no light.** This is the owner's rule for the product, and it overrides an
  earlier idea: the window was given an idle pulse of its own, which is right for a
  photograph on a website and wrong for an instrument. A compressor with nothing going
  through it must not look like it is working. The valve is now lit by the input and by
  nothing else — silence is exactly zero, and the light rises in step with the signal.
- **Proportional to the input, with no curve.** The first version mapped decibels onto
  the glow, which squashed loud and quiet into the same brightness. The level is now
  linear in the input RMS (with a gain so a real mix fills the range), smoothed by a
  twelfth of a second so a transient is a flash rather than a strobe. A quarter-scale
  input is about half lit; a loud passage is full; between songs it is dark.
- **Three layers, one variable.** The filament's hot spots, a broad wash through the
  glass, and the amber halo the valve casts on the plate around the window all take
  their opacity from one `--level` written on the slot, so the light inside the valve
  and the light it throws can never disagree. The halo is what carries the effect at
  the size the plate is really seen, in a host's editor at 70 %.
- **The plate opens dark.** The dark finish — the emblem's navy, copper and gold, with
  the meters backlit — is what ships by default; a player who chooses the bright plate
  keeps it, and the choice is still remembered.
- **The site's hero keeps its breathing valve**, because that one is a photograph
  standing in for music before the player starts. The live panel embedded beside it
  drives the same signal-lit valve from the page's own demo phrase.

- **The site now advertises only the version it can deliver.** `buildwin.ps1` bumps the
  version before it builds, so between the bump and the package landing in
  `dist/downloads` the tree is ahead of the site. `version.js` was written from the tree,
  which made every installed copy announce an update, open the download block, and find
  the previous package. The advertised version — `version.js`, the download heading and
  the structured data — is now the newest package actually present.

### The knob that let go — and the valve that does the distorting (2026-11-23)

- **A knob no longer springs back when the mouse is released.** The plate paints the
  value the host echoes back; an echo is a block behind the hand, and painting one
  mid-drag made the knob fight the pointer, so on release it sat where no one had put
  it. While a control is held it is now the source of truth, the echo is taken the
  moment the pointer lifts, and the value is written once more after the gesture ends.
  A lost pointer capture — a host taking the mouse — ends the drag instead of leaving
  it running, and a double-click resets only when the pointer never moved.
- **No browser menu, anywhere.** A right-click on the plate opens the top bar's own
  doors — Patches, Registration, Info and the finish — and nothing else; the browser's
  menu, with Back, Reload and Save as on it, never appears, in a dialog or out of one.
  F5 and Ctrl+R do not reload the editor either. In a text field the right-click
  offers Cut, Copy, Paste and Select all instead, because the licence key is pasted
  into one.
- **The patch browser.** Twenty factory patches and the player's own, saved under the
  per-user folder both shells share. Selecting a name previews it — written to the
  host, so it can be heard in place — and Apply keeps it while Cancel restores every
  control to the state the panel had when the sheet opened. A patch stores the finish
  it was made in.
- **The pilot lamp is the Power parameter.** One state, one path: the lamp asks the
  host to switch the unit, and the echo paints it. It no longer has a life of its own.
- **Valve Drive.** A new control on the gain cell itself, 0–100 %: it pushes the
  valve's curve harder and takes the pair off balance, so what it adds is the valve's
  own distortion. Measured at −18 dBFS: 0.06 % THD clean, 3.4 % at 100 %. The five
  valves distort differently (6.5 / 7.3 / 10.6 / 7.5 / 14.4 % at 85 % drive, the
  even/odd balance running from −21.8 to −4.1 dB), the two channels sit on opposite
  sides of balance and drift independently (−79 dB L−R apart clean, −32 dB driven),
  and the operating point wanders over seconds the way a supply does. At 0 % the
  engine is bit-identical to the measured one.
- **The valve, in the middle of the plate.** The five photographs behind a lit window,
  cross-faded by the Tube control, glowing with the input level — dark when the unit
  is off, because a filament with no current is a dark wire.
- The cursor no longer changes shape over a knob: the plate keeps its ordinary arrow,
  and only the value field shows a text cursor once it is opened.

### The compressor now compresses (2026-11-23)

The A/B page was reported as "identical to bypass". It was, and the cause was a theorem, not
a setting.

- **A detector that hears only the output cannot exceed about 2:1.** At equilibrium
  `x = (in − T) − GR(x)`, and because `GR` saturates with `x`, the closed-loop ratio is
  `1/(2 − 1/R)` — 1.95:1 for any `R`. That is why the rebuilt engine removed 4 dB of range
  from 18 dB of programme: a 20:1 law on paper, a 1.3:1 compressor in the room. The
  earlier `fb_mix` that blended input level into the detector was removed as "a
  workaround". It was not; it was the thing that escapes the theorem. It is back, as a
  blend of the smoothed output envelope (which supplies the timing) and the input tap
  (which supplies the operating point), with **separate side-chain filters** for the two
  taps so one filter never carries two signals.
- **The soft onset was ten decibels wide.** Spreading half a decibel of reduction over
  ten decibels of level meant six decibels of input bought nothing. The onset is now one
  decibel in Limit and two in Compress — a knee, not a mute.
- **The release stretch is bounded at 3×.** Unbounded, a 0.6 s recovery became eight
  seconds, longer than a phrase, so the gain never recovered between sections and the unit
  degenerated into a fixed attenuator.
- **The control now reaches depth.** Threshold sweep rescaled; at 60 % a master gets 8.4 dB
  of peak reduction and loses 4.7 dB of its dynamic range; at 40 % in Limit, 17.2 dB of
  peak reduction and 7.1 dB of range.
- **The tests that let this through are replaced.** They measured a steady sine, where a
  9:1 curve and a fixed gain are indistinguishable. `compression_removes_dynamic_range`
  now feeds a two-level programme with sixteen decibels of movement and requires the unit
  to remove some of it, in both modes, with Limit firmer than Compress. `ab_render` reports
  the loud-to-quiet span as well as the gain reduction, so a render that does nothing is
  visible in its own numbers.
- **The page's A/B is loudness-matched and the guard trims both takes.** Matching peaks
  let the compressed take come out quieter than bypass (a vari-mu lets transients
  through), which reads as a volume change. Measured on the four cards: the loud-to-quiet
  span goes 10.0 → 7.9 dB (35 %), 18.4 → 13.8 dB (60 %) and 18.4 → 12.3 dB (40 % Limit).

### The curve, and the components behind it (2026-11-23)

Read against the reference unit's owner's manual, the engine was measuring its curve
wrong and colouring it too hard at the same time. Both are fixed, and the fixes are
assertions in `engine/tests/measurements.rs` rather than tuning notes.

- **The ratio schedule is the valve's, not a hand-drawn exponent.** The manual's figure
  (page 13) gives 1.5:1 at 2 dB of reduction, 2:1 at 6 dB, 9:1 at 10 dB and 20:1 maximum
  past 12 dB. The old law measured 3.1:1 at 6 dB and 13.8:1 at 10 dB and then collapsed
  into a brick wall. `engine/src/ratio.rs` now integrates the ratio schedule into a curve
  per valve and mode. Measured: 1.4:1 at 2 dB, 1.9:1 at 6 dB, 10.1:1 at 10 dB in Limit;
  2.4:1 at 10 dB in Compress.
- **The detector is a true feedback loop.** The old `fb_mix` blended input level into what
  the side-chain heard. That existed only because a linear gain law caps at 2:1 — it was a
  workaround, not a model. With the valve's own law the ratio climbs by itself, so the
  blend is gone and the loop is the one the manual describes ("the gain control chain is
  technically called a feedback circuit").
- **The chain is modelled stage by stage**: input transformer (band + low-band core
  saturation driven by Input), 12AX7 voltage amplifier, the variable-mu cell (bias
  dependent curvature plus the input-capacitance shelf that closes the top as it clamps),
  5687 push-pull output stage, output transformer (DC block, core saturation by output
  level, leakage roll-off), and the 12AL5 rectifier's forward drop in the detector.
- **The valve is subtle at nominal level and colours when driven.** The gain cell's drive
  gave it a ceiling at −5 dBFS, so it clipped rather than coloured: 8.6 % THD at
  0 dBFS and 19 % when driven. Now 0.055 % at −18 dBFS and 0.8 % at +12 dB drive — the
  manual's "under 0.1 % at 1 kHz" with its "gentle tube distortion from higher input
  gain", and the smoother, subtler valve the demo needed.
- **The two channels are not identical.** Each side draws fixed component tolerances from
  a seeded hash of the channel and the valve: gain-cell drive, top-octave loss, rectifier
  drop, attack and release, and a trace of even-order residue. Linked, the meters read
  alike and the image holds; the colour differs side to side, as two valves do. Seeded, so
  renders and tests are reproducible.
- **Two faults fixed.** The 100 Hz side-chain high-pass ran one filter state across two
  different signals in the same sample (input tap and output tap); with true feedback only
  the output tap remains. And the input meter no longer allocates two `Vec`s per block on
  the audio thread — the RMS is measured before the loop.
- **Attack matches the panel.** The plugin's host parameter still clamped at 25 ms while
  the panel offered 5 ms, so the fast half of the knob did nothing in the plugin. Both are
  5–70 ms now.
- **The side-chain filter and the top end are tested**: switching HP SC in lifts 45 Hz
  limiting by more than 3 dB relative to 1 kHz, and compressing takes a 15 kHz probe
  3.8 dB below its resting tilt against a carrier, because the cell's capacitance closes
  the top.

### Panel (2026-11-23)

- **The info sheet**: an *i* beside the registration legend, or F4, opens the maker's
  sheet — the icon, the version, Nikkoid and the maker's name, and Telegram, X and
  Discord. Register and Buy are on it.
- **Typing a value**: double-click a knob's readout and type the number; Enter keeps it,
  Escape puts the old value back. Double-clicking the dial still returns the knob to its
  default.
- **A right-click menu** on the panel, with Registration, Info and Buy and nothing else.
- **The site's live panel plays itself.** A panel with no host runs a phrase of its own —
  accents with a breath between them, a fast attack and a slow release — so the needles
  move on the page instead of resting at zero; under reduced motion it holds a single
  reading. Pointing at the instrument turns it over to its other finish, and leaving
  turns it back.
- **The plate wears the page's finish.** The site tells the embedded panel which theme it
  is in, on load and on every switch, so a dark page shows the dark instrument with its
  backlit meters and a bright page shows the bright one.

### Hear it — the A/B page (2026-11-23)

- **Four passages, four settings.** The page plays 40-second excerpts of one 54-minute
  set — the opening, its brightest stretch, its bass-heaviest and its loudest — each
  through a **different corner of the unit**: the valve alone at zero reduction, 60 %
  Compression at 15 ms attack, 60 % at the 5 ms attack with the 6K7, and Limit at 30 %.
  Measured peak reduction: **0, 7.7, 8.8 and 8.1 dB**. Every card prints all eight
  settings, the peak and the average reduction, the change in dynamic range, and where
  in the set the excerpt comes from.
- **The A/B is matched for loudness, not peak, and the guard trims both takes.** Matching
  peaks made the compressed take come out about a decibel *quieter* — on an already
  mastered mix a vari-mu reduces the body more than the transients — so the switch read
  as a small volume change, which is exactly how a demonstration of a compressor can look
  like it does nothing. Both takes now sit at the same RMS within 0.01 dB, and if the
  loudness-matched take would overshoot, **both** are trimmed rather than only the
  compressed one. What the switch changes is density, which is the thing being shown.
- **The Compression knob's sweep was recalibrated against programme.** It now runs from
  just above full scale to about −42 dBFS, and 60 % produces about 9 dB of reduction.
  The first attempt after the rebuild put the threshold 25 dB below the music, so the
  unit applied a nearly *constant* gain — a volume trim the level match then cancelled,
  and the page sounded identical. Threshold inside programme level is what makes the gain
  move with the music. This is the second time that trap has been hit; it is now written
  down in the engine notes.
- **The "louder at the same peak" figure is gone.** It read +3.4 dB on the old renders
  because the gain cell was crushing peaks far more than the body. A clean unit on a
  master that already peaks at −1 dBFS has almost no headroom to win back, so the card
  prints the peak and the average reduction instead.
- **Calibrated, not guessed.** The Compression knob is a threshold sweep from above full
  scale to about −34 dBFS, so the values were measured on this material: a loud master
  needs very little. The first attempt used 45 % and produced 12 dB of reduction on a
  passage that should have had four — the fix was to measure the reduction and choose
  backwards from it.
- **A warm start.** An excerpt cut straight from a cold engine begins with no gain
  reduction, and the makeup then lifts that first transient 14 dB above everything after
  it. Each render now decodes a second *before* the cut and drops it after processing, so
  the excerpt starts on a settled engine — and both takes lose the same frames.
- **A "Hear it" page**, in the manner of NikVerb's: full mixes, each played twice —
  bypassed and compressed — with a switch between the takes. It is not a demo of a
  preset and not one instrument: a mastering compressor is judged on finished mixes,
  where the bass, the drums and the voice are already competing for the same headroom,
  so that is what the page asks for.
- **The renders are the product's own DSP.** `engine/examples/ab_render.rs` builds the
  same `Engine` and `Params` the plug-in builds and runs a file through them offline:
  once with the power switch off (the engine's true-bypass path) and once engaged. No
  model of the compressor, and no hand-tuned imitation.
- **The two takes are the same length, sample for sample**, and the player keeps them on
  one clock, so the switch can be pressed *while it plays*: the audible take is swapped by
  muting, not by seeking, so there is no gap and no re-buffer to tip the ear off.
- **Both takes at the same peak level**, so the switch compares the sound rather than the
  volume; each card prints both RMS figures. (The first version matched the two by RMS
  instead, which by construction makes them equally loud — and demonstrated nothing.)
- **What the measurements showed on the supplied source.** It is a finished master:
  0.00 dBFS peak, −10.2 dB RMS, 10.2 dB of crest. Across 120 combinations of mode, valve,
  compression, attack and recovery, **no setting made the compressed take louder at the
  same peak** — the best was 0.7 dB quieter, because the unit's attack (25 ms at its
  fastest) lets the transients that set the ceiling through while it holds the body down.
  The engine itself is correct: a 24 dB level step compresses to 18 dB, and the static
  curve measures 1.58:1. Loudness gain needs material with headroom; a master at full
  scale has none.
- **Settings are printed, not hidden.** Every card shows the mode, drive, attack,
  recovery, valve, link and side-chain filter the take was made with, so a customer can
  reach the same numbers on their own copy.
- **A blind test** on each card: the two buttons become A and B in a shuffled order and
  say nothing about which is which until Reveal.
- `scripts/render_audio.py` is the pipeline: it decodes whatever the mixes are with
  ffmpeg, calls the renderer, draws a peak table for the page's waveform, encodes the mp3
  pair and writes `index.json` that the build reads. Until the mixes are supplied the page
  says so plainly instead of showing an empty player.

### The valve is driven now — engine voicing (2026-11-23)

- **The unit sounded like a wire, and the measurement proved it.** With the valve and
  transformer in circuit but no gain reduction, harmonic distortion measured **0.0009 %**
  at nominal level — inaudible, by design: the engine had been built to a "THD under
  0.1 %" specification and met it. That is why switching the compressor on changed almost
  nothing, which a customer with a Manley noticed at once.
- **Drive raised 34×** (per valve model), so the curve actually bends: **0.9 % THD at
  −18 dBFS**, **5 % when the input is driven 8 dB harder**. The transformer now saturates
  audibly on bass peaks (drive 3.2 → 4.6). `PORTING.md` had flagged exactly this defect —
  "0.003 % at −18 dBFS… two orders of magnitude to explore".
- **The gain computer no longer pins.** Its threshold swept −6 to −40 dBFS, far below any
  music, so at every useful setting the material sat 15–25 dB over threshold and the
  curve saturated: a *constant* 11 dB cut that the makeup then cancelled exactly. The
  range became **−1 to −26 dBFS**, which put the threshold inside programme level. (The
  rebuilt gain law above sweeps from above full scale to about −34 dBFS.)
- **The attack control reaches 5 ms.** At its old 25 ms floor the transient that sets a
  master's peak always passed at full level, so the unit could never gain loudness
  (measured: 120 settings, none louder than bypass).
- **Result, measured on the supplied set:** the compressed take is now **3.3–3.5 dB
  louder at the same peak** with four to eight decibels of dynamic range removed, and the
  valve alone — no compression — is worth 3.4 dB.
- **Measured, not asserted.** The distortion is now checked as a *band* — over 0.5 %, under
  12 %, and more when driven — instead of a ceiling, because the ceiling is what kept the
  unit sounding like a wire.
- The site's five measured claims were updated to the new figures; the old ones are
  recorded here rather than quietly deleted.

### Site (2026-11-23)

- **No e-mail address is published.** It is gone from every page and from every message the
  shop can print; the contact form is the one way to reach the records. A bug has its own
  system: the
  [Nikkoid bug tracker](https://nikkoid.com/bugs/index.php), linked from the menu, the
  contact page, the manual, the FAQ, the terms and the footer, and offered as a button on
  the contact page. It issues a ticket number and keeps the status of the report.
- **"The compressor" left the menu bar** — the brand mark at the left is the way home, and
  the bar needs the width.
- **The page moves.** The hero's light breathes on a fourteen-second cycle, warm motes
  drift up out of the dark, a slow sheen crosses the plate, and the lit bezel of the dark
  instrument pulses gently with the same breath. All of it stops under
  `prefers-reduced-motion`.
- The dark theme is the default; the mark in the header shows a **moon** on the bright page
  and a **sun** on the dark one — the finish the press leads to, as on the instrument.
- The registration box gains a close button at its top right corner, and wears the
  product's emblem at the top.
- **Bright and dark.** The moon/sun mark at the top right of the plate switches the
  finish. Bright is the brushed aluminium the panel shipped with; dark is the emblem's
  own palette — near-black navy, copper and gold. **The layout is identical in both**:
  the same plate size, the same two meters, the same knobs in the same places, verified
  to a hundredth of a pixel. Only the finish changes. In dark, the two meters are lit
  like a vintage backlit VU — two bulbs inside the top edge, a warm amber band across
  the top of the face falling away toward the bottom, a dark aperture around the
  window — while the scale, the needle and the reading behave exactly as before, and
  the bright plate's meters are untouched. The choice is remembered on the machine.
  The site carries the same switch, with a light paper version of the same page.

### Identity (2026-11-23)

- **The emblem** — shield, gear, two valves, the MU monogram — becomes the application
  icon everywhere: the site's favicon set and touch icon, the Tauri/installer icon and
  its `.ico`, the panel's info and registration sheets, the buy page, and the README.
- The maker line is **Nikkoid**; the earlier placeholder name is gone from all copy.

### Shop, licence and site (2026-11-22)

- **$49, one licence, one person.** The buy page, the panel's reminder and the licence
  manager all price it from one figure; a crypto claim is checked against the manager's
  table before anything is issued.
- **Crypto checkout**: nine coins and networks, the live rate from CoinGecko, a QR for the
  transfer, and a claim checked against the licence records before a key is issued.
- **The reminder** appears every ten minutes in an unregistered copy and mutes the output
  while it is on screen; registering stops it. The registration box is behind the
  *Unregistered* legend at the top right of the panel.
- **The update notice** checks once per session whether a newer version has been published,
  and offers the download page when one has.
- **A contact page** with a form that is sent from the site itself, and a changelog page.
- The application icon is the artwork the site uses; the site carries the full social
  metatags and a 1200x630 preview picture.
- The panel opens at 1040x620 and scales the whole plate to fit any window, keeping its
  proportions.
- No AU is offered anywhere: the site, the README and the packages list VST3 and CLAP
  only.

## 0.1.0

- Stereo vari-mu compressor: VST3 and CLAP on Windows, macOS and Linux, and a standalone
  application on all three.
- Five valve models: 6386U, 6BA6, 6BC8, 6K7, 6SK7.
- Feedback detector with an explicit blend to the input, so the ratio climbs with drive
  and Limit mode reaches a limiter's firmness without a ratio control existing anywhere.
- Program-dependent release: deeper and longer compression recovers more slowly.
- Push-pull valve curve, odd-harmonic dominant, anti-aliased with first-order ADAA.
- Link, a 100 Hz side-chain high-pass, and a true-bypass power switch.
- Two gain-reduction meters, one per channel.
- The plug-in editor and the standalone application draw the same panel, so a control
  that works in one works in the other.
