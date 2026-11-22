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

The valve models are not EQ presets. Each one drives the same curve from a different
place: its own threshold offset, its own progressive exponent, its own timing, and its own
residual imbalance. Three things follow from that, and the test suite asserts them so a
change to the models cannot quietly take them away:

- **The ratio climbs with drive.** Measured on the 6386U at 70 % Compression, the local
  slope runs about 1.7:1 in Compress and reaches about 4.3:1 in Limit.
- **Odd harmonics dominate.** A 6386 sits in a balanced push-pull stage into a
  transformer, which cancels even-order distortion by construction. At −12 dBFS the third
  harmonic sits some 44 dB above the second, and total distortion stays under 0.1 % at
  1 kHz — the figure the reference unit is specified at.
- **Release depends on history.** Deeper and longer compression recovers more slowly,
  because the control capacitor discharges through a valve whose resistance rises with
  bias. A shallow burst recovers in about 2.5 s; a deep one takes longer.

## The panel

Brushed aluminium, two gain-reduction meters one per channel, a bank of six controls and a
rail of switches. The layout follows the instrument archetype — a stereo
limiter-compressor has looked like this since the Fairchild — with our own name on the
plate.

The panel is one TypeScript page. The plug-in's editor and the standalone app draw the
same bytes, so a control that works in one works in the other.

## Status

The engine and the plug-in shell are written and tested on Linux: 32 tests cover the DSP,
the measurements above, the parameter mapping and the page protocol, and the VST3 and CLAP
bundles build from this tree. Nothing has been run on Windows or macOS yet — the scripts
and the workflow are written, not proven.

What is not done: Audio Units (it needs macOS, `clap-wrapper` and `auval`), the macOS
editor (written for WKWebView, never built or run on a Mac), and the Tauri standalone
(never compiled — it needs GTK, WebKitGTK and ALSA). `docs/PORTING.md` lists what is left, in the
order it should be done.

## Build from source

You need Rust, Node.js and the platform's C++ toolchain (the MSVC Build Tools on Windows).

```sh
cd ui && npm ci && npm run build && cd ..   # the panel: TypeScript -> plugin/src/ui.html
cargo test --release                        # 32 tests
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
shape). Opening the site needs nothing built: with an empty `binaries\`, the download page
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
check a key and never make one. `niklicense newkeys --app variablemu` writes both halves;
until it has, the placeholder key is all zeros and every key is refused with a message
that says the build has no key, rather than blaming the customer.

An unregistered copy works in full. Every ten minutes `core/src/session.rs` lets the panel
show the reminder, and each shell ramps its output to silence while it is up — the plugin
in `process`, the app in its cpal callback — because the DSP itself never reads a global.
The reminder's "Buy a licence" opens the buy page, whose crypto claim (`website/php/
claim.php`) mints a UID the manager verifies before it issues anything. The panel also
checks `variablemu.nikkoid.com/version.js` once per session and offers the download page
when a newer version is published.

Not affiliated with, endorsed by or sponsored by any manufacturer of hardware compressors
or valves. The valve names identify the character each model is inspired by; the models
are calibrated against published specifications and are not measurements of any particular
piece of hardware.
