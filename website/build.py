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

# **The one address a visitor can write to.** Change it here and every page follows.
CONTACT = "contact@nikkoid.com"
COPYRIGHT = "Nicolas Choukroun"

# --- the Our Apps menu -------------------------------------------------------
#
# **Not defined here.** One list, every site, lives in https://nikkoid.com/apps.js, so
# an app is added, renamed or moved in one file and every Nikkoid site follows. The
# page keeps its own trigger and its own styling; the rows come from the component.
APPS_SCRIPT = '<script src="https://nikkoid.com/apps.js" defer></script>'
APPS_CURRENT = "Variable MU Compressor"

PLATFORMS = [
    ("Windows", "VST3, CLAP and the standalone application", ["VST3", "CLAP", "Standalone"]),
    ("macOS", "VST3, CLAP and the standalone application", ["VST3", "CLAP", "Standalone"]),
    ("Linux", "VST3, CLAP and the standalone application", ["VST3", "CLAP", "Standalone"]),
]

# The hero's three readouts: the engine's own measured behaviour (README,
# "Where weight comes from"; engine/tests/measurements.rs).
HERO_FACTS = [
    ("1.7", "\u2192", "4.3", "local ratio, Compress \u2192 Limit"),
    ("44", "dB", "", "third harmonic above second"),
    ("0.1", "%", "", "distortion ceiling at 1 kHz"),
]

# The faceplate, in the order the hands meet it.
CONTROLS = [
    ("Input", "\u221212 to +12 dB into the input transformer. This is the way to more gain "
              "reduction: the valve is pushed harder, not turned down further."),
    ("Compression", "The threshold sweep, 0 to 100 %. At 0 % the gain computer cannot "
                    "engage, so the unit is a colour stage only."),
    ("Attack", "25 to 70 ms. Slow enough to let a transient through, which is what people "
               "mean when they say a vari-mu has weight."),
    ("Recovery", "0.2, 0.4, 0.6, 4 and 8 seconds. The time you actually get is longer than "
                 "the setting when the unit has been working hard - that is the "
                 "program-dependent release, and it is the mechanism behind the glue."),
    ("Output", "The T-pad after the output transformer, \u221212 to +24 dB. Match it to "
               "bypass so you judge the compression and not the level."),
    ("Tube", "Five valves. Changing it changes the curve, the knee, the timing and the "
             "character; it resets nothing else."),
    ("Mode", "Compress is a wide, soft knee starting near 1.5:1. Limit is sharper and "
             "firmer."),
    ("Link", "Shares one control voltage between the channels, so a loud left channel "
             "pulls the right down with it and the centre stays put."),
    ("HP SC", "High-passes the detector at 100 Hz. The audio path is untouched; the bass "
              "simply stops moving the gain."),
    ("Power", "Off is a true bypass: the audio passes through unchanged."),
]

VALVES = [
    ("6386U", "The reference. Soft knee, the most second harmonic, the slowest recovery."),
    ("6BA6", "Tighter and cleaner, a little brighter under drive."),
    ("6BC8", "The firmest of the five: a high-mu valve with a sharp knee."),
    ("6K7", "Wide and dark, the one to reach for on a bus."),
    ("6SK7", "Fastest recovery, a lean low end, good on drums."),
]

MEASURED = [
    "the ratio has to climb with drive",
    "Limit has to be firmer than Compress",
    "even harmonics have to sit below odd",
    "distortion has to stay under 0.1 % at 1 kHz",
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

:root{
  --void:#0a0a0b; --coal:#101013; --carbon:#17181c; --raise:#1e2025;
  --line:rgba(255,255,255,.085); --line-2:rgba(255,255,255,.16);
  --ivory:#f1ebdf; --dim:#b7b0a2; --muted:#8b8478;
  --brass:#c9a265; --brass-hi:#e8c48b; --brass-lo:#8a6c3f;
  --ok:#9fc07f; --bad:#e59a8f;
  --max:1180px;
  --ease:cubic-bezier(.22,.8,.3,1);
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
  background:rgba(10,10,11,.86);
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
.brand .name{
  font-family:"Bahnschrift","DIN Alternate","Roboto Condensed","Arial Narrow",system-ui,sans-serif;
  font-size:.95rem; letter-spacing:.12em; text-transform:uppercase; color:var(--ivory);
  white-space:nowrap;
}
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
.apps-menu a{
  display:block; padding:.5rem .75rem; border-radius:7px; text-decoration:none;
  color:var(--ivory); transition:background .15s var(--ease),padding-inline-start .15s var(--ease);
}
.apps-menu a:hover,.apps-menu a:focus-visible{
  background:rgba(201,162,101,.16); outline:none; padding-inline-start:.95rem;
}
.apps-menu a[aria-current]{background:rgba(201,162,101,.22);color:#fff}
.apps-menu .apps-home{font-weight:600;letter-spacing:.03em}
.apps-menu .apps-cat{
  margin:.4rem 0 .1rem; padding:0 .75rem; font-size:.62rem; font-weight:600;
  letter-spacing:.16em; text-transform:uppercase; color:var(--muted); white-space:nowrap;
}
.apps-menu hr{
  border:0; height:1px; margin:.35rem .5rem;
  background:linear-gradient(90deg,transparent,var(--line-2),transparent);
}

/* --- the hero ---------------------------------------------------------------- */

.hero{position:relative; overflow:hidden; padding:clamp(2.6rem,6vw,5rem) 0 0}
.hero::before{
  content:""; position:absolute; inset:-20% -10% auto; height:120%;
  background:
    radial-gradient(52% 46% at 50% 18%, rgba(201,162,101,.14), transparent 70%),
    radial-gradient(80% 60% at 50% 0%, rgba(255,236,210,.07), transparent 65%);
  pointer-events:none;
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
  color:#20180a; box-shadow:0 10px 26px -8px rgba(201,162,101,.55);
}
.btn-primary:hover{box-shadow:0 16px 34px -8px rgba(201,162,101,.65)}
.btn-ghost{border-color:var(--line-2); color:var(--ivory); background:rgba(255,255,255,.02)}
.btn-ghost:hover{border-color:var(--brass-lo); background:rgba(201,162,101,.1)}
.btn[aria-disabled="true"]{opacity:.55; pointer-events:none}
.platforms-line{
  margin:1.2rem 0 0; color:var(--muted); font-size:.78rem; letter-spacing:.16em;
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  text-transform:uppercase; text-align:center;
}
.platforms-line span{color:var(--brass-lo); padding:0 .35rem}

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
  border:1px solid rgba(255,255,255,.14);
  box-shadow:0 50px 90px -30px rgba(0,0,0,.95), 0 0 0 1px rgba(0,0,0,.55);
  background:#0d0d0e;
}
.shot img{display:block; width:100%; height:auto}
.shot figcaption{
  margin-top:1rem; text-align:center; color:var(--muted);
  font-family:"Bahnschrift","DIN Alternate","Arial Narrow",system-ui,sans-serif;
  font-size:.7rem; letter-spacing:.2em; text-transform:uppercase;
}

/* The live panel: the same page the plug-in draws, its needles driven by the site.
   It replaces the photograph once it has loaded, so a reader with no JavaScript (or
   a browser that refuses the frame) keeps the picture. */
.live .frame{aspect-ratio:1040/620}
.live .plate-img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}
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

/* --- an inner page's head ------------------------------------------------------
   Buy, changelog, contact and the legal pages open with the same short head: a kicker,
   one sentence, then the content. */

.page-hero{position:relative; overflow:hidden; padding:clamp(2.2rem,5vw,3.6rem) 0 clamp(1.4rem,3vw,2.2rem)}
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
a.dl:hover,a.dl:focus{background:var(--brass); color:#20180a; border-color:var(--brass)}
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
  border:1px solid var(--line-2); background:#0e0e10; color:var(--ivory);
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
  word-break:break-all; background:#0e0e10; border:1px solid var(--line-2); border-radius:7px;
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
.contact-aside a{color:var(--brass-hi); text-decoration:none}
.contact-aside a:hover{text-decoration:underline}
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
  background:var(--brass); color:#20180a; font-size:.6rem; font-weight:700;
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

    iframe.addEventListener('load', function () {
      fit();
      fig.classList.add('ready');
      var w = iframe.contentWindow;
      if (!w || !w.ku || reduced) {
        if (w && w.ku) w.ku.meter({ reduction: [1.4, 1.1], input: 0.2, output: 0.1 });
        return;
      }
      // A phrase: a slow swell, an accent on the beat, and a release between them.
      var t = 0, l = 0, r = 0, tl = 0, tr = 0, nextHit = 0.6;
      var timer = window.setInterval(function () {
        if (document.hidden) return;
        t += 0.033;
        if (t > nextHit) {
          // a chorus, a drum, an accent: 2 to 7 dB, the two sides not quite equal
          var g = 2 + Math.random() * 5;
          tl = g * (0.85 + Math.random() * 0.3);
          tr = g * (0.85 + Math.random() * 0.3);
          nextHit = t + 0.9 + Math.random() * 1.6;
        } else {
          tl *= 0.982;
          tr *= 0.982;
        }
        l += (tl - l) * 0.22;
        r += (tr - r) * 0.22;
        w.ku.meter({ reduction: [l, r], input: 0.25, output: 0.12 });
      }, 33);
      // A hidden frame costs nothing.
      document.addEventListener('visibilitychange', function () {
        if (document.hidden) { /* the interval keeps running but draws nothing */ }
      });
    });

    // If the frame never loads, the photograph stays: nothing to do.
  }

  function boot() {
    initApps();
    initReveal();
    initLive();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot, { once: true });
  } else {
    boot();
  }
})();
"""


# --------------------------------------------------------------------------- shell
NAV = [
    ("index.html", "The compressor"),
    ("downloads.html", "Download"),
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
         keywords: str = "", scripts: str = "", jsonld: str = "") -> str:
    links = []
    for href, label in NAV:
        here = ' aria-current="page"' if href == current else ""
        cls = ' class="buy"' if href == "buy.html" else ""
        links.append(f'<a href="{href}"{cls}{here}>{html.escape(label)}</a>')
    canonical = SITE + "/" + ("" if current == "index.html" else current)
    desc = description or (PRODUCT + " - " + TAGLINE)
    kw = keywords or KEYWORDS
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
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
<meta property="og:image:alt" content="The Variable MU Compressor panel: two gain-reduction meters, six bakelite rotary controls and a rail of switches on a brushed aluminium faceplate.">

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
    <a class="brand" href="index.html">
      <img src="assets/favicon-128.png" width="30" height="30" alt="" aria-hidden="true">
      <span class="name">Variable <em>MU</em> Compressor</span>
    </a>
    <nav class="pages" aria-label="Pages">{"".join(links)}</nav>
    <nav class="apps-menu" aria-label="Our Apps" data-nikkoid-apps data-current="{APPS_CURRENT}"></nav>
  </div>
</header>
{body}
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
        <li><a href="downloads.html">Download</a></li>
        <li><a href="buy.html">Buy a licence</a></li>
        <li><a href="manual.html">Manual</a></li>
        <li><a href="changelog.html">Changelog</a></li>
      </ul>
    </div>
    <div>
      <h3>Help</h3>
      <ul>
        <li><a href="contact.html">Contact</a></li>
        <li><a href="mailto:{CONTACT}">{CONTACT}</a></li>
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


def product_jsonld() -> str:
    data = {
        "@context": "https://schema.org",
        "@type": "SoftwareApplication",
        "name": PRODUCT,
        "applicationCategory": "MultimediaApplication",
        "applicationSubCategory": "Audio plug-in",
        "operatingSystem": "Windows, macOS, Linux",
        "description": ("A stereo vari-mu valve compressor: VST3, CLAP and a standalone "
                        "application, with five valve models, a feedback detector and a "
                        "program-dependent release."),
        "url": SITE + "/",
        "image": SITE + "/assets/og.jpg",
        "downloadUrl": SITE + "/downloads.html",
        "softwareVersion": V,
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


def plate_shot(caption: str = "The panel, at rest", live: bool = False) -> str:
    """The hero image: the real faceplate, and the live panel over it."""
    sizes = "(max-width: 1180px) 100vw, 1116px"
    alt = ("The Variable MU Compressor panel: a brushed aluminium faceplate carrying two "
           "gain-reduction meters, six bakelite rotary controls and a rail of mode, link "
           "and side-chain switches.")
    picture = f"""<picture>
    <source type="image/webp" srcset="assets/panel-1040.webp 1040w, assets/panel-1560.webp 1560w" sizes="{sizes}">
    <img class="plate-img" src="assets/panel-1560.jpg" srcset="assets/panel-1040.jpg 1040w, assets/panel-1560.jpg 1560w"
         sizes="{sizes}" width="1560" height="930" alt="{alt}" decoding="async" fetchpriority="high">
  </picture>"""
    inner = picture
    if live:
        inner = f"""{picture}
    <iframe src="panel.html" title="The Variable MU Compressor panel, live" tabindex="-1"
            aria-hidden="true" scrolling="no" loading="eager"></iframe>"""
    return f"""<figure class="shot{' live' if live else ''} reveal">
  <div class="scroll"><div class="frame">{inner}</div></div>
  <figcaption>{html.escape(caption)}</figcaption>
</figure>"""


def index_body() -> str:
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

    return f"""
<div class="hero">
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
        <a class="btn btn-ghost" href="downloads.html">Try it first</a>
      </div>
      <p class="platforms-line">Windows <span>&middot;</span> macOS <span>&middot;</span> Linux
      <span>&middot;</span> VST3 <span>&middot;</span> CLAP</p>
    </div>
    {plate_shot("The panel, live — the needles are following a mix", live=True)}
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
      <h2>Ten controls, and nothing you have to look up.</h2>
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
      <p class="kicker"><span class="n">04</span> Where it runs</p>
      <h2>The same engine in every format.</h2>
      <div class="grid-3">{platforms}</div>
    </section>
  </div>

  <div class="wrap"><div class="band-rule"></div></div>

  <div class="wrap">
    <section class="reveal">
      <p class="kicker"><span class="n">05</span> How it is measured</p>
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


def downloads_body(rows: list[dict]) -> str:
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

    platform_list = "".join(
        f"<tr><td>{html.escape(p)}</td><td>{html.escape(f)}</td></tr>" for p, f, _ in PLATFORMS)

    return f"""
<main>
  <div class="wrap">
    {plate_shot("Version " + V)}
  </div>
  <div class="wrap">
    <section class="reveal">
      <p class="kicker"><span class="n">01</span> Download</p>
      <h2>Version {html.escape(V)}</h2>
      <p>Each download holds that platform's plug-in bundles, its standalone application
      when the build made one, and a README. Nothing is signed: Windows may show
      SmartScreen, and macOS may refuse a package until you control-click it and choose
      Open.</p>
      <p>Every feature works before a licence is installed, with no time limit: the
      compressor, every valve, the meters, the side-chain filter. A licence removes the
      reminder and registers this copy to you &mdash; <a href="buy.html">{PRICE_TXT}, once</a>.</p>
      {body}
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">02</span> In the box</p>
      <h2>What is in each package</h2>
      <table class="kv"><thead><tr><th>Platform</th><th>Contents</th></tr></thead>
      <tbody>{platform_list}</tbody></table>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">03</span> Installing by hand</p>
      <h2>Where your host looks</h2>
      <p>Unzip the package and copy the bundles where your host looks.
      <code>VST3:</code> <code>C:\\Program Files\\Common Files\\VST3\\</code> on Windows,
      <code>~/Library/Audio/Plug-Ins/VST3/</code> on macOS, <code>~/.vst3/</code> on Linux.
      <code>CLAP:</code> the <code>CLAP</code> folder beside it.</p>
    </section>
  </div>
</main>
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
      <h2>Ten controls, in the order your hands meet them</h2>
      <table class="kv">
      <thead><tr><th>Control</th><th>What it does</th></tr></thead>
      <tbody>{rows}</tbody>
      </table>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">02</span> A starting point</p>
      <h2>On a mix bus</h2>
      <p>Recovery at 0.6&nbsp;s or slower, Mode on Compress, Link on, and raise Input until
      the loudest chorus shows one to three dB on the meters. Then match Output to bypass and
      listen again. If it needs more than three or four dB to do what you want, the mix is
      probably the thing to look at first.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">03</span> The meters</p>
      <h2>What the needles read</h2>
      <p>One per channel, reading gain reduction. They rest at zero and move left as the
      channel is compressed. At Link 100&nbsp;% they move together; turned down, they show
      what each side is doing on its own.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">04</span> Registration</p>
      <h2>The reminder, and the key</h2>
      <p>An unregistered copy plays in full and shows a reminder every ten minutes; while
      the reminder is on screen the sound is muted, and closing it returns the sound at
      once. Enter your name, the e-mail address of the order and the key from the
      confirmation e-mail in the registration box (the <em>Unregistered</em> legend at the
      top right of the panel). The key is kept on this machine; a company deploying to many
      machines can drop a <code>variablemu.key</code> file beside the executable instead.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">05</span> Honest limits</p>
      <h2>What it is not</h2>
      <p>The five models are inspired by those valves and calibrated against the reference
      unit's published behaviour. They are not measurements of any particular hardware, and
      no claim is made that a given position sounds like a given machine. Judge it on your
      own material.</p>
    </section>

    <section class="reveal">
      <p class="kicker"><span class="n">06</span> Support</p>
      <h2>If something does not work</h2>
      <p>Write to <a href="mailto:{CONTACT}">{CONTACT}</a> or use the
      <a href="contact.html">contact form</a>, with your operating system, the host and its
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
        card_note = (f'<p class="note">Pay by card or bank transfer: write to '
                     f'<a href="mailto:{CONTACT}?subject=Variable%20MU%20Compressor%20-%20licence">{CONTACT}</a> '
                     f'and a payment link comes back the same day.</p>')

    return f"""
<script type="application/json" id="buy-config">{cfg_json}</script>
<main>
<section class="page-hero"><div class="wrap">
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
      <details class="reveal"><summary>I lost my key.</summary><p>Write from the e-mail address used for the purchase, with Variable MU Compressor in the subject. The key is only ever sent to that address.</p></details>
      <details class="reveal"><summary>Do you offer refunds?</summary><p>Yes, within 30 days of purchase. Write to us before the month is out and it is handled.</p></details>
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
        <h3>By e-mail</h3>
        <p><a href="mailto:{CONTACT}">{CONTACT}</a><br>
        The same inbox the form reaches; keep Variable MU Compressor in the subject so it is
        not lost.</p>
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
        <p class="note">For a licence, the form or the e-mail is the route that reaches the
        records; the social channels are for conversation.</p>
      </div>
    </aside>
  </div>
</div></section>
</main>
"""


# --------------------------------------------------------------------------- changelog
def parse_changelog():
    f = ROOT / "CHANGELOG.md"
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


def build_changelog() -> str:
    entries = parse_changelog()
    head = f"""
<section class="page-hero"><div class="wrap">
  <p class="kicker"><span class="n">Changelog</span></p>
  <h1>What is new</h1>
  <p class="lead">Every build gets a new version number, and every entry is written as the
  work lands rather than reconstructed later.</p>
  <div class="ver-hero">
    <span class="ver-badge"><span class="v">{html.escape(V)}</span><span class="d">Current release</span></span>
    <span class="muted">Read from CHANGELOG.md at build time.</span>
  </div>
</div></section>"""

    if entries is None:
        return f"""
<main>{head}
<section style="padding-top:26px"><div class="wrap">
  <div class="empty">The changelog could not be read. The page reads <code>CHANGELOG.md</code>
  at build time; the file is missing or unreadable, so the entries are not shown rather
  than invented.</div>
</div></section>
</main>"""

    def md(s: str) -> str:
        out = re.sub(r"`([^`]+)`", r"<code>\1</code>", html.escape(s))
        return re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", out)

    builds = [e for e in entries if e["kind"] == "build"]
    sections = [e for e in entries if e["kind"] == "section"]
    blocks = []
    if builds:
        newest = builds[0]
        blocks.append(
            f'<article class="release latest"><span class="rel-tag">Latest</span>'
            f'<div class="rel-head"><h3>{html.escape(newest["title"])}</h3>'
            f'<span class="rel-date">{html.escape(newest["meta"])}</span></div>'
            f'<ul><li>{md(newest["text"])}</li></ul></article>')
    older = builds[1:]
    if older:
        rows = "".join(
            f'<div class="build-row"><b>{html.escape(b["title"])}</b>'
            f'<span>{html.escape(b["meta"])}</span><em>{md(b["text"])}</em></div>'
            for b in older)
        blocks.append(f'<section class="builds"><h3 class="builds-h">Build history</h3>{rows}</section>')
    for e in sections:
        title = e["title"].strip("[]")
        groups = ""
        for g in e["groups"]:
            items = "".join(f"<li>{md(x)}</li>" for x in g["items"])
            if not items:
                continue
            name = f'<h4 class="rel-sub">{html.escape(g["name"])}</h4>' if g["name"] else ""
            groups += name + f"<ul>{items}</ul>"
        if not groups:
            continue
        blocks.append(
            f'<article class="release"><span class="rel-tag">Version</span>'
            f'<div class="rel-head"><h3>{html.escape(title)}</h3></div>{groups}</article>')

    return f"""
<main>{head}
<section style="padding-top:26px"><div class="wrap">
  <div class="changelog">{"".join(blocks)}</div>
  <p class="note" style="margin-top:1.6rem">The update notice in the application reads
  <code>version.js</code> once each time it starts and offers this page when a newer
  version is published.</p>
</div></section>
</main>"""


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
      to its processing. Write to <a href="mailto:{CONTACT}">{CONTACT}</a>. You also have the
      right to complain to your national data-protection authority.</p>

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
      a refund within 30 days of purchase and it is given: write to
      <a href="mailto:{CONTACT}">{CONTACT}</a> from the address of the order.</p>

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
      <p><a href="mailto:{CONTACT}">{CONTACT}</a></p>
    </section>
  </div>
</main>
"""


def write_version() -> None:
    """`version.js`: the latest release, which the application reads once per session
    to offer an update. A script rather than JSON, so the panel can load it with a
    <script> tag from any origin (no CORS headers needed on the host). It carries the
    version only — the request sends nothing about the user."""
    info = {"version": V, "url": SITE + "/downloads.html", "notes": SITE + "/changelog.html"}
    (DIST / "version.js").write_text(
        "/* The latest Variable MU Compressor release, read by the application once per session. */\n"
        "window.VariableMULatest && window.VariableMULatest(" + json.dumps(info) + ");\n",
        encoding="utf-8")
    print(f"  version.js  {V}")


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
    (DIST / "style.css").write_text(STYLE, encoding="utf-8")
    (DIST / "site.js").write_text(SCRIPT, encoding="utf-8")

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
        page(index_body(), f"{PRODUCT} - {TAGLINE}", "index.html",
             f"Stereo vari-mu valve compressor for Windows, macOS and Linux: VST3, CLAP and "
             f"a standalone application. Five valve models, a feedback detector, a "
             f"program-dependent release. {PRICE_TXT}, once.",
             jsonld=product_jsonld()),
        encoding="utf-8")
    (DIST / "downloads.html").write_text(
        page(downloads_body(rows), f"Download - {PRODUCT} {V}", "downloads.html",
             f"Download {PRODUCT} {V} for Windows, macOS and Linux: VST3, CLAP and the "
             f"standalone application, with the SHA-256 of every file."),
        encoding="utf-8")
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
             f"Every {PRODUCT} release, newest first, with what changed in each build."),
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

    write_version()
    write_manifest()
    (DIST / ".nojekyll").write_text("", encoding="utf-8")

    pages = ["index.html", "downloads.html", "buy.html", "changelog.html", "manual.html",
             "contact.html", "privacy.html", "terms.html"]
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
