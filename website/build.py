#!/usr/bin/env python3
"""Build the Variable MU Compressor site into website/dist.

No framework, no dependencies. Five facts decide the page:

  * **The instrument is the picture.** The hero is the real panel, photographed from
    the running application (`assets/panel-*.jpg|webp`) and, where JavaScript runs,
    replaced by the panel itself with its needles following a mix. A customer buys a
    faceplate before they hear the compression, so the faceplate is what the page
    shows first and shows largest.
  * **What the download table says must be true.** It is written from the files that
    are actually in `dist/downloads/` at build time, with their real sizes and
    SHA-256s - and `buildweb.ps1` fills that folder *before* calling this, so the page
    and the upload cannot describe different releases.
  * **Nothing is invented.** No testimonials, no invented benchmarks. The numbers on
    the page are the ones the engine's own tests measure.
  * **One price, one person.** $49 once, from `site.json`; the licence manager prices
    the same product from `apps.rs`, and a crypto claim is checked against that table.
  * **Nothing is offered that cannot be delivered.** Crypto is wired to claim.php and
    the licence manager; card payment is a line of text until a merchant account
    exists, not a button that fails.

    python website/build.py
"""

from __future__ import annotations

import hashlib
import html
import json
import pathlib
import re
import shutil
from html.parser import HTMLParser

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent
DIST = HERE / "dist"
DOWNLOADS = DIST / "downloads"
ASSETS = HERE / "assets"
PHP = DIST / "php"

G = json.loads((HERE / "site.json").read_text(encoding="utf-8"))

PRODUCT = "Variable MU Compressor"
SLUG = "VariableMUCompressor"
TAGLINE = "A stereo vari-mu compressor."
SITE = G["domain"].rstrip("/")
PRICE = float(G["price"])
PRICE_TXT = G["price_label"]
CRYPTO = G["crypto"]
PAYMENTS = G["payments"]

# **No e-mail address is published anywhere.** The contact form is the one way to reach
# the records — there is no inbox behind a published address — so any page that would
# once have said "write to …" links to `contact.html` instead. A bug has its own system:
# the Nikkoid bug tracker, which issues a ticket number and keeps the status. Change the
# tracker's address here and every page follows.
BUGS = "https://nikkoid.com/bugs/index.php"
COPYRIGHT = "Nicolas Choukroun"

# --- the Our Apps menu -------------------------------------------------------
#
# **Not defined here.** One list, every site, lives in https://nikkoid.com/apps.js, so
# an app is added, renamed or moved in one file and every Nikkoid site follows. The
# page keeps its own trigger and its own styling; the rows come from the component.
APPS_SCRIPT = '<script src="https://nikkoid.com/apps.js" defer></script>'
APPS_CURRENT = "Variable MU Compressor"

# --- languages ---------------------------------------------------------------
#
# **The same ten languages as NikVerb, in the same order, with the same flags.** The
# picker is the last thing in the header, at the extreme right, and site.js builds it
# from these lists, so there is one source for the menu and for the check.
#
# **How a string is translated without a key written by hand.** Every text run in the
# generated page is given a key derived from its own English text (`localize`). The
# dictionary (i18n.json) is keyed by that English text, so a sentence edited here loses
# its translation instead of silently keeping an old one, and `check_i18n` fails the
# build until the new one is added. That is the one property that matters: the page can
# never show a translation of something it no longer says.
LANGS = [
    ("en", "English"),
    ("fr", "Français"),
    ("es", "Español"),
    ("de", "Deutsch"),
    ("pt", "Português"),
    ("zh", "中文"),
    ("ja", "日本語"),
    ("hi", "हिन्दी"),
    ("th", "ไทย"),
    ("ar", "العربية"),
]
LANG_CODES = [code for code, _ in LANGS]
RTL_LANGS = {"ar"}
I18N_PATH = HERE / "i18n.json"
# key -> the English text it was made from, filled by `localize()` as the pages are built
USED: dict[str, str] = {}

# Flags drawn in SVG, so the pages need no icon font and no image per language.
def _fhb(cols):
    return "".join(
        f'<rect x="0" y="{i * (20 / len(cols)):.2f}" width="30" '
        f'height="{20 / len(cols) + 0.4:.2f}" fill="{c}"/>'
        for i, c in enumerate(cols))


def _fvb(cols):
    return "".join(
        f'<rect x="{i * 10}" y="0" width="10.05" height="20" fill="{c}"/>'
        for i, c in enumerate(cols))


def _flag(body: str) -> str:
    return f'<svg viewBox="0 0 30 20" width="22" height="15" aria-hidden="true">{body}</svg>'


FLAGS = {
    "en": _flag('<rect width="30" height="20" fill="#012169"/>'
                '<path d="M0 0l30 20M30 0L0 20" stroke="#fff" stroke-width="4"/>'
                '<path d="M0 0l30 20M30 0L0 20" stroke="#C8102E" stroke-width="2"/>'
                '<path d="M15 0v20M0 10h30" stroke="#fff" stroke-width="6"/>'
                '<path d="M15 0v20M0 10h30" stroke="#C8102E" stroke-width="3.4"/>'),
    "fr": _flag(_fvb(["#0055A4", "#fff", "#EF4135"])),
    "es": _flag(_fhb(["#AA151B", "#F1BF00", "#AA151B"])),
    "de": _flag(_fhb(["#000", "#DD0000", "#FFCE00"])),
    "pt": _flag('<rect width="12" height="20" fill="#046A38"/>'
                '<rect x="12" width="18" height="20" fill="#DA291C"/>'
                '<circle cx="12" cy="10" r="4.2" fill="#FFE900"/>'
                '<circle cx="12" cy="10" r="2.6" fill="#DA291C"/>'
                '<circle cx="12" cy="10" r="1.6" fill="#fff"/>'),
    "zh": _flag('<rect width="30" height="20" fill="#EE1C25"/>'
                '<path fill="#FFFF00" d="M5 2.6l1.06 3.26H9.5L6.72 7.88l1.06 3.26L5 9.12'
                'l-2.78 2.02 1.06-3.26L.5 5.86h3.44z"/>'
                '<circle cx="10.5" cy="2.4" r=".9" fill="#FFFF00"/>'
                '<circle cx="12.4" cy="4.4" r=".9" fill="#FFFF00"/>'
                '<circle cx="12.4" cy="7.2" r=".9" fill="#FFFF00"/>'
                '<circle cx="10.5" cy="9.2" r=".9" fill="#FFFF00"/>'),
    "ja": _flag('<rect width="30" height="20" fill="#fff"/>'
                '<circle cx="15" cy="10" r="6" fill="#BC002D"/>'),
    "hi": _flag(_fhb(["#FF9933", "#fff", "#138808"]) +
                '<circle cx="15" cy="10" r="2.6" fill="none" stroke="#000080" stroke-width=".7"/>'
                '<circle cx="15" cy="10" r=".6" fill="#000080"/>'),
    "th": _flag('<rect width="30" height="20" fill="#A51931"/>'
                '<rect y="3.33" width="30" height="13.34" fill="#F4F5F8"/>'
                '<rect y="6.67" width="30" height="6.66" fill="#2D2A4A"/>'),
    "ar": _flag('<rect width="30" height="20" fill="#006C35"/>'
                '<path d="M8 8.2h14M8 9.4h14" stroke="#fff" stroke-width=".7"/>'
                '<path d="M9 13h11.5l1.2-.8" stroke="#fff" stroke-width=".8" fill="none"/>'),
}

PLATFORMS = [
    ("Windows", "VST3, CLAP and the standalone application", ["VST3", "CLAP", "Standalone"]),
    ("macOS", "VST3, CLAP and the standalone application", ["VST3", "CLAP", "Standalone"]),
    ("Linux", "VST3, CLAP and the standalone application", ["VST3", "CLAP", "Standalone"]),
]

# The hero's three readouts: the engine's own measured behaviour (README,
# "Where weight comes from"; engine/tests/measurements.rs).
HERO_FACTS = [
    ("2.5", "\u2192", "10.2", "local ratio at 6 dB of reduction, at 60 % Compression"),
    ("0.054", "%", "", "distortion at \u221218 dBFS, valve drive at zero"),
    ("3.4", "%", "", "distortion at full valve drive, \u221218 dBFS"),
]

# The faceplate, in the order the hands meet it.
CONTROLS = [
    ("Input", "\u221212 to +12 dB into the input transformer. This is the way to more gain "
              "reduction: the valve is pushed harder, not turned down further."),
    ("Compression", "The threshold sweep, 0 to 100 %. At 0 % the gain computer cannot "
                    "engage, so the unit is a colour stage only."),
    ("Attack", "5 to 70 ms. Slow enough to let a transient through, which is what people "
               "mean when they say a vari-mu has weight; fast enough to catch a peak."),
    ("Recovery", "0.2, 0.4, 0.6, 4 and 8 seconds. The time you actually get is longer than "
                 "the setting when the unit has been working hard - that is the "
                 "program-dependent release, and it is the mechanism behind the glue."),
    ("Output", "The T-pad after the output transformer, \u221212 to +24 dB. Match it to "
               "bypass so you judge the compression and not the level."),
    ("Tube", "Five valves, behind the lit window in the middle of the plate. Changing it "
             "changes the curve, the knee, the timing and the character; it resets "
             "nothing else."),
    ("Valve Drive", "0 to 100 %. Pushes the gain cell itself into saturation: the curve is "
                    "driven harder and the pair is taken off balance, so what you hear is "
                    "the valve distorting rather than a fuzz box in parallel. Each valve "
                    "distorts differently, and the two channels never in step. At 0 % the "
                    "engine is the clean one the numbers describe."),
    ("Mode", "Compress is a wide, soft knee starting near 1.5:1. Limit is sharper and "
             "firmer."),
    ("Link", "Shares one control voltage between the channels, so a loud left channel "
             "pulls the right down with it and the centre stays put."),
    ("HP SC", "High-passes the detector at 100 Hz. The audio path is untouched; the bass "
              "simply stops moving the gain."),
    ("Power", "Off is a true bypass: the audio passes through unchanged. The lamp at the "
              "bottom left is the switch, and the only one."),
]

VALVES = [
    ("6386U", "The reference. The best-matched pair of the five, so the cleanest at rest "
              "and the most odd-order when pushed; soft knee, slowest recovery."),
    ("6BA6", "The neatest pair: stays the cleanest under drive, and keeps the most top "
             "octave as it clamps."),
    ("6BC8", "The most coloured at rest: a sharp knee, and the top closing early as the "
             "valve is biased down."),
    ("6K7", "Wide and dark, with the most even-order content of the five - the one to "
            "reach for on a bus."),
    ("6SK7", "The aggressive one: the most distortion of the five, the fastest recovery "
             "and a lean low end. Good on drums."),
]

MEASURED = [
    "the ratio has to climb with drive",
    "Limit has to be firmer than Compress",
    "even harmonics have to sit below odd",
    "the valve has to add audible colour when it is driven",
    "the five valves have to distort differently from one another",
    "the two channels' distortion has to differ side to side",
    "valve drive at zero has to leave the engine exactly as it measures",
    "release has to depend on how long and how hard the unit has been compressing",
]


def human(n: int) -> str:
    for unit in ("B", "kB", "MB", "GB"):
        if n < 1024 or unit == "GB":
            return f"{n:.0f} {unit}" if unit == "B" else f"{n:.1f} {unit}"
        n /= 1024.0
    return f"{n:.1f} GB"


def sha256(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def version_from_tree() -> str:
    """The version, read from the one file that owns it."""
    manifest = ROOT / "plugin" / "Cargo.toml"
    try:
        text = manifest.read_text(encoding="utf-8")
    except OSError:
        return "0.0.0"
    m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', text)
    return m.group(1) if m else "0.0.0"


V = version_from_tree()


def published_version(tree: str) -> str:
    """**What the site can actually deliver**, which is not always what the tree says.

    `buildwin.ps1` bumps the version before it builds, so between a bump and the
    moment the package is copied into `dist/downloads` the tree is ahead of every
    file on the site. Publishing the tree's number in that window makes
    `version.js` announce a release with nothing to download: every installed copy
    offers an update, opens the download block, and finds the older package — the
    exact failure the update notice exists to avoid.

    So the advertised version is the newest package actually present. With no package
    at all the tree's number stands: the site then says no build is published, and a
    version on a page with nothing under it misleads nobody.
    """
    names = [f.name for f in DOWNLOADS.iterdir() if f.is_file()] if DOWNLOADS.is_dir() else []
    found = []
    for n in names:
        m = re.search(r"-(\d+\.\d+\.\d+)-(?:Windows|macOS|Linux)\.zip$", n)
        if m:
            found.append(tuple(int(p) for p in m.group(1).split(".")))
    if not found:
        return tree
    newest = max(found)
    return ".".join(str(p) for p in newest)


def collect() -> list[dict]:
    """Every file the download folder offers, with its real facts."""
    if not DOWNLOADS.is_dir():
        return []
    rows = []
    for f in sorted(DOWNLOADS.iterdir()):
        if not f.is_file() or f.name.startswith("."):
            continue
        size = f.stat().st_size
        rows.append({
            "name": f.name,
            "size": human(size),
            "sha": sha256(f) if size < 256 * 1024 * 1024 else None,
            "kind": "checksums" if f.name == "SHA256SUMS.txt" else "package",
        })
    return rows


# --------------------------------------------------------------------------- style
STYLE = r"""
/* --- the site is the room the instrument stands in ---------------------------
 *
 * A compressor's faceplate is a light object: brushed aluminium, ivory meters, black
 * bakelite. On paper it goes flat, so the page is dark - the way a product photograph
 * of an instrument is lit - and the plate is the only bright thing on it. Brass is the
 * one accent, because brass is what the bezels and the lamps are made of.
 */

/* Two rooms. **Dark** is the room the site was built in and the one the artwork is
 * drawn in: near-black navy, brass and ivory, with the instrument the only lit
 * object on the page. **Bright** is the same plate under daylight — paper, ink and
 * brass — for a reader who wants the page to look like a catalogue rather than a
 * stage. The choice is a finish, not a different site: one set of tokens, swapped. */
:root{
  --void:#0a0a0b; --coal:#101013; --carbon:#17181c; --raise:#1e2025;
  --line:rgba(255,255,255,.085); --line-2:rgba(255,255,255,.16);
  --ivory:#f1ebdf; --dim:#b7b0a2; --muted:#8b8478;
  --brass:#c9a265; --brass-hi:#e8c48b; --brass-lo:#8a6c3f;
  --ok:#9fc07f; --bad:#e59a8f;
  --header:rgba(10,10,11,.86);
  --sunken:#0e0e10;            /* fields, code, the panel's frame */
  --shot-edge:rgba(255,255,255,.14);
  --shot-shadow:rgba(0,0,0,.95), 0 0 0 1px rgba(0,0,0,.55);
  --on-brass:#20180a;
  --max:1180px;
  --ease:cubic-bezier(.22,.8,.3,1);
}

[data-theme="bright"]{
  --void:#f2efe7; --coal:#eae7de; --carbon:#e3dfd4; --raise:#ffffff;
  --line:rgba(28,23,16,.12); --line-2:rgba(28,23,16,.22);
  --ivory:#1b1712; --dim:#4a443a; --muted:#6d6558;
  --brass:#a97b32; --brass-hi:#c39a55; --brass-lo:#7c5a24;
  --ok:#4b6b31; --bad:#a23b2b;
  --header:rgba(242,239,231,.9);
  --sunken:#fbf9f4;
  --shot-edge:rgba(28,23,16,.18);
  --shot-shadow:0 30px 60px -28px rgba(60,45,25,.55), 0 0 0 1px rgba(28,23,16,.08);
  --on-brass:#231a08;
}


*{box-sizing:border-box}
html{-webkit-text-size-adjust:100%;scroll-behavior:smooth}
body{
  margin:0; background:var(--void); color:var(--ivory);
  font-family:system-ui,-apple-system,"Segoe UI",Roboto,Helvetica,Arial,sans-serif;
  font-size:17px; line-height:1.62;
  -webkit-font-smoothing:antialiased;
}
.wrap{max-width:var(--max);margin:0 auto;padding:0 clamp(1.1rem,4vw,2rem)}
a{color:inherit}
img{max-width:100%}
::selection{background:rgba(201,162,101,.28)}
:focus-visible{outline:2px solid var(--brass); outline-offset:3px}

/* --- header: a slim chassis rail -------------------------------------------- */

header.top{
  position:sticky; top:0; z-index:50;
  background:var(--header);
  -webkit-backdrop-filter:blur(14px) saturate(1.2); backdrop-filter:blur(14px) saturate(1.2);
  border-bottom:1px solid var(--line);
}
header.top::before{
  content:""; display:block; height:2px;
  background:linear-gradient(90deg,transparent,var(--brass-lo) 12%,var(--brass-hi) 50%,var(--brass-lo) 88%,transparent);
  opacity:.85;
}
header.top .bar{
  display:flex; align-items:center; justify-content:space-between; gap:1rem;
  min-height:64px;
}
.brand{display:flex; align-items:center; gap:.7rem; text-decoration:none; flex:none}
.brand img{width:30px;height:30px;border-radius:7px;display:block}
/* **Two lines, because the bar needs the width.** "VARIABLE MU COMPRESSOR" on one line
 * is the widest thing in the header, and the Our Apps menu has to sit beside it. The
 * name is set as "Variable MU" over "Compressor": the same words, half the width, and
 * it reads as a maker's mark rather than a sentence. */
.brand .name{
  display:flex; flex-direction:column; line-height:1.08;
  font-family:"Bahnschrift","DIN Alternate","Roboto Condensed","Arial Narrow",system-ui,sans-serif;
  font-size:.95rem; letter-spacing:.12em; text-transform:uppercase; color:var(--ivory);
  white-space:nowrap;
}
.brand .name span{display:block}
.brand .name em{font-style:normal;color:var(--brass)}

nav.pages{display:flex; align-items:center; gap:1.25rem; margin-left:auto; margin-right:1.2rem}
nav.pages a{
  position:relative; text-decoration:none; color:var(--dim); padding:.35rem 0;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.74rem; letter-spacing:.14em; text-transform:uppercase;
  transition:color .2s var(--ease); white-space:nowrap;
}
nav.pages a::after{
  content:""; position:absolute; left:0; right:0; bottom:-2px; height:1px; background:var(--brass);
  transform:scaleX(0); transform-origin:left; transition:transform .25s var(--ease);
}
nav.pages a:hover,nav.pages a:focus-visible{color:var(--ivory)}
nav.pages a:hover::after,nav.pages a:focus-visible::after,nav.pages a[aria-current]::after{transform:scaleX(1)}
nav.pages a[aria-current]{color:var(--ivory)}
nav.pages a.buy{color:var(--brass-hi)}
@media (max-width:900px){
  nav.pages{gap:.85rem; margin-right:0; overflow-x:auto; scrollbar-width:none}
  nav.pages::-webkit-scrollbar{display:none}
  nav.pages a{font-size:.68rem; letter-spacing:.1em}
  .brand .name{display:none}
}

/* The finish: one icon, drawn as the room it leads to — the sun in the dark room,
 * the moon in the bright one — and no lettering. */
.theme-btn{
  flex:none; display:inline-flex; align-items:center; justify-content:center;
  width:34px; height:34px; margin-left:.6rem; padding:0;
  border:1px solid var(--line-2); border-radius:50%;
  background:transparent; color:var(--dim); cursor:pointer;
  transition:color .2s var(--ease), border-color .2s var(--ease), background .2s var(--ease);
}
.theme-btn:hover,.theme-btn:focus-visible{color:var(--ivory); border-color:var(--brass-lo); background:rgba(201,162,101,.12)}
/* The mark names where the press leads, as on the instrument: a **moon** on the
   bright page (press for dark), a **sun** on the dark one (press for bright). The page
   opens dark, so the sun is the one that shows with no theme attribute at all. */
.theme-btn .moon-icon{display:none}
[data-theme="bright"] .theme-btn .sun-icon{display:none}
[data-theme="bright"] .theme-btn .moon-icon{display:block}

/* The language picker: the last item in the bar, at the extreme right, with the flag
 * of the language in use. Same shape as the finish button beside it — a round control
 * of the instrument, not a form field. The menu opens below and to the right, and is
 * drawn by site.js; with no JavaScript the button is not shown. */
.lang{position:relative;flex:none;margin-left:.5rem}
.lang-btn{
  display:inline-flex;align-items:center;gap:.35rem;
  height:34px;padding:0 .5rem;
  border:1px solid var(--line-2);border-radius:17px;background:transparent;
  color:var(--dim);cursor:pointer;
  transition:color .2s var(--ease),border-color .2s var(--ease),background .2s var(--ease);
}
.lang-btn:hover,.lang-btn:focus-visible,[aria-expanded="true"].lang-btn{
  color:var(--ivory);border-color:var(--brass-lo);background:rgba(201,162,101,.12);
}
.lang .flag{display:inline-flex;width:22px;height:15px;border-radius:2px;overflow:hidden;box-shadow:0 0 0 1px rgba(255,255,255,.18)}
.lang .flag svg{display:block;width:22px;height:15px}
.lang .lang-chev{opacity:.7}
.lang-menu{
  position:absolute;right:0;top:calc(100% + .45rem);z-index:60;
  display:none;min-width:186px;padding:.35rem;
  background:var(--panel,#121214);border:1px solid var(--line-2);border-radius:10px;
  box-shadow:0 22px 44px -22px rgba(0,0,0,.9);
}
.lang-menu.open{display:block}
.lang-item{
  display:flex;align-items:center;gap:.6rem;width:100%;
  padding:.42rem .55rem;border:0;border-radius:7px;background:transparent;
  color:var(--dim);font:inherit;font-size:.82rem;text-align:left;cursor:pointer;
  white-space:nowrap;
}
.lang-item:hover,.lang-item:focus-visible{color:var(--ivory);background:rgba(255,255,255,.06)}
.lang-item.on{color:var(--brass-hi)}
.lang-item.on::after{content:"";margin-left:auto;width:6px;height:6px;border-radius:50%;background:currentColor}
@media (max-width:900px){
  .lang-menu{right:-.2rem}
}

/* Arabic reads right to left. The layout is already a set of rows; what has to turn
 * with the text is the alignment, the gap after the brand and the underline of the
 * current page. */
[dir="rtl"] body{text-align:right}
[dir="rtl"] nav.pages{margin-left:0;margin-right:auto}
[dir="rtl"] .lang-menu{right:auto;left:0}
[dir="rtl"] .lang-item{text-align:right}
[dir="rtl"] .lang-item.on::after{margin-left:0;margin-right:auto}
[dir="rtl"] .lang-btn .lang-chev,[dir="rtl"] .apps .chev{transform:scaleX(-1)}
[dir="rtl"] .theme-btn{margin-left:0;margin-right:.6rem}

/* The Our Apps menu stays a <details>: it opens with no JavaScript at all.
 * The header ships the *empty* container and the shared component fills it. Until it
 * does - the component is fetched from nikkoid.com, and a blocked or failed request
 * leaves it empty - there is nothing to show, so nothing is drawn. */
nav.apps-menu:empty{display:none}
.apps{position:relative;flex:none}
.apps > summary{
  list-style:none; display:flex; align-items:center; gap:.45rem; cursor:pointer;
  padding:.42rem .65rem; border:1px solid var(--line-2); border-radius:7px;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.7rem; letter-spacing:.14em; text-transform:uppercase; color:var(--dim);
  transition:color .18s var(--ease),border-color .18s var(--ease),background .18s var(--ease);
}
.apps > summary::-webkit-details-marker{display:none}
.apps > summary::marker{content:""}
.apps > summary:hover,.apps[open] > summary{
  color:var(--ivory); border-color:var(--brass-lo); background:rgba(255,255,255,.04);
}
.apps .apps-ico{flex:none;width:14px;height:14px;opacity:.85}
.apps .chev{flex:none;width:9px;height:5px;opacity:.7;transition:transform .22s var(--ease)}
.apps[open] .chev{transform:rotate(180deg)}
.apps-menu{
  position:absolute; inset-inline-end:0; top:calc(100% + .5rem); z-index:60;
  min-width:14rem; padding:.35rem; display:grid; gap:1px;
  background:var(--carbon); border:1px solid var(--line-2); border-radius:11px;
  box-shadow:0 24px 60px rgba(0,0,0,.7);
  color:var(--ivory);
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.85rem;
}
.apps[open] .apps-menu{animation:pop .18s var(--ease) both}
@keyframes pop{from{opacity:0;transform:translateY(-6px) scale(.98)}to{opacity:1;transform:none}}
/* **The rows come from the shared component, so its class names are the ones that
 * exist:** `home`, `cat` and `note`. The older static copies (NikVerb's) spell them
 * `apps-home`/`apps-cat`, so both are styled — but not the page's own `.note`, which
 * is a bordered aside in prose and must never draw a brass stripe inside a menu row. */
.apps-menu a{
  display:flex; align-items:baseline; justify-content:space-between; gap:1.2rem;
  padding:.5rem .75rem; border-radius:7px; text-decoration:none;
  color:var(--ivory); transition:background .15s var(--ease),padding-inline-start .15s var(--ease);
}
.apps-menu a:hover,.apps-menu a:focus-visible{
  background:rgba(201,162,101,.16); outline:none; padding-inline-start:.95rem;
}
.apps-menu a[aria-current]{background:rgba(201,162,101,.22);color:#fff}
.apps-menu .apps-home,.apps-menu .home{font-weight:600;letter-spacing:.03em}
.apps-menu .apps-cat,.apps-menu .cat{
  margin:.4rem 0 .1rem; padding:0 .75rem; font-size:.62rem; font-weight:600;
  letter-spacing:.16em; text-transform:uppercase; color:var(--muted); white-space:nowrap;
}
.apps-menu .note{
  border:0; padding:0; margin:0; max-width:none;
  font-size:.78em; font-weight:400; letter-spacing:.02em; color:var(--muted); opacity:.7;
}
.apps-menu hr{
  border:0; height:1px; margin:.35rem .5rem;
  background:linear-gradient(90deg,transparent,var(--line-2),transparent);
}

/* --- the hero ---------------------------------------------------------------- */

.hero{position:relative; overflow:hidden; padding:clamp(2.6rem,6vw,5rem) 0 0}
/* The room's light, breathing: a warm pool behind the headline that very slowly
   swells and settles, as a valve's filament does. Fourteen seconds is long enough
   that it reads as a living light rather than an effect. */
.hero::before{
  content:""; position:absolute; inset:-20% -10% auto; height:120%;
  background:
    radial-gradient(52% 46% at 50% 18%, rgba(201,162,101,.14), transparent 70%),
    radial-gradient(80% 60% at 50% 0%, rgba(255,236,210,.07), transparent 65%);
  pointer-events:none;
  animation:breathe 14s ease-in-out infinite;
  will-change:opacity,transform;
}
@keyframes breathe{
  0%,100%{opacity:.75; transform:scale(1)}
  50%{opacity:1; transform:scale(1.035)}
}

/* --- embers ------------------------------------------------------------------
 * Warm motes drifting up out of the dark, the way dust shows in a lamp's beam.
 * Each one is a span with its own position, size, speed and drift, set inline, so
 * the field does not fall into a visible pattern. They are decoration and nothing
 * else: no pointer events, hidden from assistive technology. */
.embers{position:absolute; inset:0; pointer-events:none; overflow:hidden}
.embers i{
  position:absolute; bottom:-12px; display:block; border-radius:50%;
  background:radial-gradient(circle, rgba(255,214,150,.85), rgba(232,160,70,.22) 55%, transparent 72%);
  opacity:0; animation:emberRise var(--dur,16s) linear infinite;
  animation-delay:var(--delay,0s); will-change:transform,opacity;
}
@keyframes emberRise{
  0%{transform:translate3d(0,0,0) scale(.5); opacity:0}
  12%{opacity:var(--o,.5)}
  70%{opacity:var(--o,.5)}
  100%{transform:translate3d(var(--dx,0px),calc(-1 * var(--rise,420px)),0) scale(1.15); opacity:0}
}
/* On paper there is no beam for dust to show in: the motes become a faint warm
   haze rather than glowing points. */
[data-theme="bright"] .embers{opacity:.4}
[data-theme="bright"] .embers i{
  background:radial-gradient(circle, rgba(160,124,64,.55), rgba(160,124,64,.14) 55%, transparent 72%);
}
.hero .wrap{position:relative}
.hero-head{max-width:44rem; margin:0 auto; text-align:center}
.eyebrow{
  margin:0 0 1.1rem;
  font-family:"Bahnschrift","DIN Alternate","Roboto Condensed","Arial Narrow",system-ui,sans-serif;
  font-size:.72rem; letter-spacing:.28em; text-transform:uppercase; color:var(--brass);
  display:flex; align-items:center; justify-content:center; gap:.7rem;
}
.eyebrow::before,.eyebrow::after{content:""; height:1px; width:clamp(18px,6vw,54px); background:var(--brass-lo); opacity:.6}
h1{
  margin:0; font-weight:600; color:var(--ivory);
  font-family:"Bahnschrift","DIN Alternate","Roboto Condensed","Arial Narrow",system-ui,sans-serif;
  font-size:clamp(2rem,5.2vw,3.5rem); line-height:1.02; letter-spacing:-.005em;
  text-wrap:balance;
}
h1 .mu{color:var(--brass-hi)}
.hero .lede{
  margin:1.4rem auto 0; max-width:38rem; color:var(--dim); font-size:clamp(1rem,1.5vw,1.1rem);
}
.hero .lede strong{color:var(--ivory); font-weight:600}
.cta-row{display:flex; gap:.7rem; justify-content:center; flex-wrap:wrap; margin-top:1.9rem}
.btn{
  display:inline-flex; align-items:center; gap:.5rem; padding:.72rem 1.3rem;
  border-radius:8px; text-decoration:none; border:1px solid transparent;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.8rem; letter-spacing:.11em; text-transform:uppercase; font-weight:600;
  transition:transform .16s var(--ease),box-shadow .2s var(--ease),
             background .16s var(--ease),border-color .16s var(--ease),color .16s var(--ease);
  cursor:pointer;
}
.btn:hover{transform:translateY(-2px)}
.btn:active{transform:translateY(0)}
.btn-primary{
  background:linear-gradient(180deg,var(--brass-hi),var(--brass) 70%,#b98f52);
  color:var(--on-brass); box-shadow:0 10px 26px -8px rgba(201,162,101,.55);
}
.btn-primary:hover{box-shadow:0 16px 34px -8px rgba(201,162,101,.65)}
.btn-ghost{border-color:var(--line-2); color:var(--ivory); background:rgba(255,255,255,.02)}
.btn-ghost:hover{border-color:var(--brass-lo); background:rgba(201,162,101,.1)}
.btn[aria-disabled="true"]{opacity:.55; pointer-events:none}
/* Centred as a line, not as text inside a narrow box.
 *
 * `p{max-width:62ch}` (the reading measure) caps every paragraph, and a capped block
 * with `margin:0` sits at its container's **left** edge — so centring the words
 * inside it left the whole line off centre by half the leftover width. It has to be
 * the full width of its container first; then the flex row really centres the five
 * items, and the dots are drawn between them rather than typed into the sentence, so
 * no trailing letter-space can pull the last word off centre either. */
.platforms-line{
  width:100%; max-width:none; margin:1.2rem 0 0;
  color:var(--muted); font-size:.78rem; letter-spacing:.16em;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  text-transform:uppercase;
  display:flex; flex-wrap:wrap; align-items:center; justify-content:center;
  gap:.15rem .55rem; text-align:center;
}
.platforms-line span{
  color:var(--brass-lo); display:inline-flex; align-items:center;
  margin-left:.1rem;
}
.platforms-line span::before{content:"\00B7"; margin-right:.55rem; opacity:.75}
.platforms-line b{font-weight:400}

/* The plate. A photograph of a light object on a dark page, given a hairline edge and
   a shadow deep enough to lift it off the background. */

.shot{position:relative; margin:clamp(2.2rem,5vw,3.6rem) 0 0; isolation:isolate}
.shot::before{
  content:""; position:absolute; inset:6% 2% -6%; z-index:-1;
  background:radial-gradient(50% 55% at 50% 45%, rgba(201,162,101,.22), transparent 72%);
  filter:blur(28px);
}
.shot .frame{
  position:relative; border-radius:9px; overflow:hidden;
  border:1px solid var(--shot-edge);
  box-shadow:0 50px 90px -30px var(--shot-shadow);
  background:var(--sunken);
}
.shot img{display:block; width:100%; height:auto}

/* Pointing at the instrument turns it over: the frame carries a hairline that warms
   while the other finish is showing, so the change reads as deliberate. */
.shot .frame{transition:border-color .3s var(--ease), box-shadow .3s var(--ease)}
.shot.flipped .frame{border-color:var(--brass-lo); box-shadow:0 50px 90px -30px var(--shot-shadow), 0 0 0 1px var(--brass-lo)}

/* A slow pass of light across the plate every few seconds: the sheen a glass meter
   window throws when the light in the room moves. It sits over the frame and under
   the caption, and takes no pointer events. */
.live .frame::after{
  content:""; position:absolute; inset:0; z-index:3; pointer-events:none;
  background:linear-gradient(104deg,
    transparent 38%, rgba(255,244,220,.09) 47%, rgba(255,244,220,.16) 50%,
    rgba(255,244,220,.09) 53%, transparent 62%);
  transform:translate3d(-130%,0,0); will-change:transform;
  animation:sheen 11s cubic-bezier(.5,0,.5,1) infinite;
}
[data-theme="bright"] .live .frame::after{
  background:linear-gradient(104deg,
    transparent 38%, rgba(255,255,255,.22) 47%, rgba(255,255,255,.38) 50%,
    rgba(255,255,255,.22) 53%, transparent 62%);
}
@keyframes sheen{
  0%,55%{transform:translate3d(-130%,0,0)}
  85%,100%{transform:translate3d(130%,0,0)}
}

/* The lit bezel of the dark plate: a soft warm halo that pulses with the same slow
   breath as the hero, so the instrument looks switched on rather than pasted on. */
.live.ready .frame{animation:plateGlow 9s ease-in-out infinite}
@keyframes plateGlow{
  0%,100%{box-shadow:0 50px 90px -30px var(--shot-shadow), 0 0 0 1px var(--line), 0 0 34px -6px rgba(232,160,70,.10)}
  50%{box-shadow:0 50px 90px -30px var(--shot-shadow), 0 0 0 1px var(--line), 0 0 48px -4px rgba(232,160,70,.22)}
}
[data-theme="bright"] .live.ready .frame{animation:none}
.shot figcaption{
  margin-top:1rem; text-align:center; color:var(--muted);
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.7rem; letter-spacing:.2em; text-transform:uppercase;
}

/* The live panel: the same page the plug-in draws, its needles driven by the site.
   It replaces the plate once it has loaded. Under it sits **the valve**, not the old
   photograph: the stills in assets/panel-*.jpg predate the valve window, and a still
   without the thing the product is named for was the wrong first paint. The valve
   glows there on its own — a slow pulse, then the live panel takes over, whose valve
   glows with the mix. Both finishes, because the plate shows through the site's own
   tokens. */
.live .frame{aspect-ratio:1040/620}
.live .plate-img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}
.valve-teaser{
  position:absolute; inset:0; display:grid; place-items:center; overflow:hidden;
  /* The plate, in the site's own finish: paper-bright in the bright theme, near-black
   * in the dark one. The valve sits in a **bore** — a dark window set into the plate —
   * because that is what it is, and because the photograph is composited with `screen`,
   * which needs something dark behind it. */
  background:linear-gradient(180deg, var(--carbon) 0%, var(--sunken) 60%, var(--void) 100%);
  isolation:isolate;
}
.valve-teaser .bore{
  position:relative; height:96%; aspect-ratio:9/16; max-width:46%;
  display:grid; place-items:center; border-radius:10px;
  background:
    radial-gradient(46% 34% at 50% 60%, rgba(255,180,80,.20), rgba(255,150,50,0) 74%),
    linear-gradient(180deg,#171008 0%, #0a0806 55%, #171008 100%);
  box-shadow:
    inset 0 12px 26px rgba(0,0,0,.9), inset 0 -8px 20px rgba(0,0,0,.75),
    0 0 0 2px var(--brass-lo), 0 0 0 3px rgba(0,0,0,.35),
    0 30px 70px rgba(0,0,0,.55);
}
.valve-teaser .bore::before{
  content:""; position:absolute; width:92%; aspect-ratio:1; border-radius:50%;
  pointer-events:none;
  background:radial-gradient(circle, rgba(255,196,110,.55), rgba(255,150,50,.16) 45%, rgba(255,150,50,0) 72%);
  animation:valve-breathe 6.4s ease-in-out infinite;
}
.valve-teaser img{
  position:relative; z-index:1; height:88%; width:auto; max-width:94%;
  mix-blend-mode:screen;
  filter:brightness(1.02) saturate(1.05);
}
.valve-teaser .teaser-name{
  position:absolute; bottom:5%; left:0; right:0; text-align:center;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.72rem; letter-spacing:.34em; text-transform:uppercase; color:var(--muted);
}
/* The same rhythm as the plate's own filament: a fast rise, a slow fall, never a
   steady lamp. */
@keyframes valve-breathe{
  0%{opacity:.28; transform:scale(.98)}
  18%{opacity:.95; transform:scale(1.02)}
  44%{opacity:.42; transform:scale(.99)}
  66%{opacity:1; transform:scale(1.03)}
  100%{opacity:.28; transform:scale(.98)}
}
@media (prefers-reduced-motion:reduce){
  .valve-teaser .bore::before{animation:none; opacity:.85}
}
.live iframe{
  position:absolute; left:0; top:0; width:1040px; height:620px; border:0;
  transform-origin:0 0; pointer-events:none; opacity:0;
  transition:opacity .5s var(--ease);
}
.live.ready iframe{opacity:1}
.live.ready .plate-img{opacity:0; transition:opacity .5s var(--ease)}
.live .frame > img.plate-img{transition:opacity .5s var(--ease)}

@media (max-width:760px){
  .live .scroll{overflow-x:auto; -webkit-overflow-scrolling:touch; scrollbar-width:none;
    -webkit-mask-image:linear-gradient(90deg,#000 88%,transparent);
    mask-image:linear-gradient(90deg,#000 88%,transparent)}
  .live .scroll::-webkit-scrollbar{display:none}
  .live .frame{min-width:620px}
}

/* --- hear it: the A/B player ---------------------------------------------------
 *
 * One track, two files. The card shows the settings that made the take and the
 * measurements that came back, so a listener can tell what they are judging. The
 * waveform is the bypass take's peaks, drawn from a table the build wrote into the
 * page — no decoding, no canvas fetch, and it is there before anything is pressed. */

.ab-how{
  display:grid; grid-template-columns:repeat(4,1fr); gap:1px; margin:0 0 2rem;
  border:1px solid var(--line); border-radius:10px; overflow:hidden;
  background:var(--line);
}
.ab-how > div{background:var(--coal); padding:1rem 1.15rem}
.ab-how b{display:block; font-size:.95rem; color:var(--ivory)}
.ab-how span{display:block; margin-top:.25rem; font-size:.85rem; color:var(--muted)}
@media (max-width:980px){.ab-how{grid-template-columns:repeat(2,1fr)}}
@media (max-width:640px){.ab-how{grid-template-columns:1fr}}

.ab-grid{display:grid; gap:1.15rem}
.ab-card{
  border:1px solid var(--line); border-radius:12px; background:var(--carbon);
  padding:1.15rem 1.25rem 1rem;
}
.ab-card.reveal{opacity:0; transform:translateY(10px)}
.ab-card.reveal.in{opacity:1; transform:none; transition:opacity .6s var(--ease), transform .6s var(--ease)}
.ab-head{display:flex; gap:1rem; align-items:flex-start; justify-content:space-between; flex-wrap:wrap}
.ab-head h2{margin:0; font-size:1.15rem}
.ab-set{margin:.35rem 0 0; font-size:.78rem; color:var(--muted);
  font-family:ui-monospace,"Cascadia Mono",Menlo,monospace}
.ab-facts{display:flex; gap:1.1rem; flex-wrap:wrap; font-size:.78rem; color:var(--muted)}
.ab-facts b{display:block; color:var(--brass-hi); font-size:.95rem; font-weight:600}
.ab-note{margin:.7rem 0 0; font-size:.9rem; color:var(--dim); max-width:70ch}

/* The settings a take was made with, as the panel's controls: label above,
   value below, one cell each, so a reader can read it as a setting and copy it. */
.ab-settings{
  display:grid; grid-template-columns:repeat(5,minmax(0,1fr)); gap:1px; margin:.85rem 0 0;
  border:1px solid var(--line); border-radius:8px; overflow:hidden; background:var(--line);
}
.ab-settings > div{background:var(--sunken); padding:.5rem .55rem .55rem; min-width:0}
.ab-settings dt{
  font-size:.6rem; letter-spacing:.16em; text-transform:uppercase; color:var(--muted);
  white-space:nowrap; overflow:hidden; text-overflow:ellipsis;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
}
.ab-settings dd{
  margin:.22rem 0 0; font-size:.92rem; color:var(--ivory); font-weight:600;
  font-variant-numeric:tabular-nums; white-space:nowrap; overflow:hidden; text-overflow:ellipsis;
}
@media (max-width:900px){.ab-settings{grid-template-columns:repeat(5,minmax(0,1fr))}}
@media (max-width:760px){.ab-settings{grid-template-columns:repeat(3,minmax(0,1fr))}}
@media (max-width:520px){.ab-settings{grid-template-columns:repeat(2,minmax(0,1fr))}}
/* A test render says so, in the card, where it cannot be missed. */
.ab-placeholder{
  margin:0 0 .8rem; padding:.6rem .75rem; border-radius:8px; font-size:.85rem;
  border:1px solid rgba(232,180,75,.5); background:rgba(232,180,75,.1); color:#f0dfb8;
}
[data-theme="bright"] .ab-placeholder{
  border-color:rgba(150,105,20,.45); background:rgba(150,105,20,.08); color:#5a4413;
}
.ab-placeholder b{color:#ffd9a0}
[data-theme="bright"] .ab-placeholder b{color:#4a3508}

.ab-player{
  display:flex; align-items:center; gap:.9rem; margin-top:.95rem;
  padding:.7rem .8rem; border:1px solid var(--line); border-radius:10px;
  background:var(--sunken);
}
.ab-play{
  flex:none; width:42px; height:42px; border-radius:50%; cursor:pointer;
  border:1px solid var(--brass-lo); background:rgba(201,162,101,.12); color:var(--brass-hi);
  display:grid; place-items:center; transition:background .15s var(--ease), color .15s var(--ease);
}
.ab-play:hover{background:var(--brass); color:var(--on-brass)}
.ab-play svg{width:18px; height:18px}
.ab-play .ico-pause{display:none}
.ab-play[aria-pressed="true"] .ico-play{display:none}
.ab-play[aria-pressed="true"] .ico-pause{display:block}

.ab-track{position:relative; flex:1 1 auto; min-width:0; height:64px; cursor:pointer}
.ab-wave{position:absolute; inset:0; width:100%; height:100%; display:block}
.ab-cursor{
  position:absolute; top:0; bottom:0; left:0; width:2px; background:var(--brass-hi);
  box-shadow:0 0 8px rgba(232,196,139,.8); transform:translateX(-1px); pointer-events:none;
  will-change:transform;
}
.ab-side{flex:none; display:flex; flex-direction:column; gap:.35rem; align-items:flex-end}
.ab-switch{display:flex; border:1px solid var(--line-2); border-radius:8px; overflow:hidden}
.ab-switch button{
  font:inherit; font-size:.72rem; letter-spacing:.1em; text-transform:uppercase;
  padding:.42rem .7rem; border:0; background:transparent; color:var(--dim); cursor:pointer;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  transition:background .15s var(--ease), color .15s var(--ease);
}
.ab-switch button[aria-pressed="true"]{background:var(--brass); color:var(--on-brass); font-weight:600}
.ab-switch button:hover:not([aria-pressed="true"]){background:rgba(201,162,101,.14); color:var(--ivory)}
.ab-meta{font-size:.72rem; color:var(--muted); font-variant-numeric:tabular-nums}
.ab-meta span{color:var(--ivory)}

.ab-foot{display:flex; align-items:center; gap:1rem; margin-top:.75rem; flex-wrap:wrap}
.ab-blind{
  display:inline-flex; align-items:center; gap:.45rem; cursor:pointer;
  font:inherit; font-size:.72rem; letter-spacing:.1em; text-transform:uppercase;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  padding:.42rem .7rem; border-radius:8px; border:1px dashed var(--line-2);
  background:transparent; color:var(--dim);
}
.ab-blind[aria-pressed="true"]{border-style:solid; border-color:var(--brass-lo);
  color:var(--ivory); background:rgba(201,162,101,.12)}
.ab-hint{margin:0; font-size:.78rem; color:var(--muted); max-width:56ch}
.ab-noscript{position:absolute; inset:0; display:grid; place-items:center; font-size:.8rem; color:var(--muted)}

/* **Blind.** The switch is drawn as a single control that says "A / B" and nothing
   else, so the listener cannot tell which take is which until they press Reveal. */
.ab-player[data-blind="true"] .ab-switch button{min-width:64px}
.ab-player[data-blind="true"] .ab-switch button[aria-pressed="true"]{background:var(--raise); color:var(--ivory)}
.ab-reveal{margin-left:auto; font-size:.72rem; color:var(--brass); cursor:pointer;
  background:none; border:0; text-decoration:underline; font-family:inherit}

.ab-empty{margin-top:1.4rem; display:grid; gap:.9rem; opacity:.5}
.ab-empty-row{display:flex; align-items:center; gap:1rem; padding:.7rem .8rem;
  border:1px dashed var(--line-2); border-radius:10px}
.ab-empty-row span{width:42px; height:42px; border-radius:50%; background:var(--line)}
.ab-empty-row i{flex:1; height:10px; border-radius:5px; background:var(--line)}

/* --- an inner page's head ------------------------------------------------------
   Buy, changelog, contact and the legal pages open with the same short head: a kicker,
   one sentence, then the content. */

.page-hero{position:relative; overflow:hidden; padding:clamp(2.2rem,5vw,3.6rem) 0 clamp(1.4rem,3vw,2.2rem)}
/* The product's own badge on a page that is about buying it. */
.page-mark{
  display:block; width:72px; height:72px; margin:0 0 1rem;
  border-radius:16px; border:1px solid var(--line-2);
  box-shadow:0 14px 30px -14px rgba(0,0,0,.65);
}
.page-hero::before{
  content:""; position:absolute; inset:0 -10% auto; height:120%; pointer-events:none;
  background:radial-gradient(60% 70% at 20% 0%, rgba(201,162,101,.1), transparent 70%);
}
.page-hero .wrap{position:relative}
.page-hero h1{font-size:clamp(1.9rem,4.4vw,3rem); max-width:22ch}
.page-hero .lead{margin-top:1rem; max-width:52ch}
.page-hero .kicker{margin-bottom:.8rem}

/* --- the measured strip ------------------------------------------------------ */

.facts{
  display:grid; grid-template-columns:repeat(3,1fr);
  margin:clamp(2.4rem,5vw,3.4rem) 0 0;
  border-top:1px solid var(--line); border-bottom:1px solid var(--line);
  background:linear-gradient(180deg,rgba(255,255,255,.028),transparent);
}
@media (max-width:700px){.facts{grid-template-columns:1fr}}
.fact{padding:1.5rem clamp(1rem,3vw,1.8rem); border-right:1px solid var(--line)}
.fact:last-child{border-right:0}
@media (max-width:700px){
  .fact{border-right:0; border-bottom:1px solid var(--line)}
  .fact:last-child{border-bottom:0}
}
.fact .big{
  display:flex; align-items:baseline; gap:.3rem; line-height:1;
  font-family:"Bahnschrift","DIN Alternate","Roboto Condensed","Arial Narrow",system-ui,sans-serif;
  font-size:clamp(1.7rem,3vw,2.2rem); font-weight:600; color:var(--brass-hi);
  letter-spacing:.01em;
}
.fact .big .arrow,.fact .big .unit{font-size:.95rem; color:var(--muted); font-weight:500}
.fact .cap{
  margin-top:.6rem; color:var(--dim); font-size:.82rem; line-height:1.45; max-width:32ch;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  letter-spacing:.03em;
}

/* --- the page body ----------------------------------------------------------- */

main{padding:0 0 clamp(3rem,7vw,5.5rem)}
section{padding:clamp(3rem,6vw,4.6rem) 0 0}
section + section{padding-top:clamp(2.4rem,5vw,3.6rem)}
.band-rule{border-top:1px solid var(--line); margin-top:clamp(2.4rem,5vw,4rem)}

.kicker{
  display:flex; align-items:baseline; gap:.8rem; margin:0 0 1.1rem;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.7rem; letter-spacing:.26em; text-transform:uppercase; color:var(--brass);
}
.kicker .n{color:var(--brass-lo); letter-spacing:.1em}
h2{
  margin:0 0 1.1rem; color:var(--ivory); font-weight:600; letter-spacing:-.002em;
  font-family:"Bahnschrift","DIN Alternate","Roboto Condensed","Arial Narrow",system-ui,sans-serif;
  font-size:clamp(1.45rem,3.2vw,2.15rem); line-height:1.1; max-width:24ch;
}
h3{
  margin:0 0 .4rem; color:var(--ivory);
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.78rem; letter-spacing:.18em; text-transform:uppercase; font-weight:600;
}
p{max-width:62ch; color:var(--dim); margin:0 0 1rem}
p strong{color:var(--ivory); font-weight:600}
.lead{font-size:1.08rem; color:var(--dim)}
.split{display:grid; grid-template-columns:1.05fr .95fr; gap:clamp(1.6rem,4vw,3.4rem); align-items:start}
@media (max-width:880px){.split{grid-template-columns:1fr; gap:1.6rem}}

dl.specs{margin:0; display:grid; gap:0; border-top:1px solid var(--line)}
dl.specs div{
  display:grid; grid-template-columns:9.5rem 1fr; gap:1rem;
  padding:.8rem 0; border-bottom:1px solid var(--line);
}
dl.specs dt{
  color:var(--muted); font-size:.7rem; letter-spacing:.16em; text-transform:uppercase;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif; padding-top:.2rem;
}
dl.specs dd{margin:0; color:var(--ivory); font-size:.95rem}
@media (max-width:520px){dl.specs div{grid-template-columns:1fr; gap:.2rem}}

.spec-grid{
  display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:1px;
  background:var(--line); border:1px solid var(--line); border-radius:10px; overflow:hidden;
  margin-top:1.4rem;
}
@media (max-width:760px){.spec-grid{grid-template-columns:1fr}}
@media (min-width:761px){.spec-grid.five > .spec:last-child{grid-column:1/-1}}
.spec{background:var(--coal); padding:1.15rem 1.35rem; transition:background .18s var(--ease)}
.spec:hover{background:var(--carbon)}
.spec h3{color:var(--brass-hi); font-size:.72rem; letter-spacing:.18em}
.spec p{margin:0; font-size:.9rem; line-height:1.55; max-width:none}

.chips{display:flex; flex-wrap:wrap; gap:.45rem; margin:0 0 1.6rem}
.chip{
  border:1px solid var(--line-2); border-radius:999px; padding:.32rem .8rem;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.72rem; letter-spacing:.12em; text-transform:uppercase; color:var(--ivory);
  background:rgba(255,255,255,.025);
}
.chip.ref{border-color:var(--brass-lo); color:var(--brass-hi); background:rgba(201,162,101,.1)}

.grid-3{display:grid; grid-template-columns:repeat(3,minmax(0,1fr)); gap:1rem; margin-top:1.4rem}
@media (max-width:820px){.grid-3{grid-template-columns:1fr}}
.card{
  position:relative; padding:1.35rem 1.4rem; border:1px solid var(--line); border-radius:10px;
  background:linear-gradient(180deg,var(--carbon),var(--coal));
  transition:transform .2s var(--ease),border-color .2s var(--ease),box-shadow .2s var(--ease);
}
.card:hover{transform:translateY(-3px); border-color:var(--brass-lo); box-shadow:0 20px 40px -24px rgba(0,0,0,.9)}
.card .tags{display:flex; flex-wrap:wrap; gap:.35rem; margin-top:.9rem}
.card .tags span{
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.64rem; letter-spacing:.14em; text-transform:uppercase; color:var(--muted);
  border:1px solid var(--line); border-radius:4px; padding:.14rem .45rem;
}
.card p{margin:0; font-size:.9rem}

.note{
  border-left:2px solid var(--brass-lo); padding:.15rem 0 .15rem 1.1rem;
  color:var(--muted); font-size:.92rem; max-width:62ch;
}

/* --- installing: one line per step, one row per folder -------------------
 *
 * Installation read as a paragraph is a paragraph nobody follows: three actions and
 * six paths in one block of prose. Each step is a line of its own, and each path is a
 * row with its platform on the left and the folder on the right, so a reader can find
 * their own line and copy exactly the string that is on it.
 */
.steps{
  counter-reset:step; list-style:none; margin:1rem 0 0; padding:0; max-width:66ch;
}
.steps li{
  counter-increment:step; position:relative; margin:0 0 .6rem; padding:.1rem 0 .1rem 2.35rem;
  font-size:.98rem; line-height:1.55; color:var(--dim);
}
.steps li::before{
  content:counter(step); position:absolute; left:0; top:.05rem;
  width:1.55rem; height:1.55rem; border-radius:50%;
  display:grid; place-items:center;
  border:1px solid var(--brass-lo); color:var(--brass-hi);
  font-size:.78rem; font-variant-numeric:tabular-nums;
}
.steps li b{color:var(--ivory); font-weight:600}
.steps-lead{margin:1.25rem 0 .55rem; color:var(--dim)}

.paths{margin:.35rem 0 1rem; max-width:66ch}
.paths > div{
  display:grid; grid-template-columns:11.5rem minmax(0,1fr); gap:.6rem;
  padding:.42rem 0; border-bottom:1px solid var(--line);
}
.paths > div:first-child{border-top:1px solid var(--line)}
.paths dt{
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.72rem; letter-spacing:.12em; text-transform:uppercase; color:var(--muted);
  padding-top:.12rem;
}
.paths dd{margin:0; min-width:0}
.paths dd code{
  display:block; overflow-wrap:anywhere;
  font-size:.82rem; color:var(--ivory);
  background:var(--sunken); border:1px solid var(--line); border-radius:4px;
  padding:.2rem .45rem;
}
@media (max-width:560px){
  .paths > div{grid-template-columns:1fr; gap:.2rem}
}
.price-big{
  font-family:"Bahnschrift","DIN Alternate","Roboto Condensed","Arial Narrow",system-ui,sans-serif;
  font-size:clamp(2rem,4vw,2.8rem); font-weight:600; color:var(--brass-hi); line-height:1;
}
.price-big small{font-size:.8rem; color:var(--muted); letter-spacing:.1em; margin-left:.5rem}

/* --- tables ------------------------------------------------------------------ */

table{
  width:100%; border-collapse:collapse; margin:1.3rem 0 0;
  font-size:.9rem;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
}
th,td{text-align:left; padding:.75rem .7rem; border-bottom:1px solid var(--line); vertical-align:top}
th{font-weight:600; letter-spacing:.14em; text-transform:uppercase; font-size:.66rem; color:var(--muted)}
td{color:var(--ivory)}
tbody tr{transition:background .15s var(--ease)}
tbody tr:hover{background:rgba(255,255,255,.025)}
td.hash{
  font-family:ui-monospace,"Cascadia Mono",Menlo,monospace; font-size:.7rem;
  color:var(--muted); word-break:break-all;
}
table.kv td:first-child{
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  letter-spacing:.06em; white-space:nowrap; color:var(--brass-hi);
}
@media (min-width:700px){table.kv th:first-child,table.kv td:first-child{width:10.5rem}}
a.dl{
  display:inline-block; padding:.34rem .8rem; border:1px solid var(--brass-lo);
  color:var(--brass-hi); text-decoration:none; border-radius:6px; font-size:.74rem;
  letter-spacing:.08em; text-transform:uppercase;
  transition:background .16s var(--ease),color .16s var(--ease),border-color .16s var(--ease);
}
a.dl:hover,a.dl:focus{background:var(--brass); color:var(--on-brass); border-color:var(--brass)}
.empty{
  padding:1.6rem; border:1px dashed var(--line-2); border-radius:8px; color:var(--muted);
  font-size:.9rem;
}
code{
  font-family:ui-monospace,"Cascadia Mono",Menlo,monospace; font-size:.86em;
  background:rgba(255,255,255,.06); padding:.12em .4em; border-radius:4px; color:var(--ivory);
}

/* --- the shop ----------------------------------------------------------------
   The buy page is the NikVerb page: an order panel, then the crypto transfer. The
   classes keep NikVerb's names so the two shops can be read against each other. */

.shop{display:grid; grid-template-columns:1.15fr .85fr; gap:1.1rem; align-items:start; margin-top:1.6rem}
@media (max-width:880px){.shop{grid-template-columns:1fr}}
.panel{
  border:1px solid var(--line); border-radius:12px; padding:1.5rem 1.6rem;
  background:linear-gradient(180deg,var(--carbon),var(--coal));
}
.shop-panel h2{font-size:1.15rem; margin-bottom:.9rem; max-width:none}
.field{display:block; margin:0 0 1rem}
.field > span, .field-l{
  display:block; margin-bottom:.35rem; color:var(--muted); font-size:.68rem;
  letter-spacing:.18em; text-transform:uppercase;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
}
.input, select.input, textarea.input{
  width:100%; padding:.65rem .75rem; border-radius:7px; font:inherit; font-size:.95rem;
  border:1px solid var(--line-2); background:var(--sunken); color:var(--ivory);
}
.input:focus{outline:none; border-color:var(--brass-lo); box-shadow:0 0 0 3px rgba(201,162,101,.14)}
textarea.input{min-height:8rem; resize:vertical}
.order-sum{border-bottom:1px solid var(--line); padding-bottom:1rem; margin-bottom:1.2rem}
.order-sum .ln{display:flex; justify-content:space-between; gap:1rem; padding:.3rem 0; color:var(--dim)}
.order-sum .ln b{color:var(--ivory)}
.order-sum .total{border-top:1px solid var(--line); margin-top:.5rem; padding-top:.7rem; font-size:1.05rem}
.order-sum .total b{color:var(--brass-hi); font-size:1.35rem}
.note-ok{color:var(--ok)}

.checks{list-style:none; margin:.6rem 0 0; padding:0; display:grid; gap:.45rem}
.checks li{position:relative; padding-left:1.5rem; color:var(--dim); font-size:.92rem}
.checks li::before{
  content:"✓"; position:absolute; left:0; top:0; color:var(--brass); font-weight:700;
}

.crypto-sec{margin-top:1.1rem}
.coins{display:grid; grid-template-columns:repeat(3,minmax(0,1fr)); gap:.5rem; margin:1.2rem 0}
@media (max-width:700px){.coins{grid-template-columns:repeat(2,minmax(0,1fr))}}
.coins label{cursor:pointer}
.coins input{position:absolute; opacity:0; pointer-events:none}
.coins .opt{
  display:flex; align-items:center; gap:.55rem; padding:.55rem .7rem; border-radius:8px;
  border:1px solid var(--line-2); background:rgba(255,255,255,.02);
  transition:border-color .15s var(--ease),background .15s var(--ease);
  font-size:.86rem;
}
.coins .opt svg{width:22px;height:22px;flex:none}
.coins .opt b{font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  letter-spacing:.06em; font-weight:600}
.coins .opt span{display:block; color:var(--muted); font-size:.7rem; line-height:1.2}
.coins input:checked + .opt{border-color:var(--brass); background:rgba(201,162,101,.12)}
.coins input:focus-visible + .opt{outline:2px solid var(--brass); outline-offset:2px}

.crypto-grid{display:grid; grid-template-columns:1.25fr .75fr; gap:1.4rem; align-items:start}
@media (max-width:820px){.crypto-grid{grid-template-columns:1fr}}
.cfield{margin:0 0 1rem}
.crypto-amount{
  font-family:"Bahnschrift","DIN Alternate","Roboto Condensed","Arial Narrow",system-ui,sans-serif;
  font-size:1.6rem; font-weight:600; color:var(--brass-hi); line-height:1.2;
  word-break:break-all;
}
.addr{display:flex; gap:.5rem; align-items:stretch}
.addr code{
  flex:1; min-width:0; padding:.55rem .65rem; font-size:.74rem; line-height:1.45;
  word-break:break-all; background:var(--sunken); border:1px solid var(--line-2); border-radius:7px;
}
.qr{aspect-ratio:1/1; max-width:260px; justify-self:center; align-self:center;
  padding:12px; background:#f4efe2; border-radius:10px; border:1px solid var(--line-2)}
.qr svg{display:block; width:100%; height:100%}
.qr:empty{display:none}
.warn-box{
  margin:.8rem 0; padding:.7rem .85rem; border-radius:8px; font-size:.86rem;
  border:1px solid rgba(201,162,101,.4); background:rgba(201,162,101,.08); color:var(--dim);
}
.warn-box.ok{border-color:rgba(159,192,127,.5); background:rgba(159,192,127,.1); color:#d8e6c9}
.warn-box.bad{border-color:rgba(229,154,143,.5); background:rgba(229,154,143,.1); color:#f2d3ce}
.warn-box[hidden]{display:none}
.steps{margin:.6rem 0 0; padding-left:1.2rem; color:var(--dim); font-size:.92rem}
.steps li{margin:.35rem 0}
.btn-row{display:flex; gap:.7rem; flex-wrap:wrap; margin-top:1rem}
button.btn{font:inherit}
.btn-block{width:100%; justify-content:center}
[aria-busy="true"]{opacity:.6; pointer-events:none}

.faq{display:grid; gap:0; border-top:1px solid var(--line); margin-top:1rem}
.faq details{border-bottom:1px solid var(--line)}
.faq summary{
  cursor:pointer; padding:.9rem 0; color:var(--ivory); font-weight:600; font-size:.95rem;
  list-style:none;
}
.faq summary::-webkit-details-marker{display:none}
.faq summary::before{content:"＋"; color:var(--brass); margin-right:.7rem; font-weight:400}
.faq details[open] summary::before{content:"−"}
.faq p{margin:.2rem 0 1rem; font-size:.92rem}

.social-band{
  display:flex; justify-content:space-between; gap:1.6rem; align-items:center; flex-wrap:wrap;
  margin-top:2.2rem; padding:1.5rem 1.6rem; border:1px solid var(--line); border-radius:12px;
  background:linear-gradient(180deg,rgba(201,162,101,.08),transparent);
}
.social-band p{margin:0; font-size:.92rem}
.social-links{display:flex; gap:.6rem; flex-wrap:wrap}

/* --- contact ---------------------------------------------------------------- */

.contact-grid{display:grid; grid-template-columns:1.1fr .9fr; gap:clamp(1.6rem,4vw,3rem); align-items:start}
@media (max-width:880px){.contact-grid{grid-template-columns:1fr}}
.contact-aside{display:grid; gap:1rem}
.contact-aside .panel{padding:1.2rem 1.35rem}
.contact-aside h3{margin-bottom:.5rem}
.contact-aside p{font-size:.9rem; margin:0 0 .6rem}
/* **Plain links only.** This rule is more specific than `.btn-primary`, so when it was
 * written for `a` it also caught the buttons in the sidebar and painted a gold label
 * on a gold button. A button carries its own ink; only a bare link takes the brass. */
.contact-aside a:not(.btn){color:var(--brass-hi); text-decoration:none}
.contact-aside a:not(.btn):hover{text-decoration:underline}
.contact-aside .btn-primary{color:var(--on-brass)}
.contact-aside .btn-primary:hover{text-decoration:none}
.contact-aside .btn-ghost{color:var(--ivory)}
.subject-preview{
  font-family:ui-monospace,"Cascadia Mono",Menlo,monospace; font-size:.76rem;
  color:var(--muted); background:rgba(255,255,255,.03); border:1px dashed var(--line-2);
  border-radius:6px; padding:.5rem .65rem; margin:.4rem 0 1rem; word-break:break-all;
}
.hp{position:absolute; left:-9999px; width:1px; height:1px; overflow:hidden}

/* --- changelog --------------------------------------------------------------- */

.changelog{display:grid; gap:1.1rem}
.release{
  border:1px solid var(--line); border-radius:12px; padding:1.35rem 1.5rem;
  background:linear-gradient(180deg,var(--carbon),var(--coal));
}
.release.latest{border-color:var(--brass-lo); box-shadow:0 20px 50px -30px rgba(201,162,101,.5)}
.rel-tag{
  display:inline-block; margin-bottom:.6rem; padding:.16rem .5rem; border-radius:4px;
  background:var(--brass); color:var(--on-brass); font-size:.6rem; font-weight:700;
  letter-spacing:.18em; text-transform:uppercase;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
}
.rel-head{display:flex; align-items:baseline; justify-content:space-between; gap:1rem; flex-wrap:wrap}
.rel-head h3{font-size:1.05rem; letter-spacing:.02em; text-transform:none; color:var(--ivory)}
.rel-date{color:var(--muted); font-size:.78rem}
.release ul{margin:.6rem 0 0; padding-left:1.1rem; color:var(--dim); font-size:.92rem}
.release li{margin:.3rem 0}
.rel-sub{
  margin:1rem 0 .3rem; color:var(--brass); font-size:.66rem; letter-spacing:.2em;
  text-transform:uppercase;
}
.builds{border:1px solid var(--line); border-radius:12px; padding:1.1rem 1.4rem}
.builds-h{margin-bottom:.6rem; color:var(--muted); font-size:.66rem}
.build-row{
  display:grid; grid-template-columns:12rem 9rem 1fr; gap:1rem; padding:.5rem 0;
  border-top:1px solid var(--line); font-size:.84rem; color:var(--dim);
}
@media (max-width:700px){.build-row{grid-template-columns:1fr; gap:.15rem}}
.build-row b{color:var(--ivory); font-weight:600}
.build-row em{font-style:normal}
.ver-hero{display:flex; align-items:center; gap:1rem; flex-wrap:wrap; margin-top:1.2rem}
.ver-badge{display:inline-flex; align-items:baseline; gap:.5rem;
  border:1px solid var(--brass-lo); border-radius:999px; padding:.3rem .9rem}
.ver-badge .v{font-family:"Bahnschrift",system-ui,sans-serif; color:var(--brass-hi); font-weight:600}
.ver-badge .d{font-size:.68rem; letter-spacing:.16em; text-transform:uppercase; color:var(--muted)}

/* --- legal pages -------------------------------------------------------------- */

.legal{max-width:46rem}
.legal h2{max-width:none; margin-top:2.2rem}
.legal h2:first-of-type{margin-top:0}
.legal p, .legal li{color:var(--dim)}
.legal ul{padding-left:1.1rem; margin:0 0 1rem}
.legal li{margin:.4rem 0}
.legal .updated{
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.7rem; letter-spacing:.18em; text-transform:uppercase; color:var(--muted);
  margin-bottom:2rem;
}

/* --- the entrance ------------------------------------------------------------- */

.reveal{opacity:0; transform:translateY(16px); transition:opacity .6s var(--ease),transform .6s var(--ease)}
.reveal.in{opacity:1; transform:none}
.reveal-d1{transition-delay:.06s}
.reveal-d2{transition-delay:.12s}
.reveal-d3{transition-delay:.18s}

/* --- footer ------------------------------------------------------------------- */

footer{
  border-top:1px solid var(--line); padding:clamp(2rem,4vw,3rem) 0 3rem;
  background:linear-gradient(180deg,transparent,rgba(255,255,255,.02));
  font-size:.84rem; color:var(--muted);
}
.foot{display:grid; grid-template-columns:1.4fr 1fr 1fr 1fr; gap:2rem}
@media (max-width:760px){.foot{grid-template-columns:1fr 1fr; gap:1.4rem}}
.foot h3{color:var(--muted); font-size:.66rem; letter-spacing:.2em; margin-bottom:.7rem}
.foot a{color:var(--dim); text-decoration:none; transition:color .15s var(--ease)}
.foot a:hover{color:var(--brass-hi)}
.foot ul{list-style:none; margin:0; padding:0; display:grid; gap:.45rem}
.foot .copy{grid-column:1/-1; border-top:1px solid var(--line); padding-top:1.2rem; color:var(--muted); font-size:.78rem}
.foot .copy p{margin:0; max-width:62ch; color:var(--muted)}

/* --- nobody asked for motion -------------------------------------------------- */

@media (prefers-reduced-motion:reduce){
  *,*::before,*::after{
    animation-duration:.001ms!important; animation-iteration-count:1!important;
    transition-duration:.001ms!important; scroll-behavior:auto!important;
  }
  .reveal{opacity:1; transform:none}
}
"""

# --------------------------------------------------------------------------- script
SCRIPT = r"""
/* The Variable MU Compressor site.
 *
 * Three jobs, and no framework for any of them:
 *   1. the Our Apps menu closes on an outside click and on Escape (it opens without
 *      JavaScript, because it is a <details>);
 *   2. one entrance per page: elements marked .reveal come in as they are reached;
 *   3. the hero's panel is the real panel page, framed and scaled, with its needles
 *      following a mix. The photograph underneath stays until the frame is ready, so
 *      the hero is a picture even with no JavaScript at all.
 *
 * Under prefers-reduced-motion the needles sit still and nothing fades in.
 */
(function () {
  'use strict';

  var reduced = window.matchMedia &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  /* --- the finish ------------------------------------------------------------ */
  /* The <head> has already applied the saved one; this only presses the switch and
     remembers it. Dark is the room the site is drawn in, so a reader who never
     presses it keeps what the page was designed as. */
  function initTheme() {
    var btn = document.getElementById('theme-btn');
    if (!btn) return;
    function now() { return document.documentElement.dataset.theme === 'bright' ? 'bright' : 'dark'; }
    function apply(t) {
      document.documentElement.dataset.theme = t;
      btn.setAttribute('aria-pressed', String(t === 'bright'));
      btn.title = t === 'bright' ? 'Bright — press for dark' : 'Dark — press for bright';
      // The hero's live plate listens for this and turns over with the page.
      document.dispatchEvent(new CustomEvent('vmu:theme', { detail: { theme: t } }));
    }
    apply(now());
    btn.addEventListener('click', function () {
      var t = now() === 'bright' ? 'dark' : 'bright';
      apply(t);
      try { localStorage.setItem('vmu.site.finish', t); } catch (e) {}
    });
  }

  /* --- the Our Apps menu ---------------------------------------------------- */
  function initApps() {
    var apps = document.querySelector('details.apps');
    if (!apps) return;
    document.addEventListener('click', function (e) {
      if (apps.open && !apps.contains(e.target)) apps.open = false;
    }, true);
    document.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && apps.open) {
        apps.open = false;
        var summary = apps.querySelector('summary');
        if (summary) summary.focus();
      }
    });
  }

  /* --- the entrance --------------------------------------------------------- */
  function initReveal() {
    var els = document.querySelectorAll('.reveal');
    if (reduced || !('IntersectionObserver' in window)) {
      els.forEach(function (el) { el.classList.add('in'); });
      return;
    }
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (!entry.isIntersecting) return;
        entry.target.classList.add('in');
        io.unobserve(entry.target);
      });
    }, { rootMargin: '0px 0px -6% 0px', threshold: 0.05 });
    els.forEach(function (el) { io.observe(el); });
  }

  /* --- the live panel --------------------------------------------------------
   * The frame is the plug-in's own page at 1040x620. It is scaled with a transform,
   * never resized, so the plate's proportions and its type stay exactly as they are
   * in the product. The needles are fed a slow, musical gain reduction: the point is
   * that the instrument reads as working, not that it reads as a test signal. */
  function initLive() {
    var fig = document.querySelector('.live');
    if (!fig) return;
    var frame = fig.querySelector('.frame');
    var iframe = fig.querySelector('iframe');
    if (!frame || !iframe) return;

    function fit() {
      var s = frame.clientWidth / 1040;
      iframe.style.transform = 'scale(' + s + ')';
    }
    window.addEventListener('resize', fit);
    fit();

    /* **The hover.** The plate in the frame is the real panel page, which carries
     * both finishes; pointing at the instrument turns it over to the one the page
     * is not showing, and leaving puts it back. It is a look at the other device,
     * not a second copy of it: the page's own choice is untouched. */
    /* It is a message rather than a poke into the frame's document: the page inside
     * is a document of its own, and postMessage is how one document asks another for
     * something. The panel answers by showing the other of its two finishes for as
     * long as the pointer is on the plate, and putting its own back when it leaves;
     * the reader's saved choice is untouched. */
    function tell(message) {
      try {
        if (iframe.contentWindow) iframe.contentWindow.postMessage(message, '*');
      } catch (e) { /* a frame that refuses messages simply keeps its finish */ }
    }
    var hovering = false;
    // On the figure, not on the frame: the caption belongs to the same object, and a
    // pointer that crosses the frame's hairline should not flicker the plate.
    fig.addEventListener('pointerenter', function () {
      if (hovering) return;
      hovering = true;
      tell({ vmuFinish: 'show' });
      fig.classList.add('flipped');
    });
    fig.addEventListener('pointerleave', function () {
      if (!hovering) return;
      hovering = false;
      tell({ vmuFinish: 'restore' });
      fig.classList.remove('flipped');
    });

    /* **The instrument wears the room's finish.** The page's own theme is sent into the
     * frame on load and again whenever the reader switches, so a dark page shows the
     * dark plate and a bright page shows the bright one — without this the plate would
     * always open on whatever finish it last saved. */
    function tellTheme() {
      tell({ vmuTheme: document.documentElement.dataset.theme === 'bright' ? 'bright' : 'dark' });
    }

    /* **The needles are the frame's own.** It plays a mix by itself when nothing is
     * hosting it (see `demoMix` in the panel); this page only has to uncover it. That
     * is the point: nothing here reaches into another document, so an embedded frame
     * animates whether or not the browser lets the parent script it. */
    /* **Readiness is checked, not assumed.** A `load` listener can miss: the frame is
     * `loading="eager"` and an inline `srcdoc` document can be finished before this
     * script runs, in which case the event has already fired and the photograph would
     * stay on top for ever. So the document is inspected directly as well, and a short
     * poll covers a frame that is still being written. */
    function becomeReady() {
      fit();
      fig.classList.add('ready');
      tellTheme();
    }
    iframe.addEventListener('load', becomeReady);
    var tries = 0;
    var poll = window.setInterval(function () {
      var done = false;
      try { done = !!iframe.contentDocument && iframe.contentDocument.readyState === 'complete'; } catch (e) { done = false; }
      if (done || ++tries > 40) {
        window.clearInterval(poll);
        if (done) becomeReady();
      }
    }, 100);
    // A frame restored from the back/forward cache does not fire `load` again.
    window.addEventListener('pageshow', function (e) {
      if (e.persisted) becomeReady();
    });
    // The reader pressed the sun/moon: the frame follows, and the change is animated
    // so the plate does not blink from one finish to the other.
    document.addEventListener('vmu:theme', function () { tellTheme(); });

    // If the frame never loads, the photograph stays: nothing to do.
  }

  /* --- hear it: one track, two takes -------------------------------------------
   *
   * **Two elements, both playing, one muted.** That is what makes the switch gapless:
   * both files are the same length and were started on the same clock, so swapping
   * which one you hear is a mute change and nothing else — no seek, no re-buffer, no
   * moment of silence to tip the ear off. `currentTime` is copied across before every
   * take so they cannot drift, and the switch keeps the position.
   *
   * The waveform is drawn from the peak table the build wrote into the card: it is
   * there before a byte of audio is fetched, and clicking it seeks.
   */
  function initHear() {
    var cards = document.querySelectorAll('.ab-card[data-mix]');
    if (!cards.length) return;

    Array.prototype.forEach.call(cards, function (card) {
      var player = card.querySelector('.ab-player');
      var playBtn = card.querySelector('[data-role="play"]');
      var wave = card.querySelector('[data-role="wave"]');
      var cursor = card.querySelector('[data-role="cursor"]');
      var clock = card.querySelector('[data-role="clock"]');
      var track = card.querySelector('.ab-track');
      var blindBtn = card.querySelector('[data-role="blind"]');
      var byBtn = card.querySelector('[data-role="bypass"]');
      var onBtn = card.querySelector('[data-role="on"]');
      var takes = {
        bypass: card.querySelector('audio[data-take="bypass"]'),
        on: card.querySelector('audio[data-take="on"]')
      };
      if (!player || !playBtn || !wave || !takes.bypass || !takes.on) return;

      var shown = 'bypass';      // which take is audible
      var blind = false;         // whether the buttons hide which is which
      var duration = 0;
      var hinted = false;
      var peaks = [];
      try { peaks = JSON.parse(card.querySelector('.ab-peaks').textContent) || []; } catch (e) { peaks = []; }

      // --- the waveform ------------------------------------------------------
      var ctx = wave.getContext('2d');
      function draw() {
        var dpr = window.devicePixelRatio || 1;
        var w = wave.clientWidth, h = wave.clientHeight;
        if (!w || !h) return;
        wave.width = Math.round(w * dpr);
        wave.height = Math.round(h * dpr);
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, w, h);

        var css = getComputedStyle(document.documentElement);
        var idle = css.getPropertyValue('--line-2').trim() || 'rgba(255,255,255,.16)';
        var live = css.getPropertyValue('--brass').trim() || '#c9a265';
        var played = css.getPropertyValue('--brass-hi').trim() || '#e8c48b';

        var n = peaks.length || 1;
        var cols = Math.max(40, Math.round(w / 3));
        var mid = h / 2;
        var progress = duration > 0 ? (takes[shown].currentTime / duration) : 0;

        for (var i = 0; i < cols; i++) {
          var v = peaks[Math.min(n - 1, Math.floor(i / cols * n))] / 255;
          var bh = Math.max(1.5, v * (h - 8));
          var x = i * (w / cols);
          var bw = Math.max(1.5, (w / cols) * 0.62);
          ctx.fillStyle = (i / cols) <= progress ? played : idle;
          ctx.fillRect(x, mid - bh / 2, bw, bh);
        }
        // the played part gets a little more weight, which is what makes progress readable
        ctx.fillStyle = live;
        ctx.globalAlpha = 0.18;
        ctx.fillRect(0, 0, w * progress, h);
        ctx.globalAlpha = 1;
      }

      function markCursor() {
        var d = takes[shown].duration;
        var p = d ? takes[shown].currentTime / d : 0;
        cursor.style.transform = 'translateX(' + (p * track.clientWidth) + 'px)';
        ctx && draw();
        var secs = Math.floor(takes[shown].currentTime || 0);
        if (clock) clock.textContent = Math.floor(secs / 60) + ':' + String(secs % 60).padStart(2, '0');
      }

      // --- the switch --------------------------------------------------------
      function show(which) {
        shown = which;
        var t = takes[shown];
        // keep the two takes on the same clock before the swap
        var other = takes[which === 'bypass' ? 'on' : 'bypass'];
        if (other.readyState >= 1 && Math.abs(other.currentTime - t.currentTime) > 0.02) {
          try { other.currentTime = t.currentTime; } catch (e) {}
        }
        takes.bypass.muted = which !== 'bypass';
        takes.on.muted = which !== 'on';
        if (!blind) {
          byBtn.setAttribute('aria-pressed', String(which === 'bypass'));
          onBtn.setAttribute('aria-pressed', String(which === 'on'));
        }
        markCursor();
      }

      function play() {
        var start = takes[shown].currentTime;
        var started = false;
        takePair(function (el) {
          el.muted = el !== takes[shown];
          try { if (el.readyState >= 1) el.currentTime = Math.max(0, start); } catch (e) {}
          var p = el.play();
          if (p && p.then) {
            p.then(function () { if (el === takes[shown]) markPlaying(true); })
              .catch(function () { if (el === takes[shown]) markPlaying(false); });
          } else {
            started = true;
          }
        });
        // **Only the outcome turns the button over.** A browser may refuse `play()` —
        // autoplay policy, no audio device — and a control that shows "pause" over
        // silence is a control that lies. If the promise is refused the button goes
        // back to play, and the hint says why.
        if (started) markPlaying(true);
      }

      function markPlaying(on) {
        playBtn.setAttribute('aria-pressed', String(on));
        if (!on && !hinted) {
          hinted = true;
          var hint = card.querySelector('.ab-hint');
          if (hint) hint.textContent = 'The browser blocked playback. Press play again — it will start now that the page has your interaction.';
        }
      }

      function pause() {
        takePair(function (el) { el.pause(); });
        playBtn.setAttribute('aria-pressed', 'false');
      }

      function takePair(fn) { fn(takes.bypass); fn(takes.on); }

      function loaded() {
        var d = takes.bypass.duration;
        if (isFinite(d) && d > 0) duration = d;
        draw();
      }
      takes.bypass.addEventListener('loadedmetadata', loaded);
      takes.on.addEventListener('loadedmetadata', loaded);

      playBtn.addEventListener('click', function () {
        var playing = playBtn.getAttribute('aria-pressed') === 'true';
        if (playing) { pause(); } else { play(); }
      });

      // One handler each, registered once: the blind mode only changes what the buttons
      // are *called*, never what they do. (Two handlers — one here and one assigned in
      // the blind toggle — would fire `show()` twice per press.)
      byBtn.addEventListener('click', function () { show('bypass'); });
      onBtn.addEventListener('click', function () { show('on'); });

      var labelBy = byBtn.textContent;
      var labelOn = onBtn.textContent;
      var labelBlind = blindBtn.textContent;

      blindBtn.addEventListener('click', function () {
        blind = !blind;
        blindBtn.setAttribute('aria-pressed', String(blind));
        player.dataset.blind = String(blind);
        if (blind) {
          // In a blind test the buttons stop naming the take: they become A and B, and
          // the labels are shuffled, so the answer is not in the markup either.
          var flip = Math.random() < 0.5;
          byBtn.textContent = flip ? 'A' : 'B';
          onBtn.textContent = flip ? 'B' : 'A';
          blindBtn.textContent = 'Reveal';
        } else {
          byBtn.textContent = labelBy;
          onBtn.textContent = labelOn;
          blindBtn.textContent = labelBlind;
          byBtn.setAttribute('aria-pressed', String(shown === 'bypass'));
          onBtn.setAttribute('aria-pressed', String(shown === 'on'));
        }
      });

      track.addEventListener('click', function (e) {
        var r = track.getBoundingClientRect();
        var p = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
        var d = takes.bypass.duration || 0;
        if (d > 0) {
          takePair(function (el) { try { el.currentTime = p * d; } catch (err) {} });
          markCursor();
        }
      });

      // The cursor and the waveform are repainted from one animation frame loop, and
      // only while something is playing: an idle page costs nothing.
      function frame() {
        if (playBtn.getAttribute('aria-pressed') === 'true') {
          // keep the silent take on the same clock, so the switch is always gapless
          var a = takes.bypass, b = takes.on;
          if (a.readyState >= 1 && b.readyState >= 1) {
            var drift = a.currentTime - b.currentTime;
            if (Math.abs(drift) > 0.04) {
              try { (a.muted ? a : b).currentTime = (a.muted ? b : a).currentTime; } catch (err) {}
            }
          }
          markCursor();
          if (a.ended || b.ended) {
            pause();
            takePair(function (el) { try { el.currentTime = 0; } catch (err) {} });
            markCursor();
          }
        }
        window.requestAnimationFrame(frame);
      }
      window.requestAnimationFrame(frame);

      var ro = window.ResizeObserver ? new ResizeObserver(function () { draw(); }) : null;
      if (ro) ro.observe(wave);
      window.addEventListener('vmu:theme', function () { window.setTimeout(draw, 60); });
      window.addEventListener('resize', draw);
      draw();
    });
  }

  function boot() {
    initTheme();
    initApps();
    initReveal();
    initLive();
    initHear();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot, { once: true });
  } else {
    boot();
  }
})();
"""


# --------------------------------------------------------------------------- i18n
#
# **The page is translated by text, not by hand-written keys.** `localize()` walks the
# finished HTML, gives every run of visitor-facing text a key made from the text itself
# (`t` + a short hash), and marks the element (`data-i18n`) or, where the sentence
# carries markup, the element's content (`data-i18n-html`). site.js swaps the text for
# the reader's language. Two consequences, both wanted:
#
#   * a sentence edited in this file changes its key, so its old translation stops
#     being used and `check_i18n` names the string that now needs one - a page can
#     never show a translation of something it no longer says;
#   * a new sentence is visible in English everywhere until it is translated, and the
#     build says how many there are.
#
# Nothing in <script>, <style>, <code>, <pre>, <svg> or the panel's own page is touched:
# those are code, not copy.
_VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
         "param", "source", "track", "wbr"}
_SKIP = {"script", "style", "code", "pre", "kbd", "samp", "svg", "textarea",
         "title", "head"}


def tkey(text: str) -> str:
    return "t" + hashlib.sha1(text.encode("utf-8")).hexdigest()[:9]


def _tag_end(s: str, start: int) -> int:
    """The offset just past the `>` that closes the tag beginning at `start`."""
    i, quote = start + 1, None
    while i < len(s):
        c = s[i]
        if quote:
            if c == quote:
                quote = None
        elif c in "\"'":
            quote = c
        elif c == ">":
            return i + 1
        i += 1
    return len(s)


class _SpanParser(HTMLParser):
    """Element offsets in the source text (HTMLParser only gives line and column)."""

    def __init__(self, data: str):
        super().__init__(convert_charrefs=False)
        self.data = data
        self.lines = [0]
        for m in re.finditer("\n", data):
            self.lines.append(m.end())
        self.spans: list[dict] = []
        self.stack: list[dict] = []
        self.texts: list[dict] = []

    def _at(self) -> int:
        line, col = self.getpos()
        return self.lines[line - 1] + col

    def handle_data(self, data):
        p = self._at()
        self.texts.append({"start": p, "end": p + len(data), "text": data})

    def _open(self, tag: str, selfclose: bool = False) -> None:
        p = self._at()
        e = _tag_end(self.data, p)
        node = {"tag": tag, "start": p, "inner": e, "inner_end": e, "end": e}
        if selfclose or tag in _VOID:
            self.spans.append(node)
        else:
            self.stack.append(node)

    def handle_starttag(self, tag, attrs):
        self._open(tag)

    def handle_startendtag(self, tag, attrs):
        self._open(tag, True)

    def handle_endtag(self, tag):
        p = self._at()
        e = _tag_end(self.data, p)
        for i in range(len(self.stack) - 1, -1, -1):
            if self.stack[i]["tag"] == tag:
                node = self.stack.pop(i)
                del self.stack[i:]
                node["inner_end"] = p
                node["end"] = e
                self.spans.append(node)
                return


def _norm(text: str) -> str:
    # **Entities decoded.** The dictionary is written into site.js and put back with
    # `textContent`, which does not decode anything: left as `&mdash;` the page would
    # print the entity itself. Decoding here means the key, the English and every
    # translation are plain text, and the same string works in both paths.
    return re.sub(r"\s+", " ", html.unescape(text)).strip()


def _has_letters(text: str) -> bool:
    return re.search(r"[A-Za-zÀ-ÖØ-öø-ÿĀ-ž]", text) is not None


def localize(markup: str, used: dict) -> str:
    """Mark every run of visitor-facing text for translation. Returns the markup."""
    spans = _SpanParser(markup)
    spans.feed(markup)
    by_start = {s["start"]: s for s in spans.spans}

    # Ranges that are code, not copy, or already carried by an enclosing element.
    blocked = []
    for s in spans.spans:
        if s["tag"] in _SKIP:
            blocked.append((s["start"], s["end"]))
    for m in re.finditer(r"<!--[\s\S]*?-->", markup):
        blocked.append((m.start(), m.end()))

    def covered(pos, ranges):
        return any(a <= pos < b for a, b in ranges)

    # 1. A sentence that carries markup (a <strong>, an <em>, the valve's <span>) must be
    # translated whole, or the fragments cannot be put back in another language's order.
    # Only a *small* inline container qualifies: an element that holds other blocks (a
    # CTA row, the valve teaser) is a layout, and replacing its content wholesale would
    # take the pictures with it.
    _INLINE_TAGS = ("strong", "em", "b", "i", "a", "span", "small", "sup", "sub",
                    "abbr", "q", "cite", "time", "mark", "u", "s", "code")
    kids_of = {}
    for s in spans.spans:
        kids_of.setdefault(id(s), [])
    ordered = sorted(spans.spans, key=lambda x: x["start"])

    def descendants(s):
        # `>=`, not `>`: a child can begin exactly where the parent's content begins
        # (`<div><b>Same engine</b>…`), and missing it made the parent look as though it
        # had words of its own.
        return [k for k in ordered
                if k["start"] >= s["inner"] and k["end"] <= s["inner_end"] and k is not s]

    html_units = []
    for s in ordered:
        if s["tag"] in _SKIP or s["tag"] in _VOID or s["inner_end"] <= s["inner"]:
            continue
        if covered(s["start"], blocked):
            continue
        content = markup[s["inner"]:s["inner_end"]]
        text = _norm(re.sub(r"<[^>]+>", " ", content))
        if not (30 <= len(text) <= 1600) or not _has_letters(text):
            continue
        kids = descendants(s)
        if not kids or any(k["tag"] not in _INLINE_TAGS + ("br",) for k in kids):
            continue            # a block inside: this is a layout, not a sentence
        # and it must have words of its own: a nav, a row of buttons, a row of
        # label/value pairs are made only of children, and each child is its own string
        direct = _norm(" ".join(
            t["text"] for t in spans.texts
            if s["inner"] <= t["start"] and t["end"] <= s["inner_end"]
            and not any(k["inner"] <= t["start"] < k["inner_end"] for k in kids)))
        if len(direct) < 8 or not _has_letters(direct):
            continue
        if any(k["tag"] == "span" and not _has_letters(markup[k["inner"]:k["inner_end"]])
               for k in kids):
            continue            # a figure split by a span is not a sentence either
        html_units.append(s)

    # innermost only: a paragraph that contains such a sentence is not translated as
    # well, or the same words would be claimed twice.
    accepted = []
    for s in sorted(html_units, key=lambda x: x["start"], reverse=True):
        if any(a["inner"] <= s["start"] and s["end"] <= a["inner_end"] for a in accepted):
            continue
        accepted.append(s)
    html_units = sorted(accepted, key=lambda x: x["start"])

    edits = []
    handled = []
    for s in html_units:
        content = _norm(re.sub(r"\s+", " ", markup[s["inner"]:s["inner_end"]]))
        key = tkey(content)
        used.setdefault(key, content)
        edits.append((s["start"] + 1 + len(s["tag"]),
                      s["start"] + 1 + len(s["tag"]),
                      f' data-i18n-html="{key}"'))
        handled.append((s["inner"], s["inner_end"]))

    # 2. An element whose whole content is one run of text: the attribute goes on the
    # element, so no <span> is added to the layout.
    text_only = []
    for s in spans.spans:
        if s["tag"] in _SKIP or s["tag"] in _VOID or s["inner_end"] <= s["inner"]:
            continue
        if covered(s["start"], blocked) or covered(s["start"], handled):
            continue
        inner = markup[s["inner"]:s["inner_end"]]
        if "<" in inner or not _has_letters(inner):
            continue
        text = _norm(inner)
        if not text:
            continue
        text_only.append((s, text))

    for s, text in text_only:
        key = tkey(text)
        used.setdefault(key, text)
        at = s["start"] + 1 + len(s["tag"])
        edits.append((at, at, f' data-i18n="{key}"'))
        handled.append((s["inner"], s["inner_end"]))

    # 2b. The words that live in an attribute: a field's placeholder, a tooltip, the name
    # a screen reader reads out. Not markup, so the element carries the key and site.js
    # writes the attribute.
    for m in re.finditer(r'<([a-zA-Z][a-zA-Z0-9]*)\b([^>]*?)\s(placeholder|title|aria-label)="([^"]+)"', markup):
        start = m.start()
        if covered(start, blocked):
            continue
        text = _norm(m.group(4))
        if not text or not _has_letters(text):
            continue
        key = tkey(text)
        used.setdefault(key, text)
        # the attribute sits inside the tag, after the tag name
        attr_at = start + 1 + len(m.group(1)) + len(m.group(2))
        edits.append((attr_at, attr_at, f' data-i18n-{m.group(3)}="{key}"'))

    # 3. What is left is a fragment inside a mixed element (a label beside a number, the
    # tail of a sentence made of links). Wrapped in a span, which is inline everywhere
    # the site uses text.
    for m in re.finditer(r">([^<>]+)<", markup):
        if not _has_letters(m.group(1)) or not m.group(1).strip():
            continue
        pos = m.start(1)
        if covered(pos, handled) or covered(pos, blocked):
            continue
        raw = m.group(1)
        lead = raw[:len(raw) - len(raw.lstrip())]
        trail = raw[len(raw.rstrip()):]
        text = _norm(raw)
        key = tkey(text)
        used.setdefault(key, text)
        edits.append((m.start(1), m.end(1),
                      f"{lead}<span data-i18n=\"{key}\">{text}</span>{trail}"))

    for start, end, new in sorted(edits, key=lambda e: (e[0], e[1]), reverse=True):
        markup = markup[:start] + new + markup[end:]
    return markup


def i18n_script() -> str:
    """The picker and the swap, appended to site.js with the dictionaries inlined.

    Inlined on purpose: the page already loads one script, and a second request for
    what is a few dozen kilobytes of text would only delay the first paint in the
    reader's language.
    """
    tr = load_translations()
    # **One file per language.** English is in the page already, so site.js carries
    # only the English text (to put back when the reader returns to it) and fetches a
    # language's dictionary the first time it is chosen: nine languages inline would
    # be half a megabyte for every visitor, most of whom read one.
    english = {key: en for key, en in USED.items()}
    (DIST / "lang").mkdir(parents=True, exist_ok=True)
    for code in LANG_CODES[1:]:
        table = {key: (tr.get(en, {}).get(code) or en) for key, en in USED.items()}
        (DIST / "lang" / f"{code}.json").write_text(
            json.dumps(table, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    langs = [{"code": c, "native": n, "rtl": c in RTL_LANGS} for c, n in LANGS]
    return f"""
/* ---------------------------------------------------------------- languages
 *
 * The picker at the far right of the header, and the swap. One dictionary per
 * language, keyed the same way as the page's data-i18n attributes; a key the
 * language does not have falls back to the English the page was written in, so a
 * half-translated language degrades to a mixed page rather than a blank one.
 */
var VMU_LANGS = {json.dumps(langs, ensure_ascii=False)};
var VMU_FLAGS = {json.dumps(FLAGS, ensure_ascii=False)};
var VMU_I18N_EN = {json.dumps(english, ensure_ascii=False)};
var VMU_LANG_DIR = 'lang/';

(function () {{
  'use strict';
  var STORE = 'vmu.site.lang';
  var cache = {{ en: VMU_I18N_EN }};
  var box = document.getElementById('lang-box');
  var btn = document.getElementById('lang-btn');
  var menu = document.getElementById('lang-menu');
  var flag = document.getElementById('lang-flag');
  if (!box || !btn || !menu || !flag) return;

  function byCode(code) {{
    for (var i = 0; i < VMU_LANGS.length; i++) if (VMU_LANGS[i].code === code) return VMU_LANGS[i];
    return VMU_LANGS[0];
  }}
  function stored() {{
    try {{ return localStorage.getItem(STORE) || 'en'; }} catch (e) {{ return 'en'; }}
  }}
  function save(code) {{
    try {{ localStorage.setItem(STORE, code); }} catch (e) {{}}
  }}

  function paint(code, table) {{
    var lang = byCode(code);
    var rtl = !!lang.rtl;
    document.documentElement.lang = lang.code;
    document.documentElement.dir = rtl ? 'rtl' : 'ltr';
    // **Text nodes and whole elements.** data-i18n replaces the text, so the English
    // markup around it is never at the mercy of a translation; data-i18n-html replaces
    // the element's content and is used only where the sentence itself carries a
    // <strong>, an <em> or the valve's brass <span>.
    var nodes = document.querySelectorAll('[data-i18n]');
    for (var i = 0; i < nodes.length; i++) {{
      var k = nodes[i].getAttribute('data-i18n');
      var v = table[k];
      if (v == null) v = VMU_I18N_EN[k];
      if (v != null) nodes[i].textContent = v;
    }}
    var blocks = document.querySelectorAll('[data-i18n-html]');
    for (var j = 0; j < blocks.length; j++) {{
      var k2 = blocks[j].getAttribute('data-i18n-html');
      var v2 = table[k2];
      if (v2 == null) v2 = VMU_I18N_EN[k2];
      if (v2 != null) blocks[j].innerHTML = v2;
    }}
    ['placeholder', 'title', 'aria-label'].forEach(function (attr) {{
      var els = document.querySelectorAll('[data-i18n-' + attr + ']');
      for (var a = 0; a < els.length; a++) {{
        var ka = els[a].getAttribute('data-i18n-' + attr);
        var va = table[ka];
        if (va == null) va = VMU_I18N_EN[ka];
        if (va != null) els[a].setAttribute(attr, va);
      }}
    }});
    flag.innerHTML = VMU_FLAGS[lang.code] || VMU_FLAGS.en;
    btn.title = lang.native;
    btn.setAttribute('aria-label', lang.native);
    var items = menu.querySelectorAll('.lang-item');
    for (var m = 0; m < items.length; m++) {{
      var on = items[m].getAttribute('data-lang') === lang.code;
      items[m].setAttribute('aria-selected', on ? 'true' : 'false');
      items[m].classList.toggle('on', on);
    }}
  }}

  function apply(code) {{
    var lang = byCode(code);
    save(lang.code);
    if (cache[lang.code]) {{ paint(lang.code, cache[lang.code]); return; }}
    // The dictionary is one small file per language, fetched once and kept. If it
    // cannot be fetched the page stays in English rather than showing half a page.
    var xhr = new XMLHttpRequest();
    xhr.open('GET', VMU_LANG_DIR + lang.code + '.json', true);
    xhr.onload = function () {{
      if (xhr.status >= 200 && xhr.status < 300) {{
        try {{ cache[lang.code] = JSON.parse(xhr.responseText); }} catch (e) {{ return; }}
        paint(lang.code, cache[lang.code]);
      }}
    }};
    xhr.send(null);
  }}

  function close() {{
    menu.classList.remove('open');
    btn.setAttribute('aria-expanded', 'false');
  }}

  VMU_LANGS.forEach(function (l) {{
    var b = document.createElement('button');
    b.type = 'button';
    b.className = 'lang-item';
    b.setAttribute('role', 'option');
    b.setAttribute('data-lang', l.code);
    b.innerHTML = '<span class="flag">' + (VMU_FLAGS[l.code] || '') + '</span><span>' + l.native + '</span>';
    b.addEventListener('click', function () {{ apply(l.code); close(); }});
    menu.appendChild(b);
  }});

  btn.addEventListener('click', function (ev) {{
    ev.stopPropagation();
    var open = menu.classList.toggle('open');
    btn.setAttribute('aria-expanded', open ? 'true' : 'false');
  }});
  document.addEventListener('click', function (ev) {{
    if (!box.contains(ev.target)) close();
  }});
  document.addEventListener('keydown', function (ev) {{
    if (ev.key === 'Escape') close();
  }});

  // The language is remembered per browser, like the finish. The first visit is in
  // English unless the browser asks for one of the ten and the site knows it.
  var want = stored();
  if (want === 'en') {{
    var nav = (navigator.language || navigator.userLanguage || 'en').slice(0, 2).toLowerCase();
    if (byCode(nav).code === nav) want = nav;
  }}
  apply(want);
}})();
"""


def _tag_stream(text: str) -> list[str]:
    return re.findall(r"</?([a-zA-Z][a-zA-Z0-9]*)\b[^>]*?(/?)>", text)


def check_i18n() -> bool:
    """Every key a page uses must exist in all ten languages.

    A translation that adds, drops or reorders a tag is a broken page: the sentence is
    put back into the element as HTML, so a lost `</a>` swallows the rest of the page
    and a lost `<strong>` silently changes the emphasis. The tag stream is compared
    with the English for all of them.
    """
    tr = load_translations()
    langs = LANG_CODES
    missing = [(en, code) for en in USED.values() for code in langs[1:]
               if not tr.get(en, {}).get(code)]
    broken = []
    for en, per in tr.items():
        want = _tag_stream(en)
        for code, value in per.items():
            if not value:
                continue
            if _tag_stream(value) != want:
                broken.append((code, en))
    extra = [en for en in tr if en not in set(USED.values())]
    print(f"  i18n   {len(USED)} string(s) x {len(langs)} languages")
    if missing:
        # group per language so the count reads as work left, not as noise
        for code in langs[1:]:
            n = sum(1 for _, c in missing if c == code)
            if n:
                print(f"  TODO   {n} string(s) not yet translated into {code}")
    else:
        print("  i18n   every string is translated in all ten languages")
    if broken:
        print(f"  FAIL  {len(broken)} translation(s) do not carry the same tags as the sentence:")
        for code, en in broken[:10]:
            print(f"          [{code}] {en[:90]}")
    else:
        print("  i18n   every translation keeps its sentence's tags")
    # **A menu label is one word**, and no longer than the English or twelve characters,
    # whichever is longer. "Journal des modifications" for "Changelog" made the bar
    # overflow in French; the rule is enforced here so it cannot come back.
    long_menu = []
    for label in [lab for _, lab in NAV] + ["Our Apps"]:
        for code, value in tr.get(label, {}).items():
            if not value or value == label:
                continue
            if len(value.split()) > 1 or len(value) > max(len(label), 12):
                long_menu.append((label, code, value))
    if long_menu:
        print(f"  FAIL  {len(long_menu)} menu label(s) too long for the bar:")
        for label, code, value in long_menu[:10]:
            print(f"          [{code}] {value!r} for {label!r} - one word, "
                  f"at most {max(len(label), 12)} characters")
    else:
        print("  i18n   every menu label is one word and fits the bar")
    if extra:
        print(f"  note   {len(extra)} translation(s) match no sentence on the site "
              f"(edited or removed): {extra[0][:70]!r}")
    return not missing and not broken and not long_menu


def load_translations() -> dict:
    if not I18N_PATH.is_file():
        return {}
    try:
        data = json.loads(I18N_PATH.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise SystemExit(f"i18n.json is not valid JSON: {e}")
    return data



# **The Our Apps trigger.** The menu is a `<details class="apps">` with its own
# `<summary>` and the component's rows in a `<nav>` inside it — NikVerb's header, which
# this one is copied from, and what the stylesheet and `initApps()` were written for.
# The bare `data-nikkoid-apps` nav was once emitted on its own, with no summary to open
# it and no `details.apps` for the outside-click handler to find, so the menu could not
# be opened at all. Keep the three parts together. The one link inside the nav is the
# fallback for a reader whose `apps.js` request fails: the component clears it the
# moment it fills the element, and a closed `<details>` shows nothing until opened.
#
# **No "home" entry.** The brand mark at the left is the way home — it is a link on
# every page — and spelling that out cost the bar a word's width that the six pages
# below need.
# **No Download entry.** The download block is a section of the front page — the
# buttons above the fold point at it — so the bar keeps its width for the pages that
# are not already one scroll away on the home page.
NAV = [
    ("hear.html", "Hear it"),
    ("buy.html", "Buy"),
    ("changelog.html", "Changelog"),
    ("manual.html", "Manual"),
    ("contact.html", "Contact"),
]

KEYWORDS = ("vari-mu compressor, variable mu compressor, valve compressor plug-in, "
            "stereo compressor VST3, CLAP plug-in, Fairchild-style compressor, 6386 "
            "compressor, tube compressor, mix bus compressor, mastering compressor, "
            "Nikkoid, Variable MU")


def page(body: str, title: str, current: str = "", description: str = "",
         keywords: str = "", scripts: str = "", jsonld: str = "",
         translate: bool = True) -> str:
    links = []
    for href, label in NAV:
        here = ' aria-current="page"' if href == current else ""
        cls = ' class="buy"' if href == "buy.html" else ""
        links.append(f'<a href="{href}"{cls}{here}>{html.escape(label)}</a>')
    canonical = SITE + "/" + ("" if current == "index.html" else current)
    desc = description or (PRODUCT + " - " + TAGLINE)
    kw = keywords or KEYWORDS
    # **Every page, not just the changelog.** One list of what may not be said, checked
    # where every page passes through, so a future page cannot leak by omission.
    assert_public(body, f"{current or 'index.html'}")
    # `translate=False` is the changelog: it is rebuilt from the release notes at every
    # release, so it stays in English while the chrome around it still translates.
    # The body is held out of the pass by a placeholder that has no letters in it.
    slot = "\x00\x01\x00"
    markup = f"""<!doctype html>
<html lang="en" data-theme="dark">
<head>
<meta charset="utf-8">
<!-- The finish, before the first paint: dark unless the reader has chosen bright. -->
<script>
  (function () {{
    try {{
      var t = localStorage.getItem('vmu.site.finish');
      if (t === 'bright' || t === 'dark') document.documentElement.dataset.theme = t;
    }} catch (e) {{}}
  }})();
</script>
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(title)}</title>
<meta name="description" content="{html.escape(desc)}">
<meta name="keywords" content="{html.escape(kw)}">
<meta name="author" content="{html.escape(COPYRIGHT)}">
<meta name="robots" content="index, follow, max-image-preview:large">
<meta name="theme-color" content="#0a0a0b">
<link rel="canonical" href="{canonical}">

<!-- icons: the same artwork the application carries -->
<link rel="icon" href="assets/favicon-32.png" sizes="32x32" type="image/png">
<link rel="icon" href="assets/favicon-192.png" sizes="192x192" type="image/png">
<link rel="apple-touch-icon" href="assets/apple-touch-icon.png">
<link rel="manifest" href="site.webmanifest">
<meta name="apple-mobile-web-app-title" content="{html.escape(PRODUCT)}">
<meta name="application-name" content="{html.escape(PRODUCT)}">

<!-- Open Graph -->
<meta property="og:site_name" content="{html.escape(PRODUCT)}">
<meta property="og:type" content="website">
<meta property="og:locale" content="en_US">
<meta property="og:title" content="{html.escape(title)}">
<meta property="og:description" content="{html.escape(desc)}">
<meta property="og:url" content="{canonical}">
<meta property="og:image" content="{SITE}/assets/og.jpg">
<meta property="og:image:secure_url" content="{SITE}/assets/og.jpg">
<meta property="og:image:type" content="image/jpeg">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="The Variable MU Compressor panel: two gain-reduction meters, a bank of bakelite rotary controls around a valve window lit by the signal, and a rail of switches.">

<!-- Twitter / X -->
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="{html.escape(title)}">
<meta name="twitter:description" content="{html.escape(desc)}">
<meta name="twitter:image" content="{SITE}/assets/og.jpg">
<meta name="twitter:image:alt" content="The Variable MU Compressor panel">
<meta name="twitter:creator" content="@cryptonikkoid">

<link rel="stylesheet" href="style.css">
{jsonld}
</head>
<body>
<header class="top">
  <div class="wrap bar">
    <a class="brand" href="index.html"{' aria-current="page"' if current == "index.html" else ''}>
      <img src="assets/favicon-128.png" width="30" height="30" alt="" aria-hidden="true">
      <span class="name"><span>Variable <em>MU</em></span><span>Compressor</span></span>
    </a>
    <nav class="pages" aria-label="Pages">{"".join(links)}</nav>
    <details class="apps">
      <summary aria-label="Our Apps" title="Our Apps"><svg class="apps-ico" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><rect x="1.5" y="1.5" width="5" height="5" rx="1.3" fill="currentColor"/><rect x="9.5" y="1.5" width="5" height="5" rx="1.3" fill="currentColor"/><rect x="1.5" y="9.5" width="5" height="5" rx="1.3" fill="currentColor"/><rect x="9.5" y="9.5" width="5" height="5" rx="1.3" fill="currentColor"/></svg><span>Our Apps</span><svg class="chev" viewBox="0 0 12 12" width="10" height="10" aria-hidden="true"><path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg></summary>
      <nav class="apps-menu" aria-label="Our Apps" data-nikkoid-apps data-current="{APPS_CURRENT}">
        <a class="apps-home" href="https://nikkoid.com">Nikkoid Network</a>
      </nav>
    </details>
    <button class="theme-btn" id="theme-btn" type="button" aria-label="Bright or dark" title="Bright or dark">
      <svg class="moon-icon" viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 14.5A8.2 8.2 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5z"/></svg>
      <svg class="sun-icon" viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="4.2"/><path d="M12 2.5v2.4M12 19.1v2.4M2.5 12h2.4M19.1 12h2.4M5.2 5.2l1.7 1.7M17.1 17.1l1.7 1.7M18.8 5.2l-1.7 1.7M6.9 17.1l-1.7 1.7"/></svg>
    </button>
    <!-- The language picker: the last thing in the bar, at the extreme right, as on
         every Nikkoid site. site.js draws the ten entries and their flags; with no
         JavaScript it is not shown, and the page is the English one. -->
    <div class="lang" id="lang-box">
      <button class="lang-btn" id="lang-btn" type="button" aria-haspopup="listbox" aria-expanded="false" aria-label="Language" title="Language">
        <span class="flag" id="lang-flag"></span>
        <svg class="lang-chev" viewBox="0 0 12 12" width="10" height="10" aria-hidden="true"><path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/></svg>
      </button>
      <div class="lang-menu" id="lang-menu" role="listbox" aria-label="Language"></div>
    </div>
  </div>
</header>
{slot}
<footer>
  <div class="wrap foot">
    <div>
      <h3>{html.escape(PRODUCT)}</h3>
      <p>{html.escape(TAGLINE)} VST3, CLAP and a standalone application for Windows,
      macOS and Linux. {PRICE_TXT}, once, for one person.</p>
    </div>
    <div>
      <h3>The product</h3>
      <ul>
        <li><a href="index.html#downloads">Download</a></li>
        <li><a href="buy.html">Buy a licence</a></li>
        <li><a href="manual.html">Manual</a></li>
        <li><a href="changelog.html">Changelog</a></li>
      </ul>
    </div>
    <div>
      <h3>Help</h3>
      <ul>
        <li><a href="contact.html">Contact</a></li>
        <li><a href="{BUGS}" target="_blank" rel="noopener">Report a bug</a></li>
      </ul>
    </div>
    <div>
      <h3>Legal</h3>
      <ul>
        <li><a href="privacy.html">Privacy</a></li>
        <li><a href="terms.html">Terms of use</a></li>
      </ul>
    </div>
    <div class="copy">
      <p>&copy; 2026 {html.escape(COPYRIGHT)}. All rights reserved. Distributed by Nikkoid.
      Not affiliated with, endorsed by or sponsored by any manufacturer of hardware
      compressors or valves.</p>
    </div>
  </div>
</footer>
{APPS_SCRIPT}
<script src="site.js"></script>
{scripts}
</body>
</html>
"""
    if translate:
        return localize(markup.replace(slot, body), USED)
    return localize(markup, USED).replace(slot, body)


def redirect_page(target: str) -> str:
    """An address that moved, kept alive.

    `downloads.html` was a page; the download block is now a section of the front
    page. Copies of the plug-in already installed open the old address when they
    announce an update, so the address has to keep working. It forwards, tells search
    engines the page has moved, and carries the same finish script as every other page
    so the flash a redirect produces is the reader's own theme rather than white.
    """
    where = "" if "#" in target else target
    return f"""<!doctype html>
<html lang="en" data-theme="dark">
<head>
<meta charset="utf-8">
<title>Download - {html.escape(PRODUCT)}</title>
<link rel="canonical" href="{SITE}/{where}">
<meta name="robots" content="noindex, follow">
<meta http-equiv="refresh" content="0; url={html.escape(target)}">
<script>
  (function () {{
    try {{
      var t = localStorage.getItem('vmu.site.finish');
      if (t === 'bright' || t === 'dark') document.documentElement.dataset.theme = t;
    }} catch (e) {{}}
    // `location.replace`, so the old address does not sit in the history behind the
    // new one: Back must go where the reader came from, not to a page that redirects.
    location.replace({json.dumps(target)});
  }})();
</script>
<link rel="stylesheet" href="style.css">
</head>
<body>
<main><div class="wrap">
  <p class="kicker"><span class="n">Moved</span> Download</p>
  <h2>The download is on the front page now.</h2>
  <p>If nothing happens, <a href="{html.escape(target)}">open it here</a>.</p>
</div></main>
</body>
</html>
"""


def product_jsonld() -> str:
    data = {
        "@context": "https://schema.org",
        "@type": "SoftwareApplication",
        "name": PRODUCT,
        "applicationCategory": "MultimediaApplication",
        "applicationSubCategory": "Audio plug-in",
        "operatingSystem": "Windows, macOS, Linux",
        "description": ("A stereo vari-mu valve compressor: VST3, CLAP and a standalone "
                        "application, with five valve models behind a window that lights with the signal, a "
                        "valve drive, twenty patches, a feedback detector and a "
                        "program-dependent release."),
        "url": SITE + "/",
        "image": SITE + "/assets/og.jpg",
        "downloadUrl": SITE + "/#downloads",
        "softwareVersion": published_version(V),
        "author": {"@type": "Person", "name": COPYRIGHT},
        "publisher": {"@type": "Organization", "name": "Nikkoid", "url": "https://nikkoid.com"},
        "offers": {
            "@type": "Offer",
            "price": f"{PRICE:.2f}",
            "priceCurrency": "USD",
            "availability": "https://schema.org/InStock",
            "url": SITE + "/buy.html",
        },
    }
    return ('<script type="application/ld+json">\n'
            + json.dumps(data, indent=2, ensure_ascii=False)
            + "\n</script>")


def embers(n: int = 14) -> str:
    """The drifting motes behind the hero.

    Written once, at build time, from a fixed series rather than at random: the page
    must look the same on every load (a field that reshuffles is a distraction, not a
    design), and a reader with no JavaScript still gets the whole thing.
    """
    motes = []
    for i in range(n):
        # a deterministic spread: golden-ratio steps for position, size and drift
        left = (i * 0.61803398875 + 0.06) % 1
        size = 2 + (i * 7 % 5) * 1.6
        dur = 13 + (i * 5 % 9)
        delay = -round((i * 3.7) % dur, 1)
        dx = round((((i * 11) % 7) - 3) * 12, 0)
        rise = 300 + (i * 13 % 5) * 80
        o = 0.25 + (i * 3 % 4) * 0.12
        motes.append(
            f'<i style="left:{left*100:.1f}%;width:{size:.1f}px;height:{size:.1f}px;'
            f'--dur:{dur}s;--delay:{delay}s;--dx:{dx:+.0f}px;--rise:{rise}px;--o:{o:.2f}"></i>'
        )
    return f'<div class="embers" aria-hidden="true">{"".join(motes)}</div>'


def plate_shot(caption: str = "The panel, at rest", live: bool = False) -> str:
    """The hero image: the real faceplate, and the live panel over it."""
    sizes = "(max-width: 1180px) 100vw, 1116px"
    alt = ("The Variable MU Compressor panel: a brushed aluminium faceplate carrying two "
           "gain-reduction meters, a bank of bakelite rotary controls around a valve window that lights with the signal, "
           "and side-chain switches.")
    # **These photographs predate the valve window.** They are the plate as it was
    # before the valve went into the middle of the bank, and they want re-shooting from
    # the running application: under the live frame they are only the first paint, but a
    # reader without JavaScript sees the old layout. The panel is 1040 × 620 at 1:1 and
    # 1560 × 930 at the larger size; both files and both webp siblings are replaced.
    picture = f"""<picture>
    <source type="image/webp" srcset="assets/panel-1040.webp 1040w, assets/panel-1560.webp 1560w" sizes="{sizes}">
    <img class="plate-img" src="assets/panel-1560.jpg" srcset="assets/panel-1040.jpg 1040w, assets/panel-1560.jpg 1560w"
         sizes="{sizes}" width="1560" height="930" alt="{alt}" decoding="async" fetchpriority="high">
  </picture>"""
    # **What sits under the live frame is the valve.** Not the old photograph: the
    # stills in assets/panel-*.jpg were shot before the valve window went into the
    # middle of the bank, so a reader with no JavaScript saw a product that no longer
    # exists, with no valve in it at all. This first paint is drawn from the site's own
    # tokens and the real valve photograph, and its filament breathes until the live
    # panel fades in over it — in the live panel the same valve glows with the mix.
    teaser = f"""<div class="valve-teaser" aria-hidden="true">
      <span class="bore"><img src="assets/valve.jpg" alt="" width="320" height="560" decoding="async" fetchpriority="high"></span>
      <span class="teaser-name">Stereo vari-mu</span>
    </div>"""
    inner = picture
    if live:
        # **The panel is embedded, not fetched.**
        #
        # It used to be `src="panel.html"`, a second request for a file beside the
        # page. That is fine over HTTP and **not** fine when the page is opened from
        # disk: a browser treats every `file://` document as its own opaque origin and
        # may refuse to display a local frame at all. When it refused, the live panel
        # never appeared and the reader was left looking at the photograph underneath —
        # an old build, in the wrong finish. `srcdoc` carries the same document inside
        # the page, so the frame is part of this document and cannot be refused.
        panel = ROOT / "ui" / "dist" / "index.html"
        if panel.is_file():
            doc = panel.read_text(encoding="utf-8")
            inner = f"""{teaser}
    <iframe srcdoc="{html.escape(doc, quote=True)}" title="The Variable MU Compressor panel, live" tabindex="-1"
            aria-hidden="true" scrolling="no" loading="eager"></iframe>"""
        else:
            inner = f"""{teaser}
    <iframe src="panel.html" title="The Variable MU Compressor panel, live" tabindex="-1"
            aria-hidden="true" scrolling="no" loading="eager"></iframe>"""
    return f"""<figure class="shot{' live' if live else ''} reveal">
  <div class="scroll"><div class="frame">{inner}</div></div>
  <figcaption>{html.escape(caption)}</figcaption>
</figure>"""


def index_body(rows: list[dict]) -> str:
    facts = []
    for a, arrow, b, cap in HERO_FACTS:
        if b:
            middle = f'<span class="arrow">{arrow}</span>{b}'
            unit = ""
        else:
            middle = ""
            unit = f'<span class="unit">{arrow}</span>'
        facts.append(
            f'<div class="fact"><div class="big">{a}{middle}{unit}</div>'
            f'<div class="cap">{cap}</div></div>'
        )

    controls = "".join(
        f'<div class="spec"><h3>{html.escape(name)}</h3><p>{html.escape(text)}</p></div>'
        for name, text in CONTROLS
    )
    valves = "".join(
        f'<span class="chip{" ref" if i == 0 else ""}">{html.escape(name)}</span>'
        for i, (name, _) in enumerate(VALVES)
    )
    valve_notes = "".join(
        f'<div class="spec"><h3>{html.escape(name)}</h3><p>{html.escape(text)}</p></div>'
        for name, text in VALVES
    )
    platforms = "".join(
        f'<div class="card reveal reveal-d{i}"><h3>{html.escape(name)}</h3>'
        f'<p>{html.escape(what)}</p>'
        f'<div class="tags">{"".join(f"<span>{html.escape(t)}</span>" for t in tags)}</div></div>'
        for i, (name, what, tags) in enumerate(PLATFORMS)
    )
    measured = ", ".join(MEASURED[:-1]) + " and " + MEASURED[-1]
    downloads = downloads_section(rows, "05", published_version(V))

    return f"""
<div class="hero">
  {embers()}
  <div class="wrap">
    <div class="hero-head">
      <p class="eyebrow">Stereo vari-mu compressor</p>
      <h1>The gain is reduced by the same valve that <span class="mu">colours</span> it.</h1>
      <p class="lede">The detector listens to the <strong>output</strong>, the ratio is a
      property of the valve's curve rather than a knob, and the release depends on how hard
      the unit has been working. That is what a vari-mu is; everything else is a compressor
      with a saturation stage bolted on.</p>
      <div class="cta-row">
        <a class="btn btn-primary" href="buy.html">Buy a licence &mdash; {PRICE_TXT}</a>
        <a class="btn btn-ghost" href="#downloads">Download and Try it!</a>
      </div>
      <p class="platforms-line"><b>Windows</b><span>macOS</span><span>Linux</span><span>VST3</span><span>CLAP</span></p>
    </div>
    {plate_shot("The panel, live — the valve glows with the music", live=True)}
  </div>
  <div class="wrap"><div class="facts">{"".join(facts)}</div></div>
</div>

<main>
  <div class="wrap">
    <section class="reveal">
      <p class="kicker"><span class="n">01</span> What it does</p>
      <div class="split">
        <div>
          <h2>Five valves, one control voltage per channel.</h2>
          <p class="lead">Each of the five models has its own threshold, knee, timing and
          residual imbalance, so changing the valve changes the instrument rather than the
          colour of a fixed one.</p>
          <p>A Link switch shares the control voltage between the channels, so the centre
          stays put; a 100&nbsp;Hz side-chain high-pass leaves the audio path untouched, for
          material whose bass should not move the gain. Both channels always pass through
          it, because the Link switch only means anything with two channels to link, and
          because the two meters read the two sides.</p>
          <p>The valve is the instrument, so it is on the plate: each model is
          photographed behind a window in the middle of the controls, and it lights with
          the signal going through it — dark when nothing is playing, brighter as the
          music drives it. <strong>Valve Drive</strong> pushes that same valve into
          saturation when you want to hear it work.</p>
        </div>
        <dl class="specs">
          <div><dt>Version</dt><dd>{html.escape(V)}</dd></div>
          <div><dt>Formats</dt><dd>VST3 and CLAP on Windows, macOS and Linux; standalone on all three.</dd></div>
          <div><dt>Meters</dt><dd>Two, one per channel, reading gain reduction.</dd></div>
          <div><dt>Price</dt><dd>{PRICE_TXT}, once. One licence, one person.</dd></div>
          <div><dt>Updates</dt><dd>Every 0.x version included.</dd></div>
        </dl>
      </div>
    </section>
  </div>

  <div class="wrap"><div class="band-rule"></div></div>

  <div class="wrap">
    <section class="reveal">
      <p class="kicker"><span class="n">02</span> The faceplate</p>
      <h2>Every control, and nothing you have to look up.</h2>
      <div class="spec-grid">{controls}</div>
    </section>
  </div>

  <div class="wrap"><div class="band-rule"></div></div>

  <div class="wrap">
    <section class="reveal">
      <p class="kicker"><span class="n">03</span> The five valves</p>
      <h2>One instrument, five characters.</h2>
      <div class="chips">{valves}</div>
      <div class="spec-grid five">{valve_notes}</div>
      <p class="note">The models are inspired by those valves and calibrated against the
      reference unit's published behaviour. They are not measurements of any particular
      hardware, and no claim is made that a given position sounds like a given machine.</p>
    </section>
  </div>

  <div class="wrap"><div class="band-rule"></div></div>

  <div class="wrap">
    <section class="reveal">
      <p class="kicker"><span class="n">04</span> The patches</p>
      <h2>Twenty settings to start from, and yours beside them.</h2>
      <div class="split">
        <div>
          <p class="lead">The <strong>Patches</strong> legend at the top right of the plate
          opens a list: twenty factory settings from a flat starting point to bus glue,
          peak guard, broadcast, drums, vocal and the driven ends, and whatever you save
          yourself.</p>
          <p>Selecting a name <em>previews</em> it — the settings are written to the
          compressor the moment you click, so you hear the patch in place on your own
          material. <strong>Apply</strong> keeps it; <strong>Cancel</strong> puts every
          control back exactly as it was before the list opened. A patch saves the finish
          it was made in too, so one made on the dark plate opens on the dark plate. Your
          own patches live in one file under your user folder, and the plug-in and the
          standalone read the same one.</p>
        </div>
        <div>
          <p class="note">A patch sets the sound, not the switch: previewing one never
          turns the unit off behind your back, and the power lamp stays where you put
          it.</p>
          <p><a class="btn btn-ghost" href="manual.html#patches">How to use it</a></p>
        </div>
      </div>
    </section>
  </div>

  <div class="wrap"><div class="band-rule"></div></div>

{downloads}

  <div class="wrap"><div class="band-rule"></div></div>

  <div class="wrap">
    <section class="reveal">
      <p class="kicker"><span class="n">06</span> Where it runs</p>
      <h2>The same engine in every format.</h2>
      <div class="grid-3">{platforms}</div>
    </section>
  </div>

  <div class="wrap"><div class="band-rule"></div></div>

  <div class="wrap">
    <section class="reveal">
      <p class="kicker"><span class="n">07</span> How it is measured</p>
      <div class="split">
        <div>
          <h2>The engine's own tests hold it to what a vari-mu is supposed to do.</h2>
          <p>A change to the models cannot quietly take these away: {measured}.</p>
          <p>The numbers above the fold are those measurements, not a brochure.</p>
        </div>
        <div>
          <p class="note">No testimonials, no invented benchmarks, no borrowed curves. If a
          number appears on this site, a test in the engine asserts it.</p>
          <p><a class="btn btn-primary" href="buy.html">Buy a licence &mdash; {PRICE_TXT}</a></p>
        </div>
      </div>
    </section>
  </div>
</main>
"""


def downloads_section(rows: list[dict], n: str, version: str) -> str:
    """The download block: the file table and what to do with it.

    **On the front page, not on a page of its own.** A download page that a visitor
    has to find, and a menu item to find it with, put one more click between the
    product and the file: the same block now sits in the front page's own sequence,
    where the buttons above the fold can point at it. `downloads.html` survives as a
    redirect, because copies already installed link there.
    """
    if not rows:
        body = ('<div class="empty">No build has been published yet. The package appears '
                "here as soon as a release is uploaded.</div>")
    else:
        table = ["<table><thead><tr><th>File</th><th>Size</th><th>SHA-256</th></tr></thead><tbody>"]
        for r in rows:
            name = html.escape(r["name"])
            if r["kind"] == "checksums":
                table.append(
                    f'<tr><td><a class="dl" href="downloads/{name}">{name}</a></td>'
                    f'<td>{r["size"]}</td><td class="hash">all of the above</td></tr>')
            else:
                table.append(
                    f'<tr><td><a class="dl" href="downloads/{name}">{name}</a></td>'
                    f'<td>{r["size"]}</td><td class="hash">{html.escape(r["sha"] or "")}</td></tr>')
        table.append("</tbody></table>")
        body = "".join(table)

    return f"""
  <div class="wrap" id="downloads">
    <section class="reveal">
      <p class="kicker"><span class="n">{n}</span> Download</p>
      <h2>Version {html.escape(version)}</h2>
      <p>Each download holds that platform's VST3 and CLAP plug-ins, the standalone
      application, and a short guide to installing them. Nothing is signed: Windows may
      show SmartScreen, and macOS may refuse a package until you control-click it and
      choose Open.</p>
      <p>Every feature works before a licence is installed, with no time limit: the
      compressor, every valve, the valve drive, the meters, the side-chain filter and the
      patches. A licence removes the reminder and registers this copy to you &mdash;
      <a href="buy.html">{PRICE_TXT}, once</a>.</p>
      {body}
    </section>

    <section class="reveal" id="install">
      <p class="kicker"><span class="n">{n}a</span> Installing</p>
      <h2>Three steps</h2>
      <ol class="steps">
        <li>Download the package for your computer and unzip it.</li>
        <li>Run the installer and follow it, or copy the plug-ins yourself — the folders
        are listed below.</li>
        <li>Open your host and rescan its plug-ins. Variable MU appears under
        <b>Nikkoid</b>.</li>
      </ol>

      <p class="steps-lead">The installer puts the plug-ins in the right place. If you
      would rather copy them by hand, these are the folders:</p>
      <dl class="paths">
        <div><dt>Windows &middot; VST3</dt><dd><code>C:\\Program Files\\Common Files\\VST3\\</code></dd></div>
        <div><dt>Windows &middot; CLAP</dt><dd><code>C:\\Program Files\\Common Files\\CLAP\\</code></dd></div>
        <div><dt>macOS &middot; VST3</dt><dd><code>~/Library/Audio/Plug-Ins/VST3/</code></dd></div>
        <div><dt>macOS &middot; CLAP</dt><dd><code>~/Library/Audio/Plug-Ins/CLAP/</code></dd></div>
        <div><dt>Linux &middot; VST3</dt><dd><code>~/.vst3/</code></dd></div>
        <div><dt>Linux &middot; CLAP</dt><dd><code>~/.clap/</code></dd></div>
      </dl>
      <p class="note">Copy the whole plug-in folder, not a file out of it: a VST3 is a
      folder named <code>Variable MU Compressor.vst3</code>, with its contents inside. The
      standalone application needs no copying — run it from wherever you put it.</p>
    </section>
  </div>
"""


def manual_body() -> str:
    rows = "".join(
        f"<tr><td>{html.escape(name)}</td><td>{html.escape(text)}</td></tr>"
        for name, text in CONTROLS)
    return f"""
<main>
  <div class="wrap">
    <section class="reveal">
      <p class="kicker"><span class="n">Manual</span> Version {html.escape(V)}</p>
      <h2>Before you start</h2>
      <p>This is a <strong>stereo</strong> compressor. Both channels always pass through
      it, because the Link switch only means anything with two channels to link, and because
      the two meters read the two sides. Put it on a stereo track or a bus; a host upmixes a
      mono track automatically.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">01</span> The controls</p>
      <h2>Every control, in the order your hands meet them</h2>
      <table class="kv">
      <thead><tr><th>Control</th><th>What it does</th></tr></thead>
      <tbody>{rows}</tbody>
      </table>
      <p>Drag a knob up or down to turn it; hold Shift for a finer step, or use the mouse
      wheel. The pointer stays an ordinary arrow over the whole plate — except over a value
      you have opened for typing, where it becomes a text cursor. Double-click a knob's
      value to type a number: Enter keeps it, Escape puts the old value back.
      Double-click the dial itself to return the knob to its default. Power is the lamp at
      the bottom left; off is a true bypass.</p>
      <p>A right-click on the plate opens the same doors as the top bar —
      <strong>Patches</strong>, <strong>Registration</strong>, <strong>Info</strong> and the
      bright/dark finish — and nothing else; there is no browser menu anywhere in the
      instrument. In a text field (the licence key, a patch name) the right-click offers
      Cut, Copy, Paste and Select all instead. The <em>i</em> at the top right (or F4) opens
      the info sheet with the version, the maker and the social links. The moon/sun mark
      beside it switches the plate between its dark finish — the one it opens in, with the
      meters backlit — and the bright aluminium one. The choice is kept on the machine, and
      this site has the same switch at the top right of every page.</p>
    </section>

    <section class="reveal" id="patches">
      <p class="kicker"><span class="n">02</span> The patches</p>
      <h2>Twenty starting points, and your own</h2>
      <p>The <strong>Patches</strong> legend at the top right of the plate opens a sheet with
      two lists: twenty factory patches on the left, and your own on the right. The factory
      ones run from <em>Init — Flat</em> through bus glue, master bus, peak guard and
      broadcast to settings for vocals, drums, bass and guitar, and finish with the driven
      ends for when you want to hear the valve work.</p>
      <p><strong>Selecting a name previews it.</strong> The values are written to the
      compressor immediately, so the patch is heard in place on whatever is playing — that
      is what makes it a patch browser rather than a menu. Nothing is committed until you
      choose: <strong>Apply</strong> keeps what you are hearing, and <strong>Cancel</strong>
      (or Escape) puts every control back exactly as it was before the sheet opened,
      including the finish.</p>
      <p>To keep a setting of your own, type a name in the field on the right and press
      <strong>Save</strong>. It is added to your list and stays there. A saved patch also
      remembers the finish it was made in, so one made in the dark plate opens in the dark
      plate. To remove one, select it and press <em>Delete this patch</em> twice — the second
      press is the confirmation. A factory name cannot be taken over, and a patch never
      switches the power off.</p>
      <p>Your patches are stored in one file under your user folder — on Windows,
      <code>%LOCALAPPDATA%\\VariableMU\\presets\\patches.json</code> — so the plug-in and the
      standalone application share the same list, and copying the file to another machine
      copies the patches.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">03</span> The valve</p>
      <h2>What is behind the window</h2>
      <p>The valve in the middle of the plate is the valve the compressor is running: five
      photographs, one per model, cross-faded as you turn <strong>Tube</strong>.</p>
      <p><b>No sound, no light.</b> The valve is lit by the signal going through it and by
      nothing else: with silence at the input the glass is dark, and the harder the music
      drives it the brighter it burns. It is a meter you can read from across the room —
      but it is the input it is reading, not a decoration, so a quiet passage is dim and a
      loud one is bright, and between songs there is nothing to see. With Power off it is
      dark whatever arrives, because a filament with no current is a dark wire. The name
      under the window, and the small print on each meter, tell you which valve is
      fitted.</p>
      <p><strong>Valve Drive</strong> is the control for hearing that valve distort. At 0 %
      the engine is the clean one the measurements describe: 0.054 % distortion at
      −18 dBFS, and the same at any Compression setting. Turned up it drives the gain cell's
      own curve and takes the pair of valves off balance, which adds even-order harmonics
      the clean setting does not have — 3.4 % distortion at −18 dBFS at 100 %, and more on
      loud material. Each of the five valves distorts by a different amount and in a
      different proportion, and the left and right sides are separate pairs, so their
      distortion is never quite the same, nor locked together. That is deliberate: a stereo
      unit where both sides distort identically sounds like a plug-in, not a valve.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">04</span> A starting point</p>
      <h2>On a mix bus</h2>
      <p>Recovery at 0.6&nbsp;s or slower, Mode on Compress, Link on, and raise Input until
      the loudest chorus shows one to three dB on the meters. Then match Output to bypass and
      listen again. If it needs more than three or four dB to do what you want, the mix is
      probably the thing to look at first. If you would rather start from a setting, the
      <em>Bus Glue</em> and <em>Master Bus</em> patches are this paragraph with the numbers
      filled in.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">05</span> The meters</p>
      <h2>What the needles read</h2>
      <p>One per channel, reading gain reduction. They rest at zero and move left as the
      channel is compressed. At Link 100&nbsp;% they move together; turned down, they show
      what each side is doing on its own.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">06</span> On a mix</p>
      <h2>What it does to finished material</h2>
      <p>The <a href="hear.html">Hear it</a> page plays finished material twice —
      bypassed and through the unit with the Output making the gain up, both finished at
      the same ceiling — with a switch you can press while it plays, and the settings the
      take was made with printed beside it. It opens on a drum loop, where the punch is
      easiest to hear, and then on two passages of a full mix, where the whole point is
      what it does when everything is already asking for the same headroom.</p>
    </section>

    <section class="reveal" id="install">
      <p class="kicker"><span class="n">07</span> Installing</p>
      <h2>From the download to the plug-in list</h2>
      <ol class="steps">
        <li>Download the package for your computer and unzip it.</li>
        <li>Run the installer and follow it. It puts the VST3, the CLAP and the standalone
        application where hosts look, and Apps &amp; features can remove them again.</li>
        <li>Open your host and rescan its plug-ins. Variable MU appears under
        <b>Nikkoid</b>.</li>
      </ol>
      <p class="steps-lead">Copying by hand works just as well. These are the folders each
      format belongs in:</p>
      <dl class="paths">
        <div><dt>Windows &middot; VST3</dt><dd><code>C:\\Program Files\\Common Files\\VST3\\</code></dd></div>
        <div><dt>Windows &middot; CLAP</dt><dd><code>C:\\Program Files\\Common Files\\CLAP\\</code></dd></div>
        <div><dt>macOS &middot; VST3</dt><dd><code>~/Library/Audio/Plug-Ins/VST3/</code></dd></div>
        <div><dt>macOS &middot; CLAP</dt><dd><code>~/Library/Audio/Plug-Ins/CLAP/</code></dd></div>
        <div><dt>Linux &middot; VST3</dt><dd><code>~/.vst3/</code></dd></div>
        <div><dt>Linux &middot; CLAP</dt><dd><code>~/.clap/</code></dd></div>
      </dl>
      <p class="note">Copy the whole plug-in folder, not a file out of it: a VST3 is a
      folder named <code>Variable MU Compressor.vst3</code>, with its contents inside. The
      standalone application needs no copying — run it from wherever you put it.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">08</span> Registration</p>
      <h2>The reminder, and the key</h2>
      <p>An unregistered copy plays in full and shows a reminder every ten minutes; while
      the reminder is on screen the sound is muted, and closing it returns the sound at
      once. Enter your name, the e-mail address of the order and the key from the
      confirmation e-mail in the registration box (the <em>Unregistered</em> legend at the
      top right of the panel, beside <em>Patches</em>). A right-click on the plate opens the
      same door. The key is kept on this machine; a company deploying to many machines can
      drop a <code>variablemu.key</code> file beside the executable instead.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">09</span> Honest limits</p>
      <h2>What it is not</h2>
      <p>The five models are inspired by those valves and calibrated against the reference
      unit's published behaviour. They are not measurements of any particular hardware, and
      no claim is made that a given position sounds like a given machine. Judge it on your
      own material. Valve Drive is the same: an overdriven valve, modelled — not a
      reproduction of any one amplifier's fault.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">10</span> Support</p>
      <h2>If something does not work</h2>
      <p>Use the <a href="contact.html">contact form</a> for a licence question or
      anything else, and the <a href="{BUGS}" target="_blank" rel="noopener">bug
      tracker</a> if something misbehaves: it gives you a ticket number and keeps the
      status of the report. Either way, say which operating system, which host and
      version, and what happened. The editor writes a log to
      <code>%LOCALAPPDATA%\\VariableMU\\editor.log</code> on Windows; on macOS and Linux it
      is under the same name in the user's application data folder.</p>
    </section>
  </div>
</main>
"""


# Coin icons for the crypto section (the same drawings as the other Nikkoid shops).
COIN_SVG = {
    "BTC": '<svg viewBox="0 0 32 32" aria-hidden="true"><circle cx="16" cy="16" r="16" fill="#F7931A"/><text x="16" y="22" text-anchor="middle" font-size="18" font-weight="700" fill="#fff" font-family="Arial">₿</text></svg>',
    "ETH": '<svg viewBox="0 0 32 32" aria-hidden="true"><circle cx="16" cy="16" r="16" fill="#627EEA"/><path fill="#fff" d="M16 5v8.1l6.9 3.1zm0 0-6.9 11.2 6.9-3.1zm0 16.5V27l6.9-9.6zm0 5.5v-5.5l-6.9-4.1zm0-6.8 6.9-4-6.9-3.1zm-6.9-4 6.9 4v-7.1z" opacity=".95"/></svg>',
    "USDT": '<svg viewBox="0 0 32 32" aria-hidden="true"><circle cx="16" cy="16" r="16" fill="#26A17B"/><path fill="#fff" d="M17.9 17.4v-.1c-.1 0-.7.1-1.9.1-1 0-1.6 0-1.9-.1-3.6-.2-6.3-.8-6.3-1.6s2.7-1.4 6.3-1.6v2.5c.2 0 .9.1 1.9.1 1.2 0 1.8-.1 1.9-.1v-2.5c3.6.2 6.3.8 6.3 1.6s-2.7 1.4-6.3 1.7zm0-3.4v-2.2h5V8.5H9.1v3.3h5V14c-4.1.2-7.1 1-7.1 2s3 1.8 7.1 2v7.1h3.8V18c4-.2 7-1 7-2s-3-1.8-7-2z"/></svg>',
    "BNB": '<svg viewBox="0 0 32 32" aria-hidden="true"><circle cx="16" cy="16" r="16" fill="#F3BA2F"/><path fill="#fff" d="M12.1 14.1 16 10.2l3.9 3.9 2.3-2.3L16 5.6l-6.2 6.2zm-6.5 1.9 2.3-2.3 2.3 2.3-2.3 2.3zm6.5 1.9 3.9 3.9 3.9-3.9 2.3 2.3-6.2 6.2-6.2-6.2zm9.7-1.9 2.3-2.3 2.3 2.3-2.3 2.3zM18.4 16 16 13.6 13.6 16 16 18.4z"/></svg>',
    "USDC": '<svg viewBox="0 0 32 32" aria-hidden="true"><circle cx="16" cy="16" r="16" fill="#2775CA"/><text x="16" y="21.5" text-anchor="middle" font-size="15" font-weight="700" fill="#fff" font-family="Arial">$</text><circle cx="16" cy="16" r="10.5" fill="none" stroke="#fff" stroke-width="1.6" stroke-dasharray="14 6"/></svg>',
    "TRX": '<svg viewBox="0 0 32 32" aria-hidden="true"><circle cx="16" cy="16" r="16" fill="#FF060A"/><path fill="#fff" d="M23.6 8.3 8.9 7.2a.5.5 0 0 0-.5.6l3.4 15.1c.1.4.6.5.9.2l4.5-4.4 2.6 3.4c.2.3.7.3.9 0l3.5-13.2a.5.5 0 0 0-.6-.6zm-3 2.9-7 6.2-2.2-9.2zm-9.7-2.1 2 8.6-4.4 1.6zm.9 9.9 6.7-5.9-4.4 8.1-2.9 2.7zm3.4 4.2 4.4-8.1 2.9 3.7zm8.3-4.6-2.7-3.4 2.2-8.4z"/></svg>',
}


def buy_body() -> str:
    coins = "".join(
        f'<label><input type="radio" name="coin" value="{html.escape(k)}"'
        f'{" checked" if i == 0 else ""}>'
        f'<span class="opt">{COIN_SVG[c["symbol"]]}<span><b>{html.escape(c["symbol"])}</b>'
        f'<span>{html.escape(c["network"])}</span></span></span></label>'
        for i, (k, c) in enumerate(CRYPTO.items()))

    cfg = {
        "product": "variablemu",
        "price": PRICE,
        "price_label": PRICE_TXT,
        "crypto": CRYPTO,
    }
    cfg_json = json.dumps(cfg, ensure_ascii=False).replace("</", "<\\/")

    card_note = ""
    if not PAYMENTS.get("card", {}).get("enabled"):
        card_note = ('<p class="note">Pay by card or bank transfer: send the '
                     '<a href="contact.html">contact form</a> with the words '
                     '<em>licence</em> in the subject and a payment link comes back the '
                     'same day.</p>')

    return f"""
<script type="application/json" id="buy-config">{cfg_json}</script>
<main>
<section class="page-hero"><div class="wrap">
  <!-- The product's badge beside the licence heading: the same mark the application
       carries in its window, its installer and its info sheet. -->
  <img class="page-mark" src="assets/icon.png" width="72" height="72" alt="" aria-hidden="true">
  <p class="kicker"><span class="n">Licensing</span></p>
  <h1>Buy a licence</h1>
  <p class="lead">One payment, no subscription. The compressor works completely before you
  pay; a licence registers the copy to you and stops the reminder.</p>
</div></section>

<section style="padding-top:0"><div class="wrap">
  <div class="need-grid grid-3">
    <div class="card reveal"><h3>What {PRICE_TXT} buys</h3>
      <p>One licence for one person, on any number of computers that person uses. The
      reminder stops and the copy is registered to your name.</p></div>
    <div class="card reveal reveal-d1"><h3>Before you buy</h3>
      <p>Download it and use it in full first. Every control, every valve, every format:
      nothing is disabled and nothing expires.</p></div>
    <div class="card reveal reveal-d2"><h3>Updates</h3>
      <p>Every 0.x version is included. A future major version may be a paid upgrade, and
      will be announced before it ships.</p></div>
  </div>

  <form class="shop" id="shop" novalidate onsubmit="return false">
    <div class="panel shop-panel reveal">
      <p class="kicker"><span class="n">Your order</span></p>
      <h2>One licence, one person</h2>
      <div class="field" style="display:grid;grid-template-columns:1fr 1fr;gap:12px">
        <span><span>First name</span><input class="input" type="text" id="first" name="first" maxlength="60" autocomplete="given-name" placeholder="Jane" required></span>
        <span><span>Last name</span><input class="input" type="text" id="last" name="last" maxlength="60" autocomplete="family-name" placeholder="Doe" required></span>
        <p class="note" style="grid-column:1/-1;margin:.2rem 0 0">The licence is issued to this
        name, and the key is sent to this address. Type both exactly as you will type them in
        the registration box.</p>
      </div>
      <label class="field"><span>E-mail address</span>
        <input class="input" type="email" id="email" name="email" maxlength="190" autocomplete="email" placeholder="The key is sent to this address" required>
        <small class="note">Use an address you really read: a wrong address is a key you never receive.</small>
      </label>
      <ul class="checks">
        <li>Every feature, with no time limit, before you pay</li>
        <li>One person, every computer that person uses</li>
        <li>Every 0.x update included</li>
        <li>Your key by e-mail, usually within a day</li>
      </ul>
    </div>

    <div class="panel shop-panel reveal">
      <div class="order-sum">
        <div class="ln"><span>Personal licence</span><b>{PRICE_TXT}</b></div>
        <div class="ln"><span>Computers</span><b>any, one person</b></div>
        <div class="ln total"><span>Total</span><b>{PRICE_TXT}</b></div>
      </div>
      <p class="note" style="margin-bottom:1rem">No subscription. Nothing renews, so there is
      nothing to cancel.</p>
      <a class="btn btn-primary btn-block" href="#crypto">Pay with crypto</a>
      {card_note}
      <p class="note">Prices in US dollars. Taxes may apply depending on your country.</p>
    </div>
  </form>

  <section id="crypto" class="crypto-sec">
    <div class="panel shop-panel reveal">
      <p class="kicker"><span class="n">Payment</span></p>
      <h2>Pay with crypto</h2>
      <p class="lead">Choose a coin and its network, send the amount shown to the address,
      then paste the transaction id. Your licence key is e-mailed as soon as the transaction
      is confirmed.</p>
      <div class="coins" role="radiogroup" aria-label="Coin">{coins}</div>
      <div class="crypto-grid">
        <div>
          <div class="cfield"><span class="field-l">Amount to send</span><div class="crypto-amount" id="c-amount">—</div><small class="note" id="c-rate"></small></div>
          <div class="cfield"><span class="field-l">Network</span><div id="c-network"></div></div>
          <div class="cfield"><span class="field-l">Address</span>
            <div class="addr"><code id="c-address"></code><button type="button" class="btn btn-ghost" id="c-copy"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/></svg><span>Copy</span></button></div>
          </div>
          <div class="cfield"><span class="field-l">Transaction ID</span>
            <input class="input" type="text" id="c-txid" maxlength="90" autocomplete="off" spellcheck="false" placeholder="64 hexadecimal characters, with or without 0x">
            <small class="note">Sent the payment? Paste its transaction id, then press “Send the transaction”: the amount is checked on the blockchain and the key is sent.</small>
          </div>
          <div class="warn-box" id="c-warn"></div>
          <div class="btn-row"><button type="button" class="btn btn-primary" id="c-send">Send the transaction</button></div>
        </div>
        <div class="qr" id="c-qr" aria-hidden="true"></div>
      </div>
      <div class="warn-box" id="c-result" role="status" hidden></div>
      <h3 style="margin-top:1.4rem">After sending</h3>
      <ol class="steps">
        <li>Copy the transaction id (hash) from your wallet.</li>
        <li>Paste it above, with your name and the e-mail address for the key.</li>
        <li>Press “Send the transaction”. You get a claim reference back; keep it.</li>
        <li>Your licence key arrives by e-mail once the transaction is confirmed.</li>
      </ol>
      <p class="note">Paying from an exchange? Send to the address above from your own wallet
      if you can: a transfer that leaves an exchange takes longer to trace.</p>
    </div>
  </section>

  <div class="buy-faq">
    <h2>Questions</h2>
    <div class="faq">
      <details class="reveal"><summary>How do I receive my key?</summary><p>By e-mail, after the payment (crypto: once the transaction is confirmed), usually within 24 hours. Click the <em>Unregistered</em> legend at the top right of the panel, type the name and the e-mail address of the order, paste the key and press Register.</p></details>
      <details class="reveal"><summary>Can I try it before buying?</summary><p>Yes, completely. Every feature works before a licence is installed, with no time limit. The only difference is the reminder every ten minutes, which mutes the output while it is on screen.</p></details>
      <details class="reveal"><summary>How many computers?</summary><p>A licence is for one person, on any number of computers that person uses. A team buys one licence for each person who uses it.</p></details>
      <details class="reveal"><summary>Do I pay for updates?</summary><p>No. A licence covers the version purchased and every later 0.x version. A future major version may be a paid upgrade; it will be announced before it ships.</p></details>
      <details class="reveal"><summary>I lost my key.</summary><p>Use the <a href="contact.html">contact form</a> from the e-mail address used for the purchase, choosing <em>Licence and registration</em> as the topic. The key is only ever sent to that address.</p></details>
      <details class="reveal"><summary>Do you offer refunds?</summary><p>Yes, within 30 days of purchase. Use the <a href="contact.html">contact form</a> before the month is out and it is handled.</p></details>
      <details class="reveal"><summary>How do I report a bug?</summary><p>On the <a href="{BUGS}" target="_blank" rel="noopener">Nikkoid bug tracker</a>: it issues you a ticket number and keeps the status of the report. Say which host and version you use, your operating system, and what happened.</p></details>
    </div>
  </div>

  <div class="social-band reveal">
    <div>
      <h3>Talk to the person who makes it</h3>
      <p>Questions about a licence, a bug, or a sound you cannot quite get — write, or use
      any of these.</p>
    </div>
    <div class="social-links">
      <a class="btn btn-primary" href="contact.html">Write to us</a>
      <a class="btn btn-ghost" href="https://t.me/cryptonikko" target="_blank" rel="noopener">Telegram</a>
      <a class="btn btn-ghost" href="https://x.com/cryptonikkoid" target="_blank" rel="noopener">X</a>
      <a class="btn btn-ghost" href="https://discord.com/users/1537826350759415811" target="_blank" rel="noopener">Discord</a>
    </div>
  </div>
</div></section>
</main>
"""


def contact_body() -> str:
    topics = [
        ("general", "General question"),
        ("licence", "Licence and registration"),
        ("purchase", "Buying a licence"),
        ("crypto", "Crypto payment"),
        ("bug", "Bug report"),
        ("feature", "Feature request"),
        ("press", "Press and partnerships"),
    ]
    topic_opts = "".join(f'<option value="{k}">{html.escape(v)}</option>' for k, v in topics)
    coin_opts = "".join(
        f'<option value="{html.escape(k)}">{html.escape(c["symbol"])} — {html.escape(c["network"])}</option>'
        for k, c in CRYPTO.items())
    cfg = {"topics": dict(topics)}
    cfg_json = json.dumps(cfg, ensure_ascii=False).replace("</", "<\\/")
    scripts = (f'<script type="application/json" id="contact-config">{cfg_json}</script>\n'
               f'<script src="assets/js/contact.js" defer></script>\n')

    return f"""
<main>
<section class="page-hero"><div class="wrap">
  <p class="kicker"><span class="n">Contact</span></p>
  <h1>Write to us</h1>
  <p class="lead">A licence question, a bug, a payment to trace, or a request: the message
  goes to the person who builds the compressor, and the answer comes to the address you
  give.</p>
</div></section>

<section style="padding-top:16px"><div class="wrap">
  <div class="contact-grid">
    <form class="panel" id="contact" action="contact.php" method="post" novalidate>
      <div class="warn-box ok" id="c-ok" hidden></div>
      <div class="warn-box bad" id="c-err" hidden></div>

      <label class="field"><span>Topic</span>
        <select class="input" id="f-topic" name="topic">{topic_opts}</select>
      </label>

      <div id="crypto-fields" hidden>
        <label class="field"><span>Coin and network</span>
          <select class="input" id="f-coin" name="coin">{coin_opts}</select>
        </label>
        <label class="field"><span>Amount sent</span>
          <input class="input" type="text" id="f-amount" name="amount" maxlength="60" placeholder="e.g. 0.00082 BTC">
        </label>
        <label class="field"><span>Transaction ID</span>
          <input class="input" type="text" id="f-txid" name="txid" maxlength="200" spellcheck="false" placeholder="64 hexadecimal characters">
        </label>
        <input type="hidden" id="f-holder" name="holder">
        <input type="hidden" id="f-seats" name="seats" value="1">
      </div>

      <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px">
        <label class="field"><span>Name</span>
          <input class="input" type="text" id="f-name" name="name" maxlength="120" autocomplete="name" required>
        </label>
        <label class="field"><span>E-mail</span>
          <input class="input" type="email" id="f-email" name="email" maxlength="190" autocomplete="email" required>
        </label>
      </div>

      <div id="subject-field">
        <label class="field"><span>Subject</span>
          <input class="input" type="text" id="f-subject" name="subject" maxlength="150" required>
        </label>
      </div>

      <label class="field"><span>Message</span>
        <textarea class="input" id="f-message" name="message" maxlength="8000"></textarea>
      </label>

      <p class="subject-preview" id="subject-preview" aria-live="polite"></p>

      <!-- two spam traps: a field nobody sees, and the time the form was drawn -->
      <div class="hp" aria-hidden="true"><label>Website <input type="text" name="website" tabindex="-1" autocomplete="off"></label></div>
      <input type="hidden" id="f-ts" name="ts" value="0">

      <button class="btn btn-primary" id="f-send" type="submit"><span>Send</span></button>
      <p class="note" style="margin-top:1rem">No account and no mailing list: the address is
      used to answer this message, and for nothing else. See the
      <a href="privacy.html">privacy notice</a>.</p>
    </form>

    <aside class="contact-aside">
      <div class="panel">
        <h3>Something is broken?</h3>
        <p>A bug has its own system: the Nikkoid bug tracker issues you a ticket number and
        keeps the status of the report, so nothing gets lost in a conversation.</p>
        <p style="margin-top:.9rem">
          <a class="btn btn-primary" href="{BUGS}" target="_blank" rel="noopener">
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 6h9l-4-4"/><path d="M17 6v9"/><path d="M12 8a5 5 0 0 1 5 5v2a5 5 0 0 1-10 0v-2a5 5 0 0 1 5-5z"/><path d="M7 13H3M21 13h-4M6.5 7.5 4 5M17.5 7.5 20 5M7 18l-2.5 2M17 18l2.5 2"/></svg>
            <span>Report a bug</span>
          </a>
        </p>
        <p class="note">The form above still reaches the same person for anything else, and
        is the way to ask about a licence.</p>
      </div>
      <div class="panel">
        <h3>Before you write</h3>
        <p>A bug is easier to fix with the host's name and version, your operating system,
        and the editor's log: <code>%LOCALAPPDATA%\\VariableMU\\editor.log</code> on Windows,
        or <code>variablemu/editor.log</code> in your application data folder on macOS and
        Linux.</p>
        <p>A lost key needs the e-mail address of the order, nothing else.</p>
      </div>
      <div class="panel">
        <h3>Elsewhere</h3>
        <p><a href="https://t.me/cryptonikko" target="_blank" rel="noopener">Telegram</a> ·
        <a href="https://x.com/cryptonikkoid" target="_blank" rel="noopener">X</a> ·
        <a href="https://discord.com/users/1537826350759415811" target="_blank" rel="noopener">Discord</a></p>
        <p class="note">This form is the route that reaches the records for a licence; the
        social channels are for conversation.</p>
      </div>
    </aside>
  </div>
</div></section>
</main>
"""


# --------------------------------------------------------------------------- changelog
def parse_changelog():
    """The notes a customer reads, from `website/release-notes.md`.

    **Not `CHANGELOG.md`.** That file is the engineering journal: it names the files, the
    tests, the mechanisms, and it quotes the owner. It is the right record to keep and the
    wrong thing to publish, so the page reads a separate, curated file instead of a
    filter over the journal. `assert_public` still runs over the result as a net.
    """
    f = HERE / "release-notes.md"
    if not f.exists():
        return None
    try:
        text = f.read_text(encoding="utf-8-sig")
    except Exception:
        return None
    entries, cur = [], None
    for raw in text.splitlines():
        line = raw.rstrip()
        m = re.match(r"^- \*\*(.+?\bbuild \d+)\*\* \((.+?)\):\s*(.*)$", line)
        if m:
            entries.append({"kind": "build", "title": m.group(1).strip(),
                            "meta": m.group(2).strip(), "text": m.group(3).strip()})
            cur = None
            continue
        m = re.match(r"^##\s+(.+)$", line)
        if m:
            cur = {"kind": "section", "title": m.group(1).strip(), "groups": []}
            entries.append(cur)
            continue
        m = re.match(r"^###\s+(.+)$", line)
        if m and cur is not None and cur["kind"] == "section":
            cur["groups"].append({"name": m.group(1).strip(), "items": []})
            continue
        m = re.match(r"^-\s+(.+)$", line)
        if m and cur is not None and cur["kind"] == "section":
            if not cur["groups"]:
                cur["groups"].append({"name": None, "items": []})
            cur["groups"][-1]["items"].append(m.group(1).strip())
            continue
        if (cur is not None and cur["kind"] == "section" and cur["groups"]
                and cur["groups"][-1]["items"] and raw.startswith("  ") and raw.strip()):
            cur["groups"][-1]["items"][-1] += " " + raw.strip()
    return entries or None


# --------------------------------------------------------------------------- scrub
# **What a customer may never read.** `CHANGELOG.md` is the engineering log: it names
# source files, tests, build scripts and the internals of the DSP — and quotes the owner —
# because that is what it is for. Publishing it verbatim put the recipe for the product on
# its own website, and inside the shop's and the licence's workings.
#
# **The page no longer reads it at all.** `website/release-notes.md` is written for the
# customer, and `parse_changelog()` reads that. The markers below are the second line of
# defence: `assert_public()` refuses to build a page that names any of them, so a release
# note written in engineering language stops the build instead of shipping. The rule is
# enforced here rather than remembered, because notes will keep being written in
# engineering language and nobody will re-read this at 1 a.m.
INTERNAL_MARKERS = [
    r"\.ps1\b", r"\.rs\b", r"\.py\b", r"\.toml\b", r"\.nsi\b",
    r"\bbuildwin\b", r"\bbuildweb\b", r"\bbuildmac\b", r"\bbuildunix\b",
    r"\bcommit\.ps1\b", r"\bcargo\b", r"\brustc\b", r"\bnpm\b", r"\bwebview\b",
    r"\bwry\b", r"\bTypeScript\b", r"\bJavaScript\b", r"\bwebview2?\b", r"\bnih[-_ ]plug\b", r"\btarget/", r"\bdist/", r"\bbinaries\\",
    r"\bengine/", r"\bscripts/", r"\bwebsite/", r"\bcore/", r"\bplugin/",
    r"\bsrc-tauri\b", r"\bui/", r"\bPYTHONPATH\b", r"\bCHANGELOG\.md\b",
    r"\bPORTING\.md\b", r"\bREADME\b", r"\bfb_mix\b", r"\bGUI\b", r"\bIPC\b",
    r"\bVec\b", r"\bf32\b", r"\bf64\b", r"\bADAA\b", r"\bSIMD\b", r"\bFFT\b",
    r"\b[a-z][a-z0-9]*_[a-z0-9_]+\b",   # test and function names
    # **The shop and the licence.** How a key is minted, checked or stored is not a
    # product feature: a customer needs to know that paying works, not what runs behind
    # it. These are the words that gave it away in the journal. Only terms that no page
    # has a legitimate reason to use — "public key", for instance, is a transparency
    # statement on the privacy page and stays.
    r"\bHMAC\b", r"\bEd25519\b", r"\bUID\b", r"\bclaim\.php\b", r"\bSMTP\b",
    r"\bwebhook\b", r"\bmints?\b", r"\bminted\b", r"\blicence manager\b",
    # The owner is not a source a customer is quoted.
    r"\bowner\b",
]
_INTERNAL = re.compile("|".join(INTERNAL_MARKERS), re.IGNORECASE)


def is_internal(text: str) -> bool:
    """Whether a line of the log names something that is ours, not the customer's."""
    return bool(_INTERNAL.search(text or ""))


def assert_public(page_html: str, where: str) -> None:
    """Refuse to ship a page that names our internals.

    A build that stops is a build nobody publishes; a build that quietly strips a word
    leaves a sentence that no longer means anything. So this fails loudly, naming the
    phrase, and the fix is to rewrite the entry in `website/release-notes.md` — which is
    the right place to decide what a customer should read.
    """
    body = page_html[page_html.find("<main>"):] if "<main>" in page_html else page_html
    # **The words, not the markup.** Checking raw HTML reads `<code>Vec</code>` as
    # "Vec<" and reports a leak that is really a tag; strip the tags and look at what a
    # reader would actually see.
    text = html.unescape(re.sub(r"<[^>]+>", " ", body))
    hits = sorted({m.group(0) for m in _INTERNAL.finditer(text)})
    if hits:
        raise SystemExit(
            f"website/build.py: {where} names something internal: "
            + ", ".join(repr(h) for h in hits[:8])
            + "\n  Rewrite that entry in release-notes.md in customer language, or drop it."
        )


def build_changelog() -> str:
    entries = parse_changelog()
    head = f"""
<section class="page-hero"><div class="wrap">
  <p class="kicker"><span class="n">Changelog</span></p>
  <h1>What is new</h1>
  <p class="lead">Every release has a version number. These notes are written as the work
  is done, so what changed is recorded when it changed rather than reconstructed later.</p>
  <div class="ver-hero">
    <span class="ver-badge"><span class="v">{html.escape(published_version(V))}</span><span class="d">Current release</span></span>
    <span class="muted">What is in the download today.</span>
  </div>
</div></section>"""

    if entries is None:
        return f"""
<main>{head}
<section style="padding-top:26px"><div class="wrap">
  <div class="empty">These notes could not be read. The page reads the release notes at
  build time; the file is missing or unreadable, so the entries are not shown rather than
  invented.</div>
</div></section>
</main>"""

    def md(s: str) -> str:
        out = re.sub(r"`([^`]+)`", r"<code>\1</code>", html.escape(s))
        return re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", out)

    def title_of(s: str) -> str:
        # The build number is ours; a customer bought 0.1.11, not build 5.
        return re.sub(r"\s+build\s+\d+\s*$", "", s.strip())

    def text_of(s: str) -> str:
        # "built and staged" describes our working tree, not the product.
        return re.sub(r"\bbuilt and staged\b", "released", s, flags=re.IGNORECASE)

    builds = [e for e in entries if e["kind"] == "build"]
    sections = [e for e in entries if e["kind"] == "section"]
    blocks = []
    if builds:
        newest = builds[0]
        if not is_internal(newest["text"]):
            blocks.append(
                f'<article class="release latest"><span class="rel-tag">Latest</span>'
                f'<div class="rel-head"><h3>{html.escape(title_of(newest["title"]))}</h3>'
                f'<span class="rel-date">{html.escape(newest["meta"])}</span></div>'
                f'<ul><li>{md(text_of(newest["text"]))}</li></ul></article>')
    older = [b for b in builds[1:] if not is_internal(b["text"])]
    if older:
        rows = "".join(
            f'<div class="build-row"><b>{html.escape(title_of(b["title"]))}</b>'
            f'<span>{html.escape(b["meta"])}</span><em>{md(text_of(b["text"]))}</em></div>'
            for b in older)
        blocks.append(f'<section class="builds"><h3 class="builds-h">Earlier releases</h3>{rows}</section>')

    dropped = 0
    for e in sections:
        title = re.sub(r"\bUnreleased\b", "Release notes", e["title"].strip("[]"))
        groups = ""
        for g in e["groups"]:
            kept = []
            for x in g["items"]:
                if is_internal(x):
                    dropped += 1
                    continue
                kept.append(x)
            if not kept:
                continue
            items = "".join(f"<li>{md(x)}</li>" for x in kept)
            if g["name"] and is_internal(g["name"]):
                # A heading that names an internal area is no use without its body.
                continue
            name = f'<h4 class="rel-sub">{html.escape(g["name"])}</h4>' if g["name"] else ""
            groups += name + f"<ul>{items}</ul>"
        if not groups:
            continue
        blocks.append(
            f'<article class="release"><span class="rel-tag">Notes</span>'
            f'<div class="rel-head"><h3>{html.escape(title)}</h3></div>{groups}</article>')

    page = f"""
<main>{head}
<section style="padding-top:26px"><div class="wrap">
  <div class="changelog">{"".join(blocks)}</div>
  <p class="note" style="margin-top:1.6rem">The application looks for a newer release once
  each time it starts, and offers this page when there is one.</p>
</div></section>
</main>"""
    # Nothing internal may survive the filter — see `assert_public`.
    assert_public(page, "the changelog")
    return page


def privacy_body() -> str:
    return f"""
<main>
  <div class="wrap legal">
    <section class="reveal">
      <p class="kicker"><span class="n">Legal</span> Privacy</p>
      <h2>Privacy notice</h2>
      <p class="updated">Last updated 22 November 2026</p>

      <p>This notice describes what happens to information when you visit this site or use
      {html.escape(PRODUCT)}. The short version: the application sends nothing about you,
      and this site asks for nothing until you write to it or buy a licence.</p>

      <h2>What the application does</h2>
      <p>The plug-ins do not use the network at all. The desktop application makes exactly
      two kinds of request, both described here.</p>
      <p><b>The update check.</b> Once each time it starts, it reads
      <code>variablemu.nikkoid.com/version.js</code>, which carries the number of the latest
      release, and offers the download page when that number is newer. The request carries
      nothing about you, your music or your licence; like any web request, it shows your IP
      address to the web server. If the machine is offline nothing happens and nothing is
      retried.</p>
      <p><b>Opening a page.</b> When you press <em>Buy a licence</em>, or the update notice's
      download button, the application asks your browser to open one of this site's pages.
      It will not open any other address, and it sends nothing with the request.</p>
      <p><b>Registration.</b> A licence key is checked entirely on your machine against the
      public key built into the application. No licence server exists, and no key is ever
      sent anywhere. The name, e-mail address and key you enter are stored in your user's
      application data folder, on your computer.</p>
      <p>Your settings are stored in the same folder, and a host stores the plug-in's state
      inside your session file, where the host's own privacy terms apply. Uninstalling the
      product removes the application; the settings folder is yours to delete.</p>

      <h2>What this site does</h2>
      <p>These pages are static files. They set no cookies and no local storage, and there is
      no analytics, advertising or tracking code of any kind. Nothing on the site profiles
      you or follows you to another site.</p>
      <p>The one exception is deliberate and visible: the &ldquo;Our Apps&rdquo; menu in the
      header loads a small script from <code>nikkoid.com</code>, another site of ours, which
      fills in the list of our other products. That request tells <code>nikkoid.com</code>
      your IP address and user agent, as any request does, and nothing else. Block it and the
      rest of the page works unchanged.</p>
      <p>The buy page asks a public exchange-rate service
      (<code>api.coingecko.com</code>) for the dollar value of a coin, so that the amount to
      send is shown. That request carries the coin names and nothing about you.</p>

      <h2>When you write to us</h2>
      <p>The contact form is sent to our own server, which e-mails it to us. We keep the
      message and the address in order to answer it, and for no other purpose. Ask and it is
      deleted.</p>

      <h2>When you buy</h2>
      <p>A crypto payment is public: the transfer, its amount and the two addresses are on
      the blockchain, visible to anyone, and we cannot remove them. What we hold is the name,
      the e-mail address, the transaction id and the claim reference, kept as the record of a
      licence you may need us to re-issue. For a card payment, the payment provider handles
      the card details; we never see them.</p>

      <h2>Server logs</h2>
      <p>Whoever hosts these pages records ordinary web-server information when a page is
      requested: the IP address, the time, the page, and the browser's user agent. That is
      kept for security and for bandwidth, for as long as the host keeps its logs, and it is
      not combined with anything else or used to build a profile.</p>

      <h2>Your rights</h2>
      <p>Where the General Data Protection Regulation applies to you, you have the right to
      ask what personal data is held about you, to have it corrected or erased, and to object
      to its processing. Use the <a href="contact.html">contact form</a>, which reaches the
      person who keeps the records. You also have the right to complain to your national
      data-protection authority.</p>

      <h2>Changes</h2>
      <p>If this notice changes, the date above changes with it. A change will not apply
      retroactively to information already handled under the previous version.</p>
    </section>
  </div>
</main>
"""


def terms_body() -> str:
    return f"""
<main>
  <div class="wrap legal">
    <section class="reveal">
      <p class="kicker"><span class="n">Legal</span> Terms</p>
      <h2>Terms of use</h2>
      <p class="updated">Last updated 22 November 2026 &middot; Version {html.escape(V)} &middot; Licence {PRICE_TXT}</p>

      <p>These terms are the agreement between you and {html.escape(COPYRIGHT)} (the
      &ldquo;author&rdquo;) for the use of {html.escape(PRODUCT)}, including its plug-ins,
      its standalone application and its documentation (the &ldquo;software&rdquo;). By
      installing or using the software you accept them. If you do not accept them, do not
      install it.</p>

      <h2>The licence</h2>
      <p>One licence, one person, {PRICE_TXT}, paid once. It is non-exclusive,
      non-transferable and covers that person's use on any number of computers that person
      uses, and every 0.x version of the software. A team buys one licence for each person
      who uses it.</p>
      <p>Before a licence is installed, the software works in full: every control, every
      valve, every format. An unregistered copy shows a reminder every ten minutes, which
      mutes the output while it is on screen. Registering stops the reminder.</p>

      <h2>What you may not do</h2>
      <ul>
        <li>Redistribute, sublicense, rent, lease or sell the software or a licence key, or
        include it in another product or a bundle, without the author's written permission.</li>
        <li>Reverse-engineer, decompile, disassemble or otherwise attempt to derive the
        source code, except where the law expressly permits it despite this restriction.</li>
        <li>Remove, alter or obscure any copyright notice, trade mark or other proprietary
        notice in the software or its documentation.</li>
        <li>Share a licence key, or use one issued to somebody else.</li>
        <li>Use the name {html.escape(PRODUCT)} or the author's name to endorse anything
        without permission.</li>
      </ul>

      <h2>Ownership</h2>
      <p>The software is licensed, not sold. The author keeps all copyright and all other
      rights in it, in its source code, in its user interface and in its artwork. No source
      code is published or distributed. This licence gives you no right to the source code
      and no right to any part of the software except the right to use it as described
      above.</p>

      <h2>Payments and refunds</h2>
      <p>Prices are in US dollars and exclude any tax your country adds. A crypto payment is
      accepted when its transaction is confirmed; the amount is computed from the price at
      the time of the order. If the software does not do what this site says it does, ask for
      a refund within 30 days of purchase and it is given: use the
      <a href="contact.html">contact form</a> from the address of the order.</p>

      <h2>Updates</h2>
      <p>A licence covers every 0.x version. A future major version may be a paid upgrade; it
      will be announced before it ships, and buying it is optional.</p>

      <h2>Third-party components</h2>
      <p>The software is built with third-party libraries, including the VST3 SDK, and its
      VST3 build is distributed under the terms of the VST3 licence. Those components remain
      subject to their own terms, which take precedence over these terms where they differ.</p>

      <h2>No warranty</h2>
      <p>The software is provided &ldquo;as is&rdquo;, without warranty of any kind, express
      or implied, including but not limited to the warranties of merchantability, fitness for
      a particular purpose and non-infringement. The author does not warrant that it will be
      uninterrupted or error-free, or that it will work with every host, operating system or
      audio interface.</p>

      <h2>Limitation of liability</h2>
      <p>To the fullest extent permitted by law, the author is not liable for any indirect,
      incidental, special or consequential damage, or for any loss of data, of work, of
      income or of profit, arising out of the use of or the inability to use the software,
      even if advised of the possibility of such damage. Nothing in these terms limits any
      liability that cannot be limited by law.</p>

      <h2>Ending the licence</h2>
      <p>This licence ends automatically if you break any of its terms. On that, you must stop
      using the software and remove it from your computers. The clauses on ownership,
      warranty and liability survive the end of the licence.</p>

      <h2>Governing law</h2>
      <p>These terms are governed by French law. Disputes fall to the competent French courts,
      without prejudice to any right you have under the law of your own country of residence
      that cannot be waived.</p>

      <h2>Contact</h2>
      <p><a href="contact.html">The contact form</a> is the way to reach us; a bug has its
      own <a href="{BUGS}" target="_blank" rel="noopener">tracker</a>.</p>
    </section>
  </div>
</main>
"""


# --------------------------------------------------------------------------- hear it
#
# **The A/B is real audio, and it is the product's own DSP.**
#
# `scripts/render_audio.py` reads the full mixes in `website/audio-src/` and runs each
# through the engine — the same `Engine` the plug-in builds — twice: once with the power
# switch off and once compressed. The two takes are written sample-for-sample the same
# length, and the build below draws them as one player with a switch between them.
#
# Nothing on this page is synthesised, and no instrument is used as a stand-in for a
# mix: a mastering compressor is judged on a finished mix, where the bass, the drums and
# the vocal are already fighting for the same headroom, and an isolated loop would say
# nothing true about it.
#
# Until the mixes are supplied the page still builds: it says so plainly rather than
# showing an empty player.

def audio_manifest() -> dict:
    """The renders, as `render_audio.py` left them. Missing means none yet."""
    f = ASSETS / "audio" / "index.json"
    if not f.is_file():
        return {"mixes": []}
    try:
        data = json.loads(f.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {"mixes": []}
    mixes = data.get("mixes")
    return {"mixes": mixes if isinstance(mixes, list) else []}


def clock(seconds: float) -> str:
    """A position in the set as m:ss — how a listener talks about where they are."""
    s = max(0, int(round(seconds)))
    return f"{s // 60}:{s % 60:02d}"


def _settings_grid(st: dict) -> str:
    """Every control the take was made with, as a labelled grid.

    A run-on line of text reads as a caption; a grid reads as the settings, which is
    what this is — the controls a take is made with, in the panel's words, so a reader
    can set their own copy from it without translating anything. Output and Valve Drive
    are in the grid because they are part of what the card sounds like: the Output
    control is real makeup here, and the valve is driven rather than merely in the path.
    """
    valves = ["6386U", "6BA6", "6BC8", "6K7", "6SK7"]
    model = valves[min(len(valves) - 1, max(0, int(st.get("model", 0))))]
    mode = "Limit" if st.get("mode") == "limit" else "Compress"
    drive = float(st.get("input_db", 0.0))
    comp = float(st.get("compression", 0.0)) * 100.0
    attack = float(st.get("attack_ms", 50.0))
    recovery = float(st.get("recovery_ms", 600.0))
    rec_txt = f"{recovery / 1000:g} s" if recovery >= 1000 else f"{recovery:.0f} ms"
    link = "Linked" if float(st.get("link", 1.0)) >= 0.5 else "Separate"
    hp = "On" if st.get("sc_hp", True) else "Off"
    output = float(st.get("output_db", 0.0))
    valve = float(st.get("valve_drive", 0.0))
    # A card may **move** the valve rather than hold it: 0 → peak → 0. Printed as the
    # gesture, because "50 %" would be a lie about what the file does.
    sweep = st.get("valve_drive_sweep")
    if sweep is not None:
        valve_txt = f"0 → {float(sweep):.0f} → 0 %"
    else:
        valve_txt = f"{valve:.0f} %"

    items = [
        ("Mode", mode),
        ("Compression", f"{comp:.0f} %"),
        ("Input", f"{drive:+.1f} dB" if abs(drive) > 0.05 else "0.0 dB"),
        ("Attack", f"{attack:.0f} ms"),
        ("Recovery", rec_txt),
        ("Valve", model),
        ("Valve Drive", valve_txt),
        ("Output", f"{output:+.1f} dB" if abs(output) > 0.05 else "0.0 dB"),
        ("Link", link),
        ("HP SC", hp),
    ]
    cells = "".join(
        f'<div><dt>{html.escape(k)}</dt><dd>{html.escape(v)}</dd></div>' for k, v in items
    )
    return f'<dl class="ab-settings">{cells}</dl>'


def audio_tag() -> str:
    """A short token that changes whenever a render changes.

    The takes keep the same filenames across renders, and their sizes barely move, so a
    browser that has cached `passage-limit-on.mp3` keeps serving it: the page can be
    rebuilt and redeployed and the reader still hears an older take. **That happened** —
    a rebuilt engine measured 9 dB of compression and the page still sounded identical,
    because the cached file was being replayed. A query string makes every render a
    different URL, so a reload always fetches what was actually built.
    """
    h = hashlib.sha1()
    d = ASSETS / "audio"
    if d.is_dir():
        for f in sorted(d.glob("*.mp3")):
            st = f.stat()
            h.update(f"{f.name}:{st.st_size}:{int(st.st_mtime)}".encode())
    return h.hexdigest()[:10]


def hear_body() -> str:
    mixes = audio_manifest()["mixes"]

    if not mixes:
        body = f"""
<main>
<section class="page-hero"><div class="wrap">
  <p class="kicker"><span class="n">Hear it</span></p>
  <h1>Mixes, before and after</h1>
  <p class="lead">A mastering compressor is judged on finished mixes — where the bass,
  the drums and the voice are already competing for the same headroom — so that is what
  this page plays. Each pair below is one performance run twice through the same engine,
  once bypassed and once through the unit with the Output making the gain up, the valve
  driven, and both finished at the same ceiling.</p>
</div></section>
<section style="padding-top:0"><div class="wrap">
  <div class="warn-box" style="max-width:720px">
    <b>The mixes are not in this build yet.</b> Drop the full mixes into
    <code>website/audio-src/</code>, run <code>python scripts/render_audio.py</code>, and
    this page fills itself: the renders, the settings each take used, and the measured
    reduction. The engine and the player below are already wired.
  </div>
  <div class="ab-empty" aria-hidden="true">
    <div class="ab-empty-row"><span></span><i></i></div>
    <div class="ab-empty-row"><span></span><i></i></div>
  </div>
</div></section>
</main>
"""
        return body

    av = audio_tag()
    cards = []
    for i, m in enumerate(mixes):
        st = m.get("settings", {})
        rep = m.get("report", {})
        peaks = m.get("peaks") or [0] * 420
        tag = html.escape(m.get("tag", ""))
        note = html.escape(m.get("note", ""))
        name = html.escape(m.get("name", m.get("slug", "Mix")))
        slug_v = html.escape(m.get("slug", f"m{i}"))
        # **What the second take is.** "Compressed" is right for a card that compresses
        # and wrong for the one that only drives the valve, so the plan may name it. The
        # blind test swaps these labels for A/B itself, so nothing else has to know.
        take_txt = html.escape(m.get("take") or "Compressed")
        src = m.get("source") or {}
        if src.get("length"):
            span_txt = (f'Set {clock(float(src.get("start", 0)))}&ndash;'
                        f'{clock(float(src.get("start", 0)) + float(src["length"]))}')
        elif src.get("start"):
            span_txt = f'Set from {clock(float(src["start"]))}'
        else:
            span_txt = ""
        banner = ""
        if m.get("placeholder"):
            banner = ('<p class="ab-placeholder"><b>Placeholder.</b> This is a test render, '
                      'not one of the product&rsquo;s reference mixes. Replace it in '
                      'website/audio-src and run scripts/render_audio.py.</p>')
        gr = float(rep.get("max_reduction_db", 0.0))
        secs = float(rep.get("seconds", 0.0))
        rms_b = float(rep.get("rms_in_db", 0.0))
        rms_o = float(rep.get("rms_out_db", 0.0))
        dr_chg = float(rep.get("dynamic_range_change_db", 0.0))
        mean_gr = float(rep.get("mean_reduction_db", 0.0))
        louder = float(rep.get("louder_db", 0.0))
        sweep = st.get("valve_drive_sweep")
        if sweep is not None:
            # A swept valve is a demonstration, not a loudness claim: half the excerpt is
            # at little or no drive, so what the card reports is the gesture and the
            # movement, not a reduction figure that would average to almost nothing.
            facts = (
                f'<span><b>0 → {float(sweep):.0f} → 0 %</b> valve drive</span>'
                f'<span><b>{dr_chg:+.1f} dB</b> dynamic range</span>'
                f'<span><b>{secs:.0f} s</b> excerpt</span>'
                f'<span><b>compression off</b> only the valve</span>'
            )
        else:
            # "Louder at the same peak" is the normal claim, but a limiter holds peaks
            # rather than removing crest, so at the same ceiling it can come out level
            # or a touch under. Print the number either way rather than a claim the
            # measurement does not support.
            level_label = (
                "louder at the same peak" if louder >= 0.5 else "level at the same peak"
            )
            facts = (
                f'<span><b>{mean_gr:.1f} dB</b> average reduction</span>'
                f'<span><b>{louder:+.1f} dB</b> {level_label}</span>'
                f'<span><b>{dr_chg:+.1f} dB</b> dynamic range</span>'
                f'<span><b>{secs:.0f} s</b> excerpt</span>'
            )
        cards.append(f"""
<article class="ab-card reveal" data-mix="{slug_v}">
  {banner}
  <div class="ab-head">
    <div>
      <h2>{name}</h2>
      <p class="ab-set">{span_txt}</p>
      {_settings_grid(st)}
    </div>
    <div class="ab-facts">{facts}</div>
  </div>
  {f'<p class="ab-note">{note}</p>' if note else ''}
  <div class="ab-player" data-ab="{slug_v}">
    <button class="ab-play" type="button" data-role="play" aria-label="Play or pause {name}">
      <svg class="ico-play" viewBox="0 0 16 16" aria-hidden="true"><path d="M4 2.6 13 8l-9 5.4z" fill="currentColor"/></svg>
      <svg class="ico-pause" viewBox="0 0 16 16" aria-hidden="true"><path d="M4 3h3v10H4zM9 3h3v10H9z" fill="currentColor"/></svg>
    </button>
    <div class="ab-track">
      <canvas class="ab-wave" data-role="wave"></canvas>
      <div class="ab-cursor" data-role="cursor" aria-hidden="true"></div>
      <noscript><p class="ab-noscript">The player needs scripts turned on in your
        browser. The two files are
        <a href="assets/audio/{slug_v}-bypass.mp3?v={av}">the bypass</a> and
        <a href="assets/audio/{slug_v}-on.mp3?v={av}">the {take_txt.lower()} take</a>.</p></noscript>
    </div>
    <div class="ab-side">
      <div class="ab-switch" role="group" aria-label="Which take is playing">
        <button type="button" data-role="bypass" aria-pressed="true">Bypass</button>
        <button type="button" data-role="on" aria-pressed="false">{take_txt}</button>
      </div>
      <div class="ab-meta"><span data-role="clock">0:00</span> / <span>{secs:.0f} s</span></div>
    </div>
  </div>
  <div class="ab-foot">
    <button class="ab-blind" type="button" data-role="blind" aria-pressed="false">
      <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><path d="M2.5 12S6 6 12 6s9.5 6 9.5 6-3.5 6-9.5 6-9.5-6-9.5-6z"/><circle cx="12" cy="12" r="2.6"/></svg>
      Blind test
    </button>
    <p class="ab-hint">Both files are the same length, sample for sample, so the switch
    can be pressed while it plays — the answer changes under you, with no gap.</p>
  </div>
  <audio preload="metadata" data-take="bypass" src="assets/audio/{slug_v}-bypass.mp3?v={av}"></audio>
  <audio preload="metadata" data-take="on" src="assets/audio/{slug_v}-on.mp3?v={av}"></audio>
  <script type="application/json" class="ab-peaks">{json.dumps(peaks)}</script>
</article>""")

    body = f"""
<main>
<section class="page-hero"><div class="wrap">
  <p class="kicker"><span class="n">Hear it</span></p>
  <h1>Mixes, before and after</h1>
  <p class="lead">A mastering compressor is judged on finished mixes — where the bass,
  the drums and the voice are already competing for the same headroom — so that is what
  this page plays. Each pair is one performance run twice through the same engine, once
  bypassed and once through the unit <b>with its Output control making the gain up</b>,
  both finished at the same ceiling below full scale. So the switch changes the sound:
  each card prints the reduction it applied and what that did to the level. Press it while
  it plays; the change is instant and the position is kept.</p>
</div></section>

<section style="padding-top:6px"><div class="wrap">
  <div class="ab-how reveal">
    <div><b>Same engine</b><span>Rendered offline by the plug-in's own DSP, not a model of it.</span></div>
    <div><b>Same length</b><span>Both takes are identical in length, sample for sample.</span></div>
    <div><b>Makeup included</b><span>The Output control is part of every setting, not cancelled afterwards. The bypass is brought to a common ceiling; the compressed take keeps the level the unit produced and is only pulled down if it would clip.</span></div>
    <div><b>Valve at its setting</b><span>The valve is driven, not merely in the path: 45 % on the drum loop, no more than 20 % on a master, and one card moves it from 0 to 50 % and back so you can hear it arrive.</span></div>
  </div>
  <div class="ab-grid">{"".join(cards)}</div>

  <div class="cta reveal" style="margin-top:2.4rem">
    <div>
      <h2>These are the settings, not a demo patch</h2>
      <p>Every card prints what the unit was told to do. Download it, load the same mix,
      and reach the same numbers.</p>
    </div>
    <div class="col">
      <a class="btn btn-primary" href="index.html#downloads">Download</a>
      <a class="btn btn-ghost" href="manual.html">Read the manual</a>
    </div>
  </div>
</div></section>
</main>
"""
    return body


def write_version() -> None:
    """`version.js`: the latest release, which the application reads once per session
    to offer an update. A script rather than JSON, so the panel can load it with a
    <script> tag from any origin (no CORS headers needed on the host). It carries the
    version only — the request sends nothing about the user."""
    # **The version the site can deliver**, not the tree's. A number here that no
    # package matches makes every installed copy chase a download that is not there.
    published = published_version(V)
    info = {"version": published, "url": SITE + "/#downloads", "notes": SITE + "/changelog.html"}
    (DIST / "version.js").write_text(
        "/* The latest Variable MU Compressor release, read by the application once per session. */\n"
        "window.VariableMULatest && window.VariableMULatest(" + json.dumps(info) + ");\n",
        encoding="utf-8")
    print(f"  version.js  {published}" + (f"  (the tree is at {V}: no package yet)" if published != V else ""))


def write_manifest() -> None:
    manifest = {
        "name": PRODUCT,
        "short_name": "Variable MU",
        "description": TAGLINE,
        "start_url": "/",
        "display": "browser",
        "background_color": "#0a0a0b",
        "theme_color": "#0a0a0b",
        "icons": [
            {"src": "assets/favicon-128.png", "sizes": "128x128", "type": "image/png"},
            {"src": "assets/favicon-192.png", "sizes": "192x192", "type": "image/png"},
            {"src": "assets/favicon-512.png", "sizes": "512x512", "type": "image/png"},
        ],
    }
    (DIST / "site.webmanifest").write_text(json.dumps(manifest, indent=2), encoding="utf-8")


def main() -> None:
    rows = collect()

    DIST.mkdir(parents=True, exist_ok=True)
    # **Comments are ours, not the visitor's.** The stylesheet in this file carries the
    # reasoning behind each rule; what is served carries the rules. The sources here
    # keep their notes, and so does the repository.
    (DIST / "style.css").write_text(
        re.sub(r"/\*[\s\S]*?\*/", "", STYLE).replace("\n\n\n", "\n\n"), encoding="utf-8")
    # site.js is written AFTER the pages: the language dictionaries it carries are the
    # keys the pages just produced (see `i18n_script`).

    # The assets and the scripts are sources, not generated files: copied so that
    # `dist/` alone is what gets uploaded.
    for folder in ("assets", "php"):
        if (HERE / folder).is_dir():
            (DIST / folder).mkdir(parents=True, exist_ok=True)
            for f in sorted((HERE / folder).iterdir()):
                if f.is_file():
                    shutil.copy2(f, DIST / folder / f.name)
    if (ASSETS / "js").is_dir():
        (DIST / "assets" / "js").mkdir(parents=True, exist_ok=True)
        for f in sorted((ASSETS / "js").iterdir()):
            if f.is_file():
                shutil.copy2(f, DIST / "assets" / "js" / f.name)

    # The rendered A/B pairs and the manifest `render_audio.py` wrote. Copied as a
    # folder — they are products of the render, not sources — and the page's cards were
    # built from the same manifest, so the two cannot disagree about what exists.
    audio_src = ASSETS / "audio"
    if audio_src.is_dir():
        (DIST / "assets" / "audio").mkdir(parents=True, exist_ok=True)
        # **Only what the manifest names.** A folder copy would also publish renders the
        # plan no longer mentions — a superseded passage, a test file — and those would
        # be live on the server with nothing on the page to explain them.
        wanted = {"index.json"}
        for m in audio_manifest()["mixes"]:
            slug = m.get("slug")
            if slug:
                wanted.add(f"{slug}-bypass.mp3")
                wanted.add(f"{slug}-on.mp3")
        for f in sorted(audio_src.iterdir()):
            if f.is_file() and f.name in wanted:
                shutil.copy2(f, DIST / "assets" / "audio" / f.name)
        # And prune: a render left over from an earlier plan is not part of this build.
        removed = 0
        for f in sorted((DIST / "assets" / "audio").iterdir()):
            if f.is_file() and f.name not in wanted:
                try:
                    f.unlink()
                    removed += 1
                except OSError:
                    print(f"  ! could not remove stale {f.name} (permissions)")
        if removed:
            print(f"  audio: {removed} stale render(s) removed")
    php_assoc = HERE / "php" / "inc"
    if php_assoc.is_dir():
        (DIST / "php" / "inc").mkdir(parents=True, exist_ok=True)
        for f in sorted(php_assoc.iterdir()):
            if f.is_file():
                shutil.copy2(f, DIST / "php" / "inc" / f.name)

    # The panel itself, for the live hero. The assembled page is one file: it needs
    # nothing beside it, so it can be framed as it is.
    panel = ROOT / "ui" / "dist" / "index.html"
    if panel.is_file():
        shutil.copy2(panel, DIST / "panel.html")

    (DIST / "index.html").write_text(
        page(index_body(rows), f"{PRODUCT} - {TAGLINE}", "index.html",
             f"Stereo vari-mu valve compressor for Windows, macOS and Linux: VST3, CLAP and "
             f"a standalone application. Five valve models behind a window that lights with the signal, a "
             f"valve drive, twenty patches, a feedback detector, a program-dependent "
             f"release. {PRICE_TXT}, once.",
             jsonld=product_jsonld()),
        encoding="utf-8")
    # **`downloads.html` is a redirect, not a page.** The download block lives on the
    # front page now, and the menu no longer carries it — but every copy of the plug-in
    # already installed opens the old address when it announces an update, and so do
    # e-mails and old bookmarks. The address keeps working and forwards to the block.
    (DIST / "downloads.html").write_text(
        redirect_page("index.html#downloads"), encoding="utf-8")
    (DIST / "buy.html").write_text(
        page(buy_body(), f"Buy {PRODUCT} - {PRICE_TXT} licence", "buy.html",
             f"Buy a {PRODUCT} licence: {PRICE_TXT} once, one person, every 0.x update. "
             f"Pay in Bitcoin, Ether, BNB, TRON, USDT or USDC; the key arrives by e-mail.",
             scripts=f'<script src="assets/js/nk-claim.js" defer></script>\n'
                     f'<script src="assets/js/qrcode.min.js"></script>\n'
                     f'<script src="assets/js/buy.js" defer></script>\n'),
        encoding="utf-8")
    (DIST / "manual.html").write_text(
        page(manual_body(), f"Manual - {PRODUCT}", "manual.html",
             f"The controls, the meters, a starting point on a mix bus and the honest limits "
             f"of the five valve models of {PRODUCT}."),
        encoding="utf-8")
    (DIST / "changelog.html").write_text(
        page(build_changelog(), f"Changelog - {PRODUCT}", "changelog.html",
             f"Every {PRODUCT} release, newest first, with what changed in each build.",
             translate=False),
        encoding="utf-8")
    (DIST / "contact.html").write_text(
        page(contact_body(), f"Contact - {PRODUCT}", "contact.html",
             f"Write to the maker of {PRODUCT}: a licence question, a bug, a crypto payment "
             f"to trace, or a feature request.",
             scripts=f'<script src="assets/js/contact.js" defer></script>\n'),
        encoding="utf-8")
    (DIST / "privacy.html").write_text(
        page(privacy_body(), f"Privacy - {PRODUCT}", "privacy.html",
             "What the site and the application do with your information."),
        encoding="utf-8")
    (DIST / "terms.html").write_text(
        page(terms_body(), f"Terms of use - {PRODUCT}", "terms.html",
             f"The licence for {PRODUCT}: one person, {PRICE_TXT}, refunds, warranty."),
        encoding="utf-8")

    (DIST / "hear.html").write_text(
        page(hear_body(), f"Hear it - {PRODUCT}", "hear.html",
             f"A drum loop and two passages of a finished set through {PRODUCT}, bypassed and "
             f"compressed with the makeup and the valve driven, both at the same peak: hear "
             f"what the unit does to material that is already mastered."),
        encoding="utf-8")

    # The script's block comments are the same kind of note: kept in this file, not
    # served. Line comments stay — they cannot be removed safely by text, since a URL
    # contains `//` — so anything sensitive belongs in a block comment.
    (DIST / "site.js").write_text(
        re.sub(r"/\*[\s\S]*?\*/", "", SCRIPT + i18n_script()).replace("\n\n\n", "\n\n"),
        encoding="utf-8")

    write_version()
    write_manifest()
    (DIST / ".nojekyll").write_text("", encoding="utf-8")
    check_i18n()

    # A redirect is not a page of the site: it stays out of the sitemap.
    pages = ["index.html", "hear.html", "buy.html", "changelog.html",
             "manual.html", "contact.html", "privacy.html", "terms.html"]
    (DIST / "robots.txt").write_text(
        "User-agent: *\nAllow: /\n\nSitemap: " + SITE + "/sitemap.xml\n", encoding="utf-8")
    urls = "".join(
        f"  <url><loc>{SITE}/{'' if p == 'index.html' else p}</loc></url>\n" for p in pages)
    (DIST / "sitemap.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
        + urls + "</urlset>\n", encoding="utf-8")

    packages = [r for r in rows if r["kind"] == "package"]
    print(f"website: {PRODUCT} {V} - {len(packages)} download(s), {len(pages)} pages")
    for r in packages:
        print(f"   {r['size']:>10}  {r['name']}")


if __name__ == "__main__":
    main()
