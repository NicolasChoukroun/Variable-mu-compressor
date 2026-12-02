#!/usr/bin/env python3
"""Render the "hear it" page's A/B pairs from full mixes.

Drop the mixes in `website/audio-src/`, describe them in
`website/audio-src/mixes.json`, run this, and `website/build.py` builds `hear.html`
from what it produces.

    python scripts/render_audio.py
    python scripts/render_audio.py --renderer target/release/examples/ab_render.exe

For each mix it writes, into `website/assets/audio/`:

    <slug>-bypass.mp3    the mix, through the engine with the power switch off
    <slug>-on.mp3        the same mix, compressed, level-matched to the bypass
    <slug>.png           (nothing — peaks live in index.json)

and one `index.json` that `build.py` reads: the settings each take was made with, the
measurements the renderer reported, and a small peak table for the page's waveform.

**The renderer is the product's own DSP.** It is the `ab_render` example in the engine
crate — the same `Engine` and `Params` the plug-in builds. Nothing here re-implements
compression.

Exit codes: 0 everything rendered, 1 a mix failed, 2 nothing to do.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent
SRC = ROOT / "website" / "audio-src"
OUT = ROOT / "website" / "assets" / "audio"

# The page's waveform: this many columns of peak, drawn from the bypass take.
PEAK_COLUMNS = 420
# The encode. 192 kb/s joint stereo is transparent enough for a comparison of dynamics
# and keeps a 25-second pair near 1.2 MB together.
MP3_ARGS = ["-codec:a", "libmp3lame", "-b:a", "192k", "-ar", "48000"]

# How much source is decoded *before* the excerpt and then discarded from the output.
#
# A compressor that starts cold has no gain reduction yet: its first few milliseconds
# pass at full level, and a large makeup then lifts that transient above everything after
# it. Feeding the engine a run-up and dropping it back off means the excerpt begins on a
# warm engine — which is also what a listener hears in a mastering chain, where the unit
# has been running since the first bar.
PREROLL_S = 1.0

# Used for a mix whose entry says nothing about its settings.
#
# `start` and `length` cut an **excerpt** out of the source before it is rendered. A
# whole set can run for most of an hour, and the page streams both takes: a full-length
# pair would be hundreds of megabytes for a comparison nobody can make across a gap of
# minutes. Forty seconds is long enough to hear a chorus settle into its groove and short
# enough to switch back and forth while the moment is still in mind.
DEFAULT_SETTINGS = {
    "input_db": 2.0,
    "compression": 0.5,
    "attack_ms": 50.0,
    "recovery_ms": 600.0,
    "mode": "compress",
    "model": 0,
    "link": 1.0,
    "sc_hp": True,
    # The Output T-pad: the makeup gain. It is what turns reduction into loudness, and
    # it used to be dropped on the floor here — the renderer accepted `--output-db` and
    # this script never passed it, so every card's `output_db` did nothing.
    "output_db": 0.0,
    # Valve Drive, percent, as the panel speaks it.
    "valve_drive": 0.0,
    # Optional: move the valve instead of holding it — 0 → this → 0 over the excerpt.
    "valve_drive_sweep": None,
    # The peak ceiling for both takes, dBFS. The driven card asks for more room
    # because MP3 encoding overshoots on a heavily saturated top end.
    "ceiling_db": -1.0,
    # How the two takes are brought together: `rms` for an equal-loudness character
    # test, `peak` for two finished masters at the same ceiling, or `makeup`, where the
    # Output control is a real gain and the compressed take is only pulled down if it
    # would clip. `peak` normalises the makeup away — +10 and +12 dB render identically —
    # so the cards that are meant to demonstrate makeup use `makeup`.
    "level_match": "makeup",
    "start": 0.0,
    "length": 40.0,
}


def remove_quietly(path: pathlib.Path) -> None:
    """Delete a file or a folder, and shrug if the filesystem will not.

    A mounted or network folder can refuse a delete while still accepting writes — the
    sandbox this was developed in does exactly that. A leftover intermediate in
    `.work/` is not worth failing a render over: the mp3s and the manifest are already
    written, and `.work/` is git-ignored.
    """
    try:
        if path.is_dir():
            shutil.rmtree(path)
        elif path.exists():
            path.unlink()
    except OSError:
        pass


def clock(seconds: float) -> str:
    """A position in a set as m:ss — how a listener talks about where they are."""
    s = max(0, int(round(seconds)))
    return f"{s // 60}:{s % 60:02d}"


def slug(text: str) -> str:
    s = re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")
    return s or "mix"


def need(tool: str) -> str:
    path = shutil.which(tool)
    if not path:
        sys.exit(f"render_audio: {tool} is not on PATH")
    return path


def find_renderer(explicit: str | None) -> list[str]:
    """The command that runs the renderer, either a built binary or `cargo run`."""
    if explicit:
        p = pathlib.Path(explicit)
        if not p.is_file():
            sys.exit(f"render_audio: no renderer at {p}")
        return [str(p)]

    for profile in ("release", "debug"):
        for name in ("ab_render.exe", "ab_render"):
            candidate = ROOT / "target" / profile / "examples" / name
            if candidate.is_file():
                return [str(candidate)]

    cargo = shutil.which("cargo")
    if not cargo:
        sys.exit(
            "render_audio: no built renderer and no cargo.\n"
            "  build one with: cargo build --release -p variablemu-engine --example ab_render"
        )
    return [cargo, "run", "--quiet", "--release", "-p", "variablemu-engine", "--example", "ab_render", "--"]


def decode(ffmpeg: str, src: pathlib.Path, dst: pathlib.Path,
           start: float = 0.0, length: float | None = None) -> None:
    """An excerpt of any common format, as 48 kHz float WAV for the renderer.

    `-ss` goes **before** `-i`, so ffmpeg seeks the container instead of decoding and
    discarding: on an hour-long file that is the difference between a second and a
    minute per excerpt. The output is exactly `length` seconds unless the source ends
    first, and both takes come from this one file, so they cannot differ in length.
    """
    cmd = [ffmpeg, "-v", "error", "-y"]
    if start > 0:
        cmd += ["-ss", f"{start:.3f}"]
    if length:
        cmd += ["-t", f"{length:.3f}"]
    cmd += ["-i", str(src), "-ac", "2", "-ar", "48000", "-c:a", "pcm_f32le", str(dst)]
    subprocess.run(cmd, check=True)


def encode(ffmpeg: str, src: pathlib.Path, dst: pathlib.Path) -> None:
    subprocess.run(
        [ffmpeg, "-v", "error", "-y", "-i", str(src), "-map_metadata", "-1", *MP3_ARGS, str(dst)],
        check=True,
    )


def peaks(ffmpeg: str, src: pathlib.Path, columns: int = PEAK_COLUMNS) -> list[int]:
    """A peak table for the page's canvas: one 0…255 value per column.

    ffmpeg decodes to mono at a low rate, prints the samples as signed 16-bit, and the
    column peaks are taken here. A low sample rate is enough — these are drawn, not
    played, and each column covers thousands of real samples anyway.
    """
    proc = subprocess.run(
        [ffmpeg, "-v", "error", "-i", str(src), "-ac", "1", "-ar", "4000",
         "-f", "s16le", "-"],
        check=True, capture_output=True,
    )
    raw = proc.stdout
    n = len(raw) // 2
    if n == 0:
        return [0] * columns
    import array
    samples = array.array("h")
    samples.frombytes(raw[: n * 2])
    step = max(1, n // columns)
    out = []
    for c in range(columns):
        start = c * step
        end = min(n, start + step)
        if start >= n:
            out.append(0)
            continue
        chunk = samples[start:end]
        m = max(max(chunk), -min(chunk))
        out.append(min(255, int(m / 32768 * 255)))
    return out


def load_plan() -> list[dict]:
    """The mixes to render: `mixes.json` if it is there, else every audio file found."""
    plan_file = SRC / "mixes.json"
    if plan_file.is_file():
        data = json.loads(plan_file.read_text(encoding="utf-8"))
        mixes = data.get("mixes", [])
        if not isinstance(mixes, list) or not mixes:
            sys.exit(f"render_audio: {plan_file} has no mixes")
        return mixes

    found = sorted(
        p for p in SRC.iterdir()
        if p.suffix.lower() in (".wav", ".flac", ".mp3", ".aif", ".aiff", ".m4a", ".ogg")
    )
    if not found:
        return []
    # Write a starter plan, so the next run is a description rather than a guess.
    plan = {
        "_comment": "One entry per full mix. 'note' is printed on the page under the "
                    "title; 'settings' is what the renderer is told to do.",
        "mixes": [
            {"file": p.name, "name": p.stem.replace("_", " ").title(), "tag": "", "note": "",
             "settings": dict(DEFAULT_SETTINGS)}
            for p in found
        ],
    }
    plan_file.write_text(json.dumps(plan, indent=2) + "\n", encoding="utf-8")
    print(f"  wrote a starter plan at {plan_file.relative_to(ROOT)} — edit it and run again")
    return plan["mixes"]


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--renderer", help="path to a built ab_render binary")
    ap.add_argument("--keep-wav", action="store_true", help="do not delete the intermediate WAVs")
    args = ap.parse_args(argv)

    ffmpeg = need("ffmpeg")
    SRC.mkdir(parents=True, exist_ok=True)
    OUT.mkdir(parents=True, exist_ok=True)

    plan = load_plan()
    if not plan:
        print(f"render_audio: no mixes in {SRC.relative_to(ROOT)}.")
        print("  put full mixes there (wav, flac, mp3…), then run this again.")
        # Still write an empty manifest, so the site builds with an honest empty page.
        (OUT / "index.json").write_text(json.dumps({"mixes": []}, indent=2) + "\n", encoding="utf-8")
        return 2

    renderer = find_renderer(args.renderer)
    work = OUT / ".work"
    work.mkdir(exist_ok=True)

    entries = []
    failures = 0
    for mix in plan:
        src = SRC / mix["file"]
        if not src.is_file():
            print(f"  ! {mix['file']}: not found")
            failures += 1
            continue

        name = mix.get("name") or src.stem
        sid = slug(mix.get("slug") or name)
        settings = {**DEFAULT_SETTINGS, **mix.get("settings", {})}
        print(f"  {name}  ({src.name})")

        wav = work / f"{sid}.wav"
        start = float(settings.get("start", 0.0) or 0.0)
        length = float(settings.get("length", 0.0) or 0.0) or None
        # decode from a little before the excerpt; the renderer drops that run-up after
        # processing, so the excerpt starts on a warm engine
        preroll = min(PREROLL_S, start) if length else 0.0
        decode(ffmpeg, src, wav, start - preroll, (length + preroll) if length else None)
        span = (f"{clock(start)}–{clock(start + (length or 0))}" if length
                else f"from {clock(start)}")
        print(f"    {span}" + (f"  (with {preroll:.2f} s run-up dropped)" if preroll else ""))

        cmd = [
            *renderer,
            "--in", str(wav),
            "--out-dir", str(work),
            "--name", sid,
            "--input-db", f"{float(settings['input_db']):g}",
            "--compression", f"{float(settings['compression']):g}",
            "--attack", f"{float(settings['attack_ms']):g}",
            "--recovery", f"{float(settings['recovery_ms']):g}",
            # Both of these were missing, and both decide what the card sounds like.
            "--output-db", f"{float(settings.get('output_db', 0.0)):g}",
            "--valve-drive", f"{float(settings.get('valve_drive', 0.0)):g}",
            "--model", f"{int(settings['model'])}",
            "--mode", str(settings["mode"]),
            "--level-match", str(settings.get("level_match", "makeup")),
            "--ceiling-db", f"{float(settings.get('ceiling_db', -1.0)):g}",
            "--skip", f"{preroll:.3f}",
        ]
        sweep = settings.get("valve_drive_sweep")
        if sweep is not None:
            cmd += ["--valve-drive-sweep", f"{float(sweep):g}"]
        if settings.get("link", 1.0) < 0.5:
            cmd.append("--unlinked")
        if not settings.get("sc_hp", True):
            cmd.append("--no-sc-hp")

        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            print(f"    ! renderer failed: {proc.stderr.strip()[:400]}")
            failures += 1
            continue
        try:
            report = json.loads(proc.stdout.strip().splitlines()[-1])
        except (IndexError, json.JSONDecodeError):
            print(f"    ! renderer printed no report: {proc.stdout[:200]}")
            failures += 1
            continue

        bypass_wav = work / f"{sid}-bypass.wav"
        on_wav = work / f"{sid}-on.wav"
        if not bypass_wav.is_file() or not on_wav.is_file():
            print("    ! the renderer did not write both takes")
            failures += 1
            continue

        encode(ffmpeg, bypass_wav, OUT / f"{sid}-bypass.mp3")
        encode(ffmpeg, on_wav, OUT / f"{sid}-on.mp3")

        entries.append({
            "slug": sid,
            "name": name,
            "tag": mix.get("tag", ""),
            "note": mix.get("note", ""),
            # What the second take is called on the page. A card with no compression at
            # all must not label its take "Compressed"; the build falls back to that word
            # when the plan does not say otherwise. Carried here, with the rest of the
            # card's copy, so index.json is the only thing the build reads.
            "take": mix.get("take", ""),
            "settings": settings,
            "source": {"file": src.name, "start": start, "length": length},
            "report": report,
            "peaks": peaks(ffmpeg, bypass_wav),
        })
        print(f"    {report['seconds']:.1f} s · up to {report['max_reduction_db']:.1f} dB "
              f"of reduction · {report['mean_reduction_db']:.1f} dB average · "
              f"{report['louder_db']:+.1f} dB louder · DR {report['dynamic_range_change_db']:+.1f} dB")

        if not args.keep_wav:
            for p in (wav, bypass_wav, on_wav):
                remove_quietly(p)

    if not args.keep_wav:
        remove_quietly(work)

    (OUT / "index.json").write_text(
        json.dumps({"mixes": entries}, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"  {len(entries)} mix(es) rendered into {OUT.relative_to(ROOT)}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
