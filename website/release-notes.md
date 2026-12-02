# Variable MU Compressor — release notes

What a customer reads. `CHANGELOG.md` beside it is the engineering journal: it names the
files, the tests and the mechanisms, and it is not published. Every entry here is written
for the person who bought the compressor, and carries only what is true of the shipping
product. The build reads this file; a sentence that names something internal stops it.

## 0.1.20

### Valve drive on a master, set where it belongs (2026-11-24)

- The two master demonstrations now use **20 % valve drive**, not 50 %. The difference is
  measurable: at 50 % the share of energy above 3 kHz nearly doubles (6.8 % → 11.9 %),
  where at 20 % it moves 6.7 % → 8.7 %. The drum loop stays at 45 %, where the same
  setting is colour rather than grit.
- The card that demonstrates the valve alone now **moves it** — from zero to 50 % and back
  across the excerpt — and its switch reads **Valve Distortion**, because it applies no
  gain reduction at all.
- A limiter holds peaks rather than removing crest, so the Limit master card prints
  **level at the same peak** where the number does not support "louder". Every card prints
  the figure it can defend.

### A "Hear it" page you can judge by (2026-11-24)

- Five cards, two sources: a 140 bpm drum loop twice (glue and limit), a finished set twice
  as a master, and the same passage with the compressor out and the valve driven.
- **The Output control is a real gain on the page.** Raising it is audible, as it is on the
  hardware, instead of being cancelled by a level match.
- Every encoded file peaks below −0.8 dBFS, so nothing clips on the way to your browser.
- Each card prints the setting it was made with — mode, input, compression, attack,
  recovery, valve, valve drive, link, side-chain filter — the average and peak gain
  reduction, and the change in dynamic range. Load the same material on your own copy and
  reach the same numbers.

### Fixed: no gain reduction in Cubase while the track played (2026-11-24)

With audio running on a Cubase track, the valve lit but both meters stayed at zero, and
the Compression knob read 0 % the next time the window was opened. The standalone
application was unaffected. The compressor now runs on the values the panel has written,
whatever the host does with them, so a control you turn is a control the audio path uses;
automation, a loaded preset and a restored session still arrive as they should. The editor
and the audio are drawn from the same values, so the plate cannot show one thing while the
compressor does another.

### The Our Apps menu, and the title (2026-11-23)

- The shared menu at the top of every page had no button to open it, on any of the eight
  pages. It opens again.
- The menu's rows are styled again, each app's type sits at the right of its row, and a
  bordered aside in the prose no longer draws a brass stripe inside the menu.
- The brand is set on two lines — "Variable MU" over "Compressor" — which is the width the
  menu needs in the bar.

### The meters, and the light in the valve (2026-11-23)

- One malformed meter reading can no longer stop the meters for the rest of the session. A
  bad reading is dropped and the last good one stays on the dials.
- **No sound, no light.** The valve is lit by the signal going through it and by nothing
  else: silence is exactly dark, a quarter-scale input is about half lit, a loud passage is
  full, and between songs the glass is dark. It is proportional to the input, not mapped
  onto a curve, and smoothed so a transient is a flash rather than a strobe.
- The filament, the wash through the glass and the amber halo on the plate all take their
  light from the same value, so the light inside the valve and the light it throws cannot
  disagree.

### Knobs that stay where you put them (2026-11-23)

Every knob used to spring back to its default when the mouse was released, inside a host.
The plate paints the value the host returns, and in a host that value arrives one block
late — so on release the knob was painted with a value nobody had set. While a control is
held it is now the source of truth; the value is written again when the gesture ends, and
a dragged knob is never fought by an incoming echo.

### Valve Drive: the valve's own distortion (2026-11-23)

A new control on the gain cell itself, 0–100 %. It pushes the valve's curve harder and
takes the pair of valves off balance, so what it adds is the valve distorting rather than a
fuzz box in parallel. Measured at −18 dBFS: 0.06 % distortion clean, 3.4 % at full drive.
The five valves distort differently (6.5 / 7.3 / 10.6 / 7.5 / 14.4 % at 85 %), the two
channels sit on opposite sides of balance and drift independently, and the operating point
wanders over seconds the way a supply does. At 0 % the engine is exactly as it measured.

### No browser menu, anywhere (2026-11-23)

A right-click on the plate opens the panel's own menu — Patches, Registration, Info and the
finish — and nothing else. The browser's menu, with Back, Reload and Save as on it, never
appears, in a dialog or out of one. In a text field the right-click offers Cut, Copy, Paste
and Select all instead, because the licence key is pasted into one.

### The patch browser, and typing a value (2026-11-23)

Twenty factory patches and your own, saved under your user folder and shared by the plug-in
and the standalone application. Selecting a name previews it — written to the host, so it
can be heard in place — Apply keeps it, and Cancel restores every control to where it was
when the sheet opened. A patch remembers the finish it was made in. Double-click a knob's
readout to type a value: Enter keeps it, Escape puts the old value back.

### The compressor now compresses (2026-11-23)

- The soft onset was ten decibels wide, so six decibels of input bought almost nothing. It
  is now one decibel in Limit and two in Compress — a knee, not a mute.
- The release stretch is bounded at 3×. Unbounded, a 0.6 s recovery became eight seconds,
  longer than a phrase: the gain never recovered between sections and the unit behaved like
  a fixed attenuator.
- At 60 % Compression a finished master gets 8.4 dB of peak reduction and loses 4.7 dB of
  its dynamic range; at 40 % in Limit, 17.2 dB of peak reduction and 7.1 dB of range.

### The curve, and the components behind it (2026-11-23)

The chain is modelled stage by stage: input transformer, a 12AX7 voltage amplifier, the
variable-mu cell with its bias-dependent curvature and the input-capacitance shelf that
closes the top as it clamps, a 5687 push-pull output stage, the output transformer, and the
rectifier's own voltage drop in the detector. The valve is subtle at nominal level and
colours when driven: 0.055 % distortion at −18 dBFS and 0.8 % at +12 dB of drive.

The two channels are not identical. Each side draws fixed component tolerances — gain-cell
drive, top-octave loss, rectifier drop, attack and release, a trace of even-order residue —
so linked the meters read alike and the image holds while the colour differs side to side,
as two valves do. Attack is 5–70 ms in the plug-in and the application alike; it used to
stop at 25 ms inside a host, which made the fast half of the knob do nothing.

### Panel (2026-11-23)

- The **info sheet**: an **i** beside the registration legend, or F4, opens the maker's
  sheet with the version, Nikkoid, and Telegram, X and Discord. Register and Buy are on it.
- The valve in the middle of the plate: five photographs behind a lit window, cross-faded by
  the Tube control, dark when the unit is off.
- The pilot lamp is the Power parameter: one state, one path.
- The cursor no longer changes shape over a knob; only an opened value field shows a text
  cursor.

### Bright and dark (2026-11-23)

The moon/sun mark at the top right of the plate switches the finish. Bright is the brushed
aluminium; dark is the emblem's own palette, near-black navy with copper and gold, and its
two meters are lit like a vintage backlit VU. **The layout is identical in both** — the same
plate, the same meters, the same knobs in the same places. Only the finish changes, and the
choice is remembered. The site carries the same switch.

### Shop, licence and site (2026-11-22)

- **$49, one licence, one person**, on any number of computers that person uses. Every
  feature works before you pay, with no time limit: a licence registers the copy to you and
  stops the reminder, which otherwise appears every ten minutes and mutes the output while
  it is on screen.
- **Nine coins and networks** with the live rate, a QR for the transfer, and your key by
  e-mail once the payment is confirmed. Card and bank transfer on request.
- The application checks once per session whether a newer version has been published, and
  offers the download page when one has.
- A contact page with a form that is sent from the site itself, and this changelog.

## 0.1.0

- Stereo vari-mu compressor: VST3 and CLAP on Windows, macOS and Linux, and a standalone
  application on all three.
- Five valve models: 6386U, 6BA6, 6BC8, 6K7, 6SK7.
- Feedback detector, so the ratio climbs with drive and Limit mode reaches a limiter's
  firmness without a ratio control existing anywhere.
- Program-dependent release: deeper and longer compression recovers more slowly.
- Link, a 100 Hz side-chain high-pass, and a true-bypass power switch.
- Two gain-reduction meters, one per channel.
- The plug-in editor and the standalone application draw the same panel, so a control that
  works in one works in the other.
