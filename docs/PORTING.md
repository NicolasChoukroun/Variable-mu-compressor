# Porting notes: what is built, what is not, and the traps

This tree is a working engine with a working plugin and panel. This file is the
honest boundary between that and a release, in the order the work should be done.

## What is verified here

Built and tested on Linux x64 with rustc 1.99, from the repository root:

- `cargo test --release` — 85 tests pass, zero clippy warnings across
  `--all-targets`.
- `cargo nih-plug bundle variablemu-plugin --release` produces a real
  `Variable MU Compressor.vst3` bundle and a real `Variable MU Compressor.clap`, each 1.2 MB, with
  `GetPluginFactory`, `ModuleEntry`, `ModuleExit` and `clap_entry` exported.
- `tsc --noEmit` passes under `strict` with `noUncheckedIndexedAccess`; esbuild
  produces a 54 kB IIFE bundle; the assembler inlines it, with the valve photographs
  and the plate's textures, into a 580 kB page.
- `python scripts/check-ps1.py` passes on all nine PowerShell scripts.
- `python website/build.py` generates the site.

## What is not verified, and why

**The name is Windows-embedded only.** The panel page is compiled in with
`include_str!` inside `editor.rs`, which is Windows and macOS only, so on Linux the
binary carries no UI (the host draws its controls) and the page cannot be found in
it. That is the design, not a packaging fault — but it means a Linux `strings` check
proves nothing about the page.

**The plugin has not been loaded in a host.** Nothing here can open Ableton or
FL Studio. The audio path is covered by unit tests that push a sine through it and
assert on the output, but "the host shows the editor and the knobs move" is only
proven when it has been seen.

**The editor has never been built for any target, and never run in a host.** On Linux it is
not compiled at all (`editor.rs` sits behind `cfg(target_os = "windows" | "macos")`), and
neither the Windows nor the macOS build has been run. So `editor.rs` is source that reads
correctly against nih-plug's `Editor` trait and wry 0.57, and nothing more than that yet.

macOS will need two things it has not been tested against: the `AppKitWindowHandle`
conversion from nih-plug's `raw-window-handle` 0.5 to wry's 0.6, and a WKWebView child of
a host view given a frame in points rather than pixels. Treat it as written but unproven;
the plugin is fully usable without an editor, because the host draws its own controls.

**`src-tauri` has not been compiled at all.** Tauri needs GTK 3, WebKitGTK and ALSA
on Linux, and the machine this was written on has none of them. The code follows
Tauri 2's API — `#[tauri::command]`, `Manager::manage`, `generate_handler!` — but a
missing command name or a capability that is too narrow will only show up on the
first `cargo tauri build`.

## The AU gap

**Not shipped, and not offered.** The product sells VST3, CLAP and the standalone
application; the site, the packages and the README list those three and say plainly that
no Audio Unit exists. What follows is what an AU would take if it is ever added, not a
description of something a customer can install.

Audio Units does not come out of this tree, and cannot be produced on a Windows or
Linux machine at all. Three steps, in this order:

1. Build the `.clap` on macOS — this already works, because the plugin crate is
   platform-neutral and `cargo nih-plug bundle` handles macOS.
2. Add `free-audio/clap-wrapper` as a CMake subproject and wrap the CLAP into an
   AUv2 `.component`. The wrapper needs the four-character manufacturer and subtype
   codes in an `Info.plist`; `PLUGIN_MANUFACTURER_CODE Kmpr` and `PLUGIN_CODE K001`
   from the JUCE `CMakeLists.txt` are the codes to reuse, so an old session that
   saved with the JUCE build resolves to the same plugin.
3. Validate with `auval -v aufx <subtype> <manufacturer>` and open it in Logic or
   GarageBand. During development `killall -9 AudioComponentRegistrar` flushes
   AU's cache; without it a rebuilt component keeps its old description.

Do not start AU until the VST3 has been through `pluginval` at strictness 10 on all
three platforms. AU problems are much harder to diagnose when the VST3 underneath is
still moving.

## Two traps that cost time in NikVerb

Both are already handled in `editor.rs`, and both will bite again if that file is
restructured.

**The webview profile folder.** Without an explicit one, WebView2 and WKWebView put
their cache next to the *host's* executable — `C:\Program Files\Steinberg\…` — which
is not writable. The view is created and stays white, with no error. `app_dir()`
gives it `%LOCALAPPDATA%\VariableMU\webview` instead.

**The page's size.** `with_html` is `NavigateToString`, which refuses anything over
2 MB. The panel is 35 kB today, so this is not yet a problem, but a photograph or a
second font would cross it. The custom protocol has no limit and is used from the
start.

A third, specific to this plugin: **the panel's size is written in two places** —
`--panel-w` / `--panel-h` in `panel.css`, and `EDITOR_WIDTH` / `EDITOR_HEIGHT` in
`core/src/lib.rs`. They must agree or the grip's arithmetic drifts from the
layout. There is a comment on both; a build-time check would be better.

## Sound work that is not code work

The measurements are in place and the relationships are locked by tests. What no
test can tell you is whether the *amount* of character is musical. Three things to
calibrate by ear, in this order:

1. ~~**`drive` per model.**~~ **Done, 2026-11-23.** This was the single largest defect in
   the instrument and it was hidden behind a specification. The models ran at 0.003 %
   THD at −18 dBFS — 0.0009 % in practice — so the valve was a wire: turning the unit on
   changed nothing audible, and the compressor could not gain a single decibel of
   loudness at any setting. Drive is now 34× higher, giving 0.9 % at −18 dBFS and 5 %
   driven, and the threshold range was moved into programme level (−1 to −26 dBFS) so the
   gain computer stops pinning. The test now asserts a *band* rather than a ceiling:
   audible at nominal, not a distortion box when pushed.
2. **`fb_weight` in Limit.** Limit reaches 4.3:1 at the top of the test, not the
   20:1 the reference quotes. Closing that gap needs less output in the detector,
   which also makes the knee harder. Try it on a drum bus before changing the numbers.
3. **The recovery curve.** The stretch is 13× for the 6386U, derived from the ratio
   of its slow to fast release. That is a guess about how the control capacitor
   behaves; the original documented 0.2–8 s over five steps, which this maps onto.
   Play a loud chorus into it and listen whether the recovery outlasts the phrase.

## Order of work from here

1. `pluginval` strictness 10 on the Linux and Windows builds.
2. Open the VST3 in one real host and fix whatever the editor does wrong.
3. `cargo tauri build` on Windows, then the installer.
4. macOS: bundle, then `pluginval`, then the editor with the AppKit handle.
5. AU via `clap-wrapper`, then `auval`.
6. Calibrate `drive` and `fb_weight` by ear, re-running `cargo test` after each change.

Do not do 4 and 5 in parallel with 1 and 2. The first format has to be genuinely
solid before the second is worth starting, and all of the AU work assumes the CLAP
underneath it is correct.
