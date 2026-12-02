<p align="center">
  <img src="docs/assets/logo.png" alt="Variable MU Compressor — the MU emblem: a shield of copper and gold around two valves and a gear" width="560">
</p>

# Variable MU Compressor

A stereo vari-mu compressor for Windows, macOS and Linux — VST3, CLAP and a standalone
application. Five valve models, two gain-reduction meters, and no ratio control, because
the hardware has none.

**[variablemu.nikkoid.com](https://variablemu.nikkoid.com)** — download, buy and manual.
The repository is private: this README is for the machine that builds it, not for
customers.

---

## What a vari-mu is, and what this one does

Every other compressor topology puts a gain-control element in the path — a FET, a VCA, a
photoresistor, a diode bridge — and then amplifies around it. A vari-mu skips the
middleman: the tube that amplifies the signal is the tube that reduces it. A remote-cutoff
valve's gain falls smoothly as its grid bias goes more negative, so the side-chain
re-biases the valve rather than driving a separate cell. It never switches or clamps. It
just amplifies a little less.

That has two consequences a player can hear.

**The detector listens to the output.** The side-chain reads the signal *after* the gain
stage, so the reduction feeds back into its own detector. The loop is self-limiting: it
converges instead of overshooting, and it leaves traces that depend on what the material
has been doing. That is the "glue" people describe, and it is a property of the topology
rather than of a preset.

**The ratio is not a control.** It is what the valve's curve does at the current bias, and
it climbs as the signal pushes the valve further down that curve. Compress starts near
1.5:1 with a wide, soft knee. Limit is sharper and firmer. Adding a ratio knob would make
this a different instrument.

## Formats

| Platform | VST3 | CLAP | Standalone |
|---|:-:|:-:|:-:|
| Windows (x64) | scripted | scripted | scripted |
| macOS | scripted | scripted | scripted |
| Linux (x64) | built | built | scripted |

"Built" means the bundle has been produced from this tree and the engine behind it tested;
"scripted" means the build script is written and has not been run on that platform yet. See
**Status** below for exactly what has been verified, and where.

**There is no AU**, and the site says so: no Audio Unit has been built or validated. An
AU would have to wrap the CLAP with `clap-wrapper` and pass `auval`; until that is done and
shipped, it is not a format this product offers.

## Download and install

Each release publishes one package per platform, holding that platform's plug-in
bundles, the standalone application, a README and the manual.

**Windows.** Run `VariableMUCompressor-<version>-setup.exe`. It installs the VST3 into
`C:\Program Files\Common Files\VST3\Variable MU Compressor\`, the CLAP into
`C:\Program Files\Common Files\CLAP\`, and the standalone into
`C:\Program Files\Variable MU Compressor\`. To install by hand, copy the bundles from the
zip to those same two folders.

**macOS.** Open the `.dmg` or `.pkg`. By hand: the `.vst3` goes to
`~/Library/Audio/Plug-Ins/VST3/` and the `.clap` to `~/Library/Audio/Plug-Ins/CLAP/`.

**Linux.** Unpack the `.tar.gz`, or install the `.deb` or `.rpm`, or run the AppImage. By
hand: `~/.vst3/` and `~/.clap/`.

Nothing is code-signed or notarised. Windows may show SmartScreen and macOS may refuse a
package on first open; both are expected, and the README inside the package explains the
two clicks that get past them.

**This is a stereo compressor.** Both channels always pass through it — the Link switch
only means anything with two channels to link, and the two meters read the two sides. Put
it on a stereo track or a bus; every host upmixes a mono track for you.

## The controls

| Control | Range | What it does |
|---|---|---|
| Input | −12 … +12 dB | Drive into the input transformer. The way to more reduction: the valve is pushed harder, not turned down further. |
| Compression | 0 … 100 % | The threshold sweep. At 0 % the gain computer cannot engage, so the unit is a colour stage only. |
| Attack | 25 … 70 ms | Slow enough to let a transient through, which is most of what "weight" means. |
| Recovery | 0.2 · 0.4 · 0.6 · 4 · 8 s | The slow settings are the least audible. The time you actually get is longer when the unit has been compressing hard for a while — that is the program-dependent release. |
| Output | −12 … +24 dB | The T-pad after the output transformer. Match it to bypass and compare, so you judge the compression and not the level. |
| Tube | 5 models | 6386U, 6BA6, 6BC8, 6K7, 6SK7. Changes the curve, the knee, the timing and the character; resets nothing else. |
| Mode | Compress / Limit | Soft and wide, or sharper and firmer. |
| Link | Separate … Linked | Shares one control voltage between the channels, so the centre stays put. |
| HP SC | Off / On | High-passes the **detector** at 100 Hz. The audio path is untouched; the bass simply stops moving the gain. |
| Power | On / Off | Off is a true bypass — the audio passes through unchanged. |

## A starting point on a mix bus

Recovery at 0.6 s or slower, Mode on Compress, Link on, and raise Input until the loudest
chorus shows one to three dB on the meters. Then match Output to bypass and listen again.
If it needs more than three or four dB to do what you want, the mix is probably the thing
to look at first.

## Where "weight" comes from

The valve models are not EQ presets and they are not curves drawn to taste. Each one is a
set of numbers describing a *different remote-cutoff valve*, and the same gain law is
integrated from them. Three things follow, and the test suite asserts them so a change to
the models cannot quietly take them away.

**It compresses, and the ratio is what the valve does.** The reference unit's manual prints
its curve (page 13): about 1.5:1 at 2 dB of reduction, 2:1 at 6 dB, 9:1 at 10 dB, 20:1 max
past 12 dB in Limit, and a knee that softens the harder it is driven. The engine integrates
that law per valve and per mode, and the detector hears a blend of the output and the input
— a loop that hears only the output is mathematically unable to exceed about 2:1 (see the
changelog). Measured on a mastered mix: **60 % Compress gives 8.4 dB of peak reduction and
removes 4.7 dB of the mix's dynamic range; 40 % Limit gives 17.2 dB of peak reduction and
removes 7.1 dB.** The A/B page prints both figures for every take.

**Odd harmonics dominate.** A 6386 sits in a balanced push-pull stage into a transformer,
which cancels even-order distortion by construction: on the 6386U the third harmonic sits
about **22 dB above the second**. Total distortion is **0.055 % at −18 dBFS** — a mastering
unit is clean at nominal level, and the manual's own specification is under 0.1 % at
1 kHz — rising to **0.8 % when the input is driven 12 dB harder**. That is the "gentle
tube distortion from higher input gain" the manual describes, and it is what the Input
control is for.

**Release depends on history.** Deeper and longer compression recovers more slowly,
because the control capacitor discharges through a valve whose resistance rises with bias.
A shallow burst recovers in about 1.35 s; a deeper one takes longer, from the same 0.6 s
setting.

**Valve Drive is the control for hearing the valve distort.** It acts on the gain cell and
nothing else: the curve is driven harder and the pair is taken off balance, so the added
harmonics are the valve's own rather than a fuzz box in parallel. At 0 % it is exactly the
engine the measurements above describe — 0.054 % at −18 dBFS at any Compression setting;
at 100 % that becomes 3.4 %, and 22.6 % on a −6 dBFS tone. Each valve's figure is its own,
and the ratio of even to odd order runs from −22 dB on the 6BA6 to −4 dB on the 6SK7: the
six positions are six valves, not six amounts of one.

**The two channels are two valves.** The left and right sit on opposite sides of balance,
and each has its own slow drift of operating point (`engine/src/drift.rs`) — a random
target every second or two, slewed over 180 ms, seeded from the channel and the model so a
render is still reproducible. That is why the sides do not distort in step: measured on the
same signal into both, the channels are 79 dB apart with the drive at zero and 32 dB apart
at full drive. It also moves the level by a few thousandths of a decibel over seconds,
which is what a supply does and what a static model does not.

### The components, not just the curve

The chain is modelled stage by stage, because each element colours the signal in a way the
others do not:

| Stage | What it does |
|---|---|
| input transformer | 20 Hz–25 kHz band; its core saturates on low-frequency peaks, driven by the **Input** control |
| 12AX7 first stage | the voltage amplifier: a trace of even order, level-dependent |
| 5670 gain cell | the compression, and the colour: its conductance falls toward cutoff and its input capacitance closes the top octave as it clamps |
| 5687 output stage | push-pull, so it cancels even order — except the residue an unbalanced pair leaves |
| output transformer | DC block, band, leakage roll-off, and a core that saturates with **output** level |
| 12AL5 rectifier | the detector is a valve diode: a forward drop, so small signals do not move it |

And no two channels of a real unit are the same instrument. Each side draws small, fixed
tolerances from a seeded hash of the channel and the valve — a per cent or two of gain-cell
drive, a few per cent of top-octave loss, a fraction of a decibel of threshold, and a trace
of even-order residue that differs side to side. Linked, the two meters read alike and the
centre stays put; unlinked, the two sides are audibly two valves. Because the seed is
fixed, a render is reproducible, and so is a test.

## The panel

Brushed aluminium, two gain-reduction meters one per channel, a bank of three rows of
controls around a **lit valve window** in the middle, and a rail of switches. The layout
follows the instrument archetype — a stereo limiter-compressor has looked like this since
the Fairchild — with our own name on the plate. The window shows the valve the engine is
running (five photographs, cross-faded by the Tube control) and glows with the level **at
the valve** — the input after the Input control, so turning Input up visibly drives it —
and with Power off the filament goes out.

**Two finishes.** *Dark* is what the instrument opens in: the emblem's own palette —
near-black navy, copper and gold, with the meters backlit from a bulb behind the top of
each scale. *Bright* is the plate in daylight: brushed aluminium, ink cut into it, ivory
meters. The moon/sun mark at the top right of the plate switches between them, and the
choice is remembered on the machine.

The panel is one TypeScript page. The plug-in's editor and the standalone app draw the
same bytes, so a control that works in one works in the other.

**Gestures.** Drag a knob, or the mouse wheel, to turn it; Shift for a finer step.
Double-click a knob's value to type one. Double-click the dial to return it to default. The
pointer stays an arrow over the plate and becomes a text cursor only in a value being typed.
A right-click offers the top bar's own doors — Patches, Registration, Info and the finish —
and a text field gets Cut/Copy/Paste/Select all; the web engine's context menu and browser
accelerators are disabled, so nothing in the instrument says "web page". F4 opens the info
sheet.

**A held control is the source of truth.** The plate paints the value the host echoes back,
but not while the pointer is on a knob: an echo is a block behind the hand, and painting it
mid-drag made knobs spring back on release in some hosts. The echo is taken the moment the
pointer lifts, and the value is written once more after the gesture. Do not reintroduce
echo painting during a drag.

**The echo is the write, never a read-back.** A host applies an edit a block after the
editor makes it — VST3 forwards it and the value returns in the next process block, CLAP
queues it as an output event — so reading the parameter in the same call answers with the
value from *before* the write, and the plate would paint the knob back to its default the
instant it was released. That is what made the plug-in's knobs unusable while the app, which
writes its own store synchronously, was fine. The shell now reports the value it wrote,
clamped and snapped by the parameter's own range and step, and the plug-in also sends the
whole state on `Editor::param_value_changed` / `param_values_changed` (GUI thread only), so
a host value applied later, a loaded preset or automation arrives as the same echo.

**Patches.** `core/src/presets.rs` holds twenty factory patches; the player's own are one
JSON file under `%LOCALAPPDATA%\VariableMU\presets\` (or `~/.local/share/...`), shared by
the plug-in and the app. Selecting a name writes every parameter through the bridge so it
can be heard; Apply keeps it, Cancel writes back the state from before the sheet opened. A
patch carries the finish it was made in and never touches the power switch.

## Status

The engine, the core and the plug-in shell build and are tested here: **85 tests** cover the
DSP, the measurements above, the per-valve and per-channel distortion, the patch store, the
parameter mapping and the page protocol, and the VST3 and CLAP bundles build from this
tree. The Windows build, installer and packaging have been run end to end from
`buildwin.ps1`; the macOS and Linux scripts build the plug-ins but have not shipped.

What is not done: Audio Units (it needs macOS, `clap-wrapper` and `auval`), the macOS
editor (written for WKWebView, never built or run on a Mac), and the Tauri standalone
(its audio thread and bridge compile-check on Windows; it has not been run here).
`docs/PORTING.md` lists what is left, in the order it should be done.

## Build from source

You need Rust, Node.js and the platform's C++ toolchain (the MSVC Build Tools on Windows).

```sh
cd ui && npm ci && npm run build && cd ..   # the panel: TypeScript -> plugin/src/ui.html
cargo test --release                        # 85 tests
cargo build --release
cargo nih-plug bundle variablemu-plugin --release
```

`cargo-nih-plug` is not on crates.io; install it from the pinned revision:

```sh
cargo install cargo-nih-plug \
  --git https://github.com/robbert-vdh/nih-plug.git \
  --rev de421011f41a6d10fc8c7a6084e4f4dee0143683
```

The Windows release, the two remote legs and the site:

```powershell
.\buildwin.ps1     # bump, test, bundle, app, installer, stage into binaries\, install locally
.\commit.ps1       # commit and push; it never bumps
.\buildmac.ps1     # builds on GitHub Actions, refuses unless GitHub has this exact version
.\buildunix.ps1
.\buildweb.ps1     # last: the only script that uploads
```

`buildweb.ps1` publishes **[variablemu.nikkoid.com](https://variablemu.nikkoid.com)**. It
runs `website/build.py`, copies any platform download into `website/dist/downloads`, and
uploads `website/dist` over FTP to `/http/variablemu.nikkoid.com/` — only the files the
server does not already have. `-NoUpload` builds the site into `website/dist` and stops,
for a look before it goes out.

`buildweb.ps1` refuses to upload unless `ftp-config.ps1`'s `$FtpBasePath` is exactly
`/http/variablemu.nikkoid.com`: that file is copied by hand from product to product, and a
leftover copy would overlay another shop's site.

The shop's secrets are **not** in `dist\`. `website/php/claim-config.sample.php` documents
the one file (`claim-config.php`, holding the UID secret and the SMTP password) that lives
beside the web root, outside it, on the server.

The hero of every page is the panel itself: `website/assets/panel-*.jpg|webp` is a
photograph of the running application at 1040×620 and at 1560 px, and `build.py` copies
the four files into `dist/assets/`. Replace them when the faceplate changes, or the site
sells a panel that no longer exists. The header's Our Apps menu still comes from
`nikkoid.com/apps.js`; if that file is missing the menu is not drawn at all, rather than
leaving an empty button in the corner.

The credentials live in `ftp-config.ps1` (git-ignored; `ftp-config.example.ps1` shows the
shape). Opening the site needs nothing built: with an empty `binaries\`, the download block
says no build is published yet, which is the honest thing for it to say.

## Layout

```
Cargo.toml          the workspace: engine, core, plugin, src-tauri
engine/             the DSP, and nothing else: loop, detector, gain computer, release
core/               the parameters, the meter and the page protocol, shared by the shells
plugin/             the nih-plug shell: process loop, host parameters, editor
ui/                 the TypeScript panel, drawn by the plug-in and by the app
ui/src/assets/      the two photographs the panel wears: the plate, the knob
src-tauri/          the standalone application (Tauri 2 + cpal)
installer/          the NSIS installer
website/            the site generator: build.py writes dist/ (pages, style.css, site.js)
website/assets/     the faceplate photographs, the icon and the preview picture
website/php/        claim.php (crypto claims), contact.php, claim-lib.php — uploaded as dist/php/
scripts/            the shared build helpers, and check-ps1.py
binaries/           where the build stages its deliverables
docs/               the engine evaluation, the architecture plan, the porting notes
```

## Licence and registration

**$49, once, one person, closed source.** Not to be redistributed, resold or
reverse-engineered; the source is not published. Copyright &copy; 2026 Nicolas Choukroun.
All rights reserved. The <a href="https://variablemu.nikkoid.com/terms.html">terms on the
product's site</a> are the ones that apply.

A licence key is an Ed25519 signature over the customer's name, e-mail address, type and
seats, made by `license_manager/` with a private key that never leaves Nikkoid's machine.
The application carries only the public key (`core/src/license_pubkey.rs`), so it can
check a key and never make one. This product's pair is in place
(`keys/variablemu-private.key`); if the public key is ever the all-zero placeholder again,
every key is refused with a message that says the build has no key, rather than blaming
the customer — and the test `the_build_carries_a_real_key` fails before such a build ships.

An unregistered copy works in full. Every ten minutes `core/src/session.rs` lets the panel
show the reminder, and each shell ramps its output to silence while it is up — the plugin
in `process`, the app in its cpal callback — because the DSP itself never reads a global.
The reminder's "Buy a licence" opens the buy page, whose crypto claim (`website/php/
claim.php`) mints a UID the manager verifies before it issues anything. The panel also
checks `variablemu.nikkoid.com/version.js` once per session and offers the download
when a newer version is published.

Not affiliated with, endorsed by or sponsored by any manufacturer of hardware compressors
or valves. The valve names identify the character each model is inspired by; the models
are calibrated against published specifications and are not measurements of any particular
piece of hardware.
