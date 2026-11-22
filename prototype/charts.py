import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import csv, math

# ---- house style
plt.rcParams.update({
    "figure.facecolor": "#faf8f5", "axes.facecolor": "#faf8f5",
    "axes.edgecolor": "#cfc6b8", "axes.labelcolor": "#3a332b",
    "text.color": "#3a332b", "xtick.color": "#6b6156", "ytick.color": "#6b6156",
    "font.size": 10, "axes.grid": True, "grid.color": "#e2dacd",
    "grid.linewidth": 0.8, "axes.spines.top": False, "axes.spines.right": False,
})
RED, BLUE, GREEN, ORANGE = "#a8321c", "#2f5d7c", "#4a7c59", "#c8763a"

# ---------- 1. static curve
comp, lim = [], []
for r in csv.DictReader(open("out/static_curve.csv")):
    (lim if r["mode"]=="limit" else comp).append((float(r["in_dbfs"]), float(r["out_dbfs"])))
fig, ax = plt.subplots(figsize=(7.2,4.6))
ax.plot([-60,0],[-60,0], ls=":", color="#9c9384", lw=1.2, label="unity (no compression)")
ax.plot(*zip(*comp), color=RED, lw=2.4, label="Compress (soft knee)")
ax.plot(*zip(*lim), color=BLUE, lw=2.4, label="Limit (sharp knee)")
ax.set_xlabel("Input level (dBFS, 1 kHz RMS)"); ax.set_ylabel("Output level (dBFS)")
ax.set_title("Static gain curve — ratio is the slope; it steepens above threshold, then holds", loc="left", fontsize=11)
ax.set_xlim(-50,0); ax.set_ylim(-55,-18); ax.legend(frameon=False, loc="upper left")
fig.tight_layout(); fig.savefig("out/chart_static.png", dpi=200); plt.close(fig)

# ---------- 2. harmonics: current plugin vs prototype at matched settings
rows = list(csv.DictReader(open("out/armonicos.csv")))
lv  = [float(r["in_dbfs"]) for r in rows]
h2  = [float(r["h2_db"]) for r in rows]
h3  = [float(r["h3_db"]) for r in rows]
# published measurements of the existing plugin at -18 / -6 dBFS
old = {"-18": (-44.3,-63.9), "-6": (-41.8,-51.0)}
fig, axes = plt.subplots(1,2, figsize=(9.6,4.3))
ax = axes[0]
ax.plot(lv,h2,"o-",color=RED,lw=2,ms=4,label="H2 (even)")
ax.plot(lv,h3,"s-",color=BLUE,lw=2,ms=4,label="H3 (odd)")
for k,(a,b) in old.items():
    ax.scatter([float(k)],[a],marker="x",s=90,color=RED,lw=2.4,zorder=5)
    ax.scatter([float(k)],[b],marker="x",s=90,color=BLUE,lw=2.4,zorder=5)
ax.annotate("✕ current plugin\n  H2 above H3", xy=(-6,-41.8), xytext=(-28,-38),
            arrowprops=dict(arrowstyle="->",color="#6b6156",lw=1), fontsize=9, color="#6b6156")
ax.annotate("prototype\nH3 above H2", xy=(-12,-87.2), xytext=(-30,-63),
            arrowprops=dict(arrowstyle="->",color=BLUE,lw=1), fontsize=9, color=BLUE)
ax.set_title("Harmonic balance: even must sit below odd", loc="left", fontsize=11)
ax.set_xlabel("Input (dBFS)"); ax.set_ylabel("Level relative to fundamental (dB)")
ax.legend(frameon=False, loc="lower right")
ax.set_ylim(-152,-30); ax.set_yscale("linear")

ax = axes[1]
thd = [float(r["thd_pct"]) for r in rows]
ax.semilogy(lv,thd,"o-",color=GREEN,lw=2.2,ms=4)
ax.axhline(0.1,ls="--",color=ORANGE,lw=1.4)
ax.text(-29,0.105,"reference spec: < 0.1 % THD",color=ORANGE,fontsize=8.5)
for k,(a,b) in old.items():
    pass
ax.scatter([-18,-6],[0.611,0.858],marker="x",s=90,color=RED,lw=2.4,zorder=5)
ax.annotate("current\nplugin", xy=(-6,0.858), xytext=(-16,2.0),
            arrowprops=dict(arrowstyle="->",color=RED,lw=1),fontsize=9,color=RED)
ax.set_title("Total harmonic distortion", loc="left", fontsize=11)
ax.set_xlabel("Input (dBFS)"); ax.set_ylabel("THD (%)")
ax.set_ylim(1e-5, 3.2)
fig.tight_layout(); fig.savefig("out/chart_harmonics.png", dpi=200); plt.close(fig)

# ---------- 3. release program dependence + dynamics per model
rows = list(csv.DictReader(open("out/dinamica.csv")))
names=[r["model"] for r in rows]; rel=[float(r["release_ms"])/1000 for r in rows]; att=[float(r["attack_ms"]) for r in rows]
fig, axes = plt.subplots(1,2, figsize=(9.4,4.0))
ax=axes[0]
ax.bar(names, rel, color=RED, alpha=.85, width=.62)
ax.set_title("Recovery time by tube model (burst −40 → −6 dBFS)", loc="left", fontsize=11)
ax.set_ylabel("Recovery to 63 % (s)")
ax.set_ylim(0,4)
for i,v in enumerate(rel): ax.text(i,v+.08,f"{v:.1f}s",ha="center",fontsize=9,color="#3a332b")
ax=axes[1]
ax.bar(names, att, color=BLUE, alpha=.85, width=.62)
ax.set_title("Attack time by tube model", loc="left", fontsize=11)
ax.set_ylabel("Attack to 63 % (ms)")
ax.set_ylim(0,40)
for i,v in enumerate(att): ax.text(i,v+.8,f"{v:.0f}",ha="center",fontsize=9,color="#3a332b")
fig.tight_layout(); fig.savefig("out/chart_dynamics.png", dpi=200); plt.close(fig)

# ---------- 4. frequency response
_r=list(csv.DictReader(open("out/respuesta.csv")))
fr=[float(x["freq_hz"]) for x in _r]; gain=[float(x["gain_db"]) for x in _r]
fig, ax=plt.subplots(figsize=(7.2,3.9))
ax.semilogx(fr,gain,"o-",color=BLUE,lw=2.2,ms=4)
ax.axhline(-0.61,ls=":",color="#9c9384",lw=1)
ax.axvspan(20,25000,color=GREEN,alpha=.07)
ax.text(30,-2.4,"reference spec: flat 20 Hz – 25 kHz",color=GREEN,fontsize=9)
ax.set_xlim(20,22000); ax.set_ylim(-3,0.2)
ax.set_xlabel("Frequency (Hz)"); ax.set_ylabel("Gain re. 1 kHz (dB)")
ax.set_title("Output stage response — transformer plus amplifier, relative to reference", loc="left", fontsize=11)
fig.tight_layout(); fig.savefig("out/chart_response.png", dpi=200); plt.close(fig)
print("charts written")
