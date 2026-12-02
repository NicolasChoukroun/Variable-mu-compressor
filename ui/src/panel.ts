// The Variable MU Compressor panel.
//
// One page, drawn by the plugin's editor and by the Tauri app. It never holds the
// truth: it asks for the state, writes one control at a time, and takes back the
// value the host actually stored.

import { CONTROLS, GRID, TOGGLES, clampTo, format, valueOf } from './controls';
import type { ControlSpec, ToggleSpec } from './controls';
import {
  activateLicense,
  askLicense,
  askSession,
  buyLicense,
  checkLicense,
  deletePreset,
  hasHost,
  listPresets,
  markUpdateChecked,
  nag,
  openPage,
  registerLicense,
  requestMeter,
  requestResize,
  requestState,
  savePreset,
  setParam,
  unregisterLicense,
  type LicenceAction,
  type MeterState,
  type ParamId,
  type Devices,
  type ParamState,
  type Patch,
  type SessionInfo,
} from './protocol';

// ---------------------------------------------------------------------------
// The state
// ---------------------------------------------------------------------------

/** What the panel is currently drawing. Replaced whole on `state`, patched on `value`. */
let state: ParamState = {
  input: 0,
  thresh: 0,
  attack: 50,
  recovery: 2,
  limit: false,
  link: 100,
  schp: true,
  output: 0,
  tube: 0,
  valve: 0,
  power: true,
  tubes: ['6386U', '6BA6', '6BC8', '6K7', '6SK7'],
  recoveries: [200, 400, 600, 4000, 8000],
};

/** The needle's target and its smoothed position, in dB of reduction. */
let meter: MeterState = { reduction: [0, 0], input: 0, output: 0 };

/**
 * Take a meter reading from the shell, if it really is one.
 *
 * The needle reads `reduction[channel]` on every tick, so a reading without it would
 * throw inside the clock and stop the needle — and the valve — for the rest of the
 * session. One malformed message must not cost the instrument its clock: anything
 * that is not a pair of numbers and two levels is dropped, and the last good reading
 * stays on the dials.
 */
function acceptMeter(m: unknown): void {
  const v = m as Partial<MeterState> | null | undefined;
  if (!v || !Array.isArray(v.reduction) || v.reduction.length < 2) return;
  meter = {
    reduction: [Number(v.reduction[0]) || 0, Number(v.reduction[1]) || 0],
    input: Number(v.input) || 0,
    output: Number(v.output) || 0,
  };
}

/** Every live control, by id, so a single value can be pushed without a rebuild. */
const views = new Map<ParamId, { spec: ControlSpec | ToggleSpec; paint: (v: number) => void }>();

/**
 * **The controls whose pointer is down.**
 *
 * A host echoes a value back once it has stored it, and an echo can be a block
 * behind the hand that moved the knob. Painting that echo mid-drag makes the knob
 * fight the pointer — drag up quickly and the echoes pull it back down, so on
 * release it sits somewhere the player never chose. While a control is under the
 * pointer it is the source of truth; the echo is taken the moment the pointer goes
 * up. This is the whole of the "knobs snap back" fix.
 */
const held = new Set<ParamId>();

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

const KNOB_MIN = -135;
const KNOB_MAX = 135;

// ---------------------------------------------------------------------------
// Fitting the plate to the window
// ---------------------------------------------------------------------------

/** The plate's own size, in CSS pixels. Must match `--panel-w` / `--panel-h`. */
const PANEL_W = 1040;
const PANEL_H = 620;

/** True when the engine can scale type by layout rather than by transform. */
const CAN_ZOOM = typeof CSS !== 'undefined' && !!CSS.supports && CSS.supports('zoom', '1.5');

/** The last factor applied, so a resize that changes nothing costs nothing. */
let fitted = -1;

/**
 * Size the plate to the window: one factor for both axes, so nothing on it distorts,
 * and as much of the window as the plate's own proportions allow.
 *
 * Every path ends here — the app's window being dragged, a host resizing its editor,
 * a host announcing a display scale (which resizes the window too) and the corner
 * grip. Nothing reads the host's scale factor directly: the page can see the space it
 * has, and that is the only thing that decides how big the plate is.
 */
function fit(): void {
  const w = window.innerWidth || PANEL_W;
  const h = window.innerHeight || PANEL_H;
  // Three places is plenty. A factor that wobbles in its last digit makes the type
  // shimmer while a window is being dragged.
  const s = Math.round(Math.min(w / PANEL_W, h / PANEL_H) * 1000) / 1000;
  if (s === fitted) return;
  fitted = s;
  document.documentElement.style.setProperty('--fit', String(s));
}

/** Where a value sits on a knob's travel, 0..1. */
function travel(spec: ControlSpec, v: number): number {
  const span = spec.max - spec.min;
  if (span <= 0) return 0;
  return (clampTo(spec, v) - spec.min) / span;
}

/** The angle, in degrees, for a travel fraction. */
function angle(t: number): number {
  return KNOB_MIN + (KNOB_MAX - KNOB_MIN) * t;
}

/** A point on a circle, degrees clockwise from 12 o'clock. */
function polar(cx: number, cy: number, r: number, deg: number): [number, number] {
  const a = ((deg - 90) * Math.PI) / 180;
  return [cx + r * Math.cos(a), cy + r * Math.sin(a)];
}

/** An SVG arc path between two angles. */
function arc(cx: number, cy: number, r: number, from: number, to: number): string {
  const [x0, y0] = polar(cx, cy, r, from);
  const [x1, y1] = polar(cx, cy, r, to);
  const large = Math.abs(to - from) > 180 ? 1 : 0;
  const sweep = to > from ? 1 : 0;
  return `M ${x0.toFixed(2)} ${y0.toFixed(2)} A ${r} ${r} 0 ${large} ${sweep} ${x1.toFixed(2)} ${y1.toFixed(2)}`;
}

const svgNS = 'http://www.w3.org/2000/svg';

function svg<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attrs: Record<string, string | number> = {},
): SVGElementTagNameMap[K] {
  const node = document.createElementNS(svgNS, tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
  return node;
}

// ---------------------------------------------------------------------------
// A knob
// ---------------------------------------------------------------------------

interface KnobView {
  root: HTMLElement;
  set(v: number): void;
}

/**
 * A typed entry as a control value, or null if it is not one.
 *
 * A continuous knob takes a number with or without the unit typed after it
 * ("3.5 dB", "50 %", "-2"); a stepped one takes the position's own label
 * ("6BA6", "0.6"). A number typed at a stepped control picks the nearest
 * position whose label is a number, which is how Recovery is read.
 */
function parseEntry(spec: ControlSpec, text: string): number | null {
  const raw = text.trim();
  if (!raw) return null;
  if (spec.kind === 'stepped' && spec.steps) {
    const lower = raw.toLowerCase();
    const exact = spec.steps.findIndex((s) => s.toLowerCase() === lower);
    if (exact >= 0) return exact;
    const labels = spec.steps.map((s) => Number(s.replace(',', '.')));
    if (labels.some((n) => !Number.isFinite(n))) return null;
    const n = Number(raw.replace(',', '.'));
    if (!Number.isFinite(n)) return null;
    let best = 0;
    let bestLabel = labels[0] ?? n;
    labels.forEach((label, i) => {
      if (Math.abs(label - n) < Math.abs(bestLabel - n)) {
        best = i;
        bestLabel = label;
      }
    });
    return best;
  }
  const digits = raw.replace(',', '.').replace(/[^0-9+\-.]/g, '');
  if (!digits) return null;
  const n = Number(digits);
  return Number.isFinite(n) ? n : null;
}

function buildKnob(spec: ControlSpec, onSet: (v: number) => void): KnobView {
  const root = document.createElement('div');
  root.className = 'control knob';
  root.dataset.id = spec.id;
  root.tabIndex = 0;
  root.setAttribute('role', 'slider');
  root.setAttribute('aria-label', spec.label);
  root.title = spec.hint;

  const size = 100;
  const cx = 50;
  const cy = 50;
  /** Where the numbers are engraved, and where the travel ring is cut. */
  const R_NUM = 38.4;
  const R_ARC = 46.4;

  // **The dial.** The knob itself is a photograph of a vintage bakelite knob, with
  // its own scale removed so it can carry the right numbers for this control. The
  // sprite is a div rather than an SVG image so that it can be a CSS background --
  // the stylesheet is the one file the build rewrites to inline a binary asset.
  const dial = document.createElement('div');
  dial.className = 'knob-dial';

  const rotor = document.createElement('div');
  rotor.className = 'knob-rotor';

  // The scale does not turn with the knob: engraved numbers stay where they are cut.
  const el = svg('svg', { viewBox: `0 0 ${size} ${size}`, class: 'knob-scale' });

  // The travel ring: a groove cut into the plate, and the arc the knob has covered.
  el.append(svg('circle', { cx, cy, r: R_ARC, class: 'knob-groove' }));
  const filledArc = svg('path', { d: '', class: 'knob-filled' });
  el.append(filledArc);

  // The engraved scale. Each numeral is turned so it reads outward, which is how a
  // dial of this age letters its ring; the tick beside it is cut the same way.
  const engrave = (label: string, deg: number, cls: string) => {
    const [x, y] = polar(cx, cy, R_NUM, deg);
    const t = svg('text', {
      x: x.toFixed(2),
      y: y.toFixed(2),
      class: cls,
      'text-anchor': 'middle',
      'dominant-baseline': 'middle',
      transform: `rotate(${deg.toFixed(2)} ${x.toFixed(2)} ${y.toFixed(2)})`,
    });
    t.textContent = label;
    return t;
  };

  for (const m of spec.marks ?? []) {
    const deg = angle(travel(spec, m.at));
    const [t0x, t0y] = polar(cx, cy, 33.2, deg);
    const [t1x, t1y] = polar(cx, cy, 35.2, deg);
    el.append(
      svg('line', {
        x1: t0x.toFixed(2),
        y1: t0y.toFixed(2),
        x2: t1x.toFixed(2),
        y2: t1y.toFixed(2),
        class: 'knob-tick',
      }),
    );
    el.append(engrave(m.label, deg, 'knob-num'));
  }

  // The index for unity: longer than a tick, so 0 dB is findable by touch.
  if (spec.zeroAt !== undefined) {
    const deg = angle(spec.zeroAt);
    const [zx, zy] = polar(cx, cy, 32.6, deg);
    const [zx2, zy2] = polar(cx, cy, 35.8, deg);
    el.append(
      svg('line', {
        x1: zx.toFixed(2),
        y1: zy.toFixed(2),
        x2: zx2.toFixed(2),
        y2: zy2.toFixed(2),
        class: 'knob-zero',
      }),
    );
  }

  dial.append(rotor, el);
  root.append(dial);

  const legend = document.createElement('div');
  legend.className = 'legend';
  const name = document.createElement('span');
  name.className = 'legend-name';
  name.textContent = spec.label;
  legend.append(name);
  root.append(legend);

  const readout = document.createElement('div');
  readout.className = 'readout';
  readout.title = 'Double-click to type a value';
  root.append(readout);

  let current = state[spec.id] as number;

  function paint(v: number) {
    current = clampTo(spec, v);
    const t = travel(spec, current);
    const deg = angle(t);
    rotor.style.transform = `rotate(${deg.toFixed(2)}deg)`;
    filledArc.setAttribute('d', arc(cx, cy, R_ARC, KNOB_MIN, deg));
    root.setAttribute('aria-valuenow', String(current));
    root.setAttribute('aria-valuetext', format(spec, current));
    readout.textContent = format(spec, current);
    // A stepped control shows its positions as tick marks rather than a percentage.
    root.style.setProperty('--travel', t.toFixed(4));
  }

  // --- interaction -------------------------------------------------------

  // The step each knob writes at, matching the host parameter's own: a stepped
  // control has no step of its own, and a dB knob moves in tenths.
  const coarse = spec.id === 'thresh' || spec.id === 'attack' || spec.id === 'valve';
  const step = spec.kind === 'stepped' ? 1 : coarse ? 0.5 : 0.1;

  function commit(v: number) {
    const snapped = spec.kind === 'stepped' ? Math.round(v) : Math.round(v / step) * step;
    const clamped = clampTo(spec, snapped);
    if (clamped !== current) {
      paint(clamped);
      onSet(clamped);
    }
  }

  let dragging = false;
  let startY = 0;
  let startValue = 0;
  let pointerId: number | null = null;
  /** How far the pointer has travelled since it went down, in pixels. */
  let travelled = 0;

  root.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    dragging = true;
    startY = e.clientY;
    startValue = current;
    travelled = 0;
    pointerId = e.pointerId;
    held.add(spec.id);
    try {
      root.setPointerCapture(e.pointerId);
    } catch {
      // A host that has already taken the pointer for its own drag: the knob still
      // follows the moves it does see, and the release below still ends it.
    }
    root.classList.add('dragging');
    e.preventDefault();
  });

  root.addEventListener('pointermove', (e) => {
    if (!dragging || e.pointerId !== pointerId) return;
    // A move with no button down is a pointer that was released where we could not
    // see it — a host's own window taking the mouse, a lost capture. End the drag
    // rather than follow a pointer nobody is holding.
    if (e.buttons === 0) {
      endDrag(e);
      return;
    }
    // Vertical drag: 200 px of travel covers the whole range, so a knob can be
    // set precisely without a modifier. Shift makes it ten times finer.
    const scale = e.shiftKey ? 0.1 : 1;
    const span = spec.max - spec.min;
    const delta = ((startY - e.clientY) / 200) * span * scale;
    travelled = Math.max(travelled, Math.abs(startY - e.clientY));
    commit(startValue + delta);
  });

  function endDrag(e: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    pointerId = null;
    root.classList.remove('dragging');
    held.delete(spec.id);
    // An engine without pointer capture at all, or one that already lost it: the
    // release below must still happen, so this is guarded rather than assumed.
    try {
      if (root.hasPointerCapture?.(e.pointerId)) root.releasePointerCapture(e.pointerId);
    } catch {
      // Nothing to release.
    }
    // **One last write, after the pointer is up.** Some hosts take a parameter's
    // value from the end of the gesture; with the drag over, this is the value the
    // hand left on the knob, and it is written once more so the host's idea and the
    // plate's agree. A click that never moved writes nothing.
    if (travelled > 0) onSet(current);
  }
  root.addEventListener('pointerup', endDrag);
  root.addEventListener('pointercancel', endDrag);
  root.addEventListener('lostpointercapture', endDrag);

  root.addEventListener('wheel', (e) => {
    e.preventDefault();
    const dir = e.deltaY > 0 ? -1 : 1;
    commit(current + dir * step * (e.shiftKey ? 0.25 : 1));
  }, { passive: false });

  // Double-click resets — but only a double click that did not drag. A quick throw
  // of the knob and a second click is otherwise read as "reset me", which is how a
  // knob ends up back at its default the instant a host takes the mouse.
  root.addEventListener('dblclick', () => {
    if (travelled < 4) commit(spec.reset);
  });

  // --- typing a value -----------------------------------------------------
  //
  // Double-click the readout and the field becomes an input holding the value
  // without its unit: Enter (or leaving the field) commits, Escape puts it back.
  // The dial itself keeps its double-click reset, so the two gestures do not
  // collide: the readout swallows the event before the knob sees it.
  let editing = false;

  function entryText(): string {
    if (spec.kind === 'stepped' && spec.steps) {
      return spec.steps[Math.round(current)] ?? '';
    }
    return current.toFixed(spec.decimals);
  }

  function startEdit(): void {
    if (editing) return;
    editing = true;
    const input = document.createElement('input');
    input.type = 'text';
    input.className = 'readout-edit';
    input.inputMode = 'decimal';
    input.spellcheck = false;
    input.autocomplete = 'off';
    input.value = entryText();
    input.setAttribute('aria-label', `${spec.label} value`);
    // `offsetWidth` is in layout pixels, so the field keeps the pill's width even
    // when the plate is scaled to fit the window.
    input.style.width = `${readout.offsetWidth}px`;
    readout.classList.add('editing');
    readout.textContent = '';
    readout.append(input);
    input.focus();
    input.select();

    const finish = (accept: boolean, refocus: boolean) => {
      if (!editing) return;
      editing = false;
      readout.classList.remove('editing');
      const typed = accept ? parseEntry(spec, input.value) : null;
      input.remove();
      if (typed !== null) commit(typed);
      paint(current);
      // A field left by clicking elsewhere does not take the focus back: the click
      // was aimed at something else.
      if (refocus) root.focus();
    };

    input.addEventListener('keydown', (ev) => {
      // The panel's own Escape/F4 handler must not run while a value is typed.
      ev.stopPropagation();
      if (ev.key === 'Enter') {
        ev.preventDefault();
        finish(true, true);
      } else if (ev.key === 'Escape') {
        ev.preventDefault();
        finish(false, true);
      }
    });
    input.addEventListener('blur', () => finish(true, false));
    input.addEventListener('pointerdown', (ev) => ev.stopPropagation());
    input.addEventListener('dblclick', (ev) => ev.stopPropagation());
  }

  readout.addEventListener('pointerdown', (e) => e.stopPropagation());
  readout.addEventListener('dblclick', (e) => {
    e.preventDefault();
    e.stopPropagation();
    startEdit();
  });

  root.addEventListener('keydown', (e) => {
    const big = e.shiftKey ? 10 : 1;
    switch (e.key) {
      case 'ArrowUp':
      case 'ArrowRight':
        commit(current + step * big);
        break;
      case 'ArrowDown':
      case 'ArrowLeft':
        commit(current - step * big);
        break;
      case 'Home':
        commit(spec.min);
        break;
      case 'End':
        commit(spec.max);
        break;
      case 'Escape':
        commit(spec.reset);
        break;
      default:
        return;
    }
    e.preventDefault();
  });

  paint(current);

  return { root, set: paint };
}

// ---------------------------------------------------------------------------
// A switch
// ---------------------------------------------------------------------------

function buildToggle(spec: ToggleSpec, onSet: (v: number) => void): { root: HTMLElement; set(v: number): void } {
  const root = document.createElement('button');
  root.type = 'button';
  root.className = 'control switch';
  root.dataset.id = spec.id;
  root.title = spec.hint;

  const lamp = document.createElement('span');
  lamp.className = 'switch-lamp';
  const label = document.createElement('span');
  label.className = 'switch-label';
  const position = document.createElement('span');
  position.className = 'switch-position';

  root.append(lamp, label, position);

  const offValue = spec.offValue ?? 0;
  const onValue = spec.onValue ?? 1;
  const threshold = spec.threshold ?? 0.5;

  let on = false;
  function paint(v: number) {
    on = v >= threshold;
    root.classList.toggle('on', on);
    root.setAttribute('aria-pressed', String(on));
    label.textContent = spec.label;
    position.textContent = on ? spec.states[1] : spec.states[0];
  }

  root.addEventListener('click', () => {
    const next = on ? offValue : onValue;
    paint(next);
    onSet(next);
  });

  paint(0);
  return { root, set: paint };
}

// ---------------------------------------------------------------------------
// The meter
// ---------------------------------------------------------------------------

interface MeterView {
  root: HTMLElement;
  set(m: MeterState): void;
  tick(dt: number): void;
}

const METER_MAX_DB = 20;

function buildMeter(channel: 0 | 1): MeterView {
  // Each meter smooths its own needle: they are separate instruments, and at Link 0 the
  // two channels move differently.
  let needleDb = 0;
  const letter = channel === 0 ? 'L' : 'R';
  const root = document.createElement('div');
  root.className = 'meter';
  root.dataset.channel = letter;
  root.setAttribute('role', 'meter');
  root.setAttribute('aria-label', `Gain reduction, ${channel === 0 ? 'left' : 'right'} channel`);
  root.setAttribute('aria-valuemin', '0');
  root.setAttribute('aria-valuemax', String(METER_MAX_DB));

  const W = 300;
  const H = 250;
  const cx = W / 2;
  const cy = 196;
  const r = 132;

  const el = svg('svg', { viewBox: `0 0 ${W} ${H}`, class: 'meter-svg' });

  // The face, the arc, the ticks.
  el.append(svg('rect', { x: 0, y: 0, width: W, height: H, rx: 8, class: 'meter-face' }));
  // The inner rule a printed scale sits inside.
  el.append(svg('rect', { x: 7, y: 7, width: W - 14, height: H - 14, rx: 6, class: 'meter-inner' }));
  el.append(svg('path', { d: arc(cx, cy, r, -58, 58), class: 'meter-arc' }));

  // 0 at the right, 20 at the left: a reduction meter rests at zero.
  const angleFor = (db: number) => 58 - (db / METER_MAX_DB) * 116;
  const majors = [0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 16, 20];
  for (const db of majors) {
    const deg = angleFor(db);
    const [x0, y0] = polar(cx, cy, r, deg);
    const [x1, y1] = polar(cx, cy, r - 12, deg);
    el.append(svg('line', { x1: x0, y1: y0, x2: x1, y2: y1, class: 'meter-tick major' }));
    const [lx, ly] = polar(cx, cy, r - 26, deg);
    const text = svg('text', { x: lx, y: ly, class: 'meter-label', 'text-anchor': 'middle', 'dominant-baseline': 'middle' });
    text.textContent = String(db);
    el.append(text);
  }
  for (let db = 0.5; db < METER_MAX_DB; db += 0.5) {
    if (majors.includes(db)) continue;
    const deg = angleFor(db);
    const [x0, y0] = polar(cx, cy, r, deg);
    const [x1, y1] = polar(cx, cy, r - 7, deg);
    el.append(svg('line', { x1: x0, y1: y0, x2: x1, y2: y1, class: 'meter-tick minor' }));
  }

  // The engraved legend and the scale's own name.
  const title = svg('text', { x: cx, y: 44, class: 'meter-title', 'text-anchor': 'middle' });
  title.textContent = 'GAIN REDUCTION';
  el.append(title);
  const unit = svg('text', { x: cx - 88, y: 44, class: 'meter-unit', 'text-anchor': 'middle' });
  unit.textContent = 'dB';
  el.append(unit);

  // The calibration plate: the maker's mark and the valve fitted, engraved in the
  // space under the arc where a real meter carries its serial and its trim.
  const plate = svg('g', { class: 'meter-plate' });
  const maker = svg('text', { x: cx, y: 156, 'text-anchor': 'middle' });
  maker.textContent = 'VARIABLE MU';
  const fitted = svg('text', { x: cx, y: 172, 'text-anchor': 'middle', class: 'meter-fitted' });
  fitted.textContent = state.tubes[state.tube] ?? '';
  plate.append(maker, fitted);
  el.append(plate);

  // The needle.
  const needle = svg('g', { class: 'meter-needle' });
  needle.append(
    svg('line', { x1: cx, y1: cy, x2: cx, y2: cy - (r - 12), class: 'needle-shaft' }),
    svg('circle', { cx, cy, r: 6, class: 'needle-hub' }),
  );
  el.append(needle);

  // The glass: a broad sheen across the window, fixed to the case rather than to
  // the needle, which is what makes the meter read as glass over paper.
  const defs = svg('defs');
  const grad = svg('linearGradient', { id: 'glass', x1: '0', y1: '0', x2: '0.4', y2: '1' });
  for (const [offset, color] of [
    ['0', 'rgba(255,248,232,0.16)'],
    ['0.42', 'rgba(255,248,232,0.03)'],
    ['1', 'rgba(255,248,232,0)'],
  ] as const) {
    grad.append(svg('stop', { offset, 'stop-color': color }));
  }
  defs.append(grad);

  // **The lamp, for the dark plate only.**
  //
  // A backlit VU of this age is lit by one or two small bulbs along the *top edge
  // inside* the window, so the light does not fall from the middle: it starts as a
  // hot amber line just under the frame, runs warm across the top of the face, and
  // drops away quickly. The scale's own printing has to stay black and legible —
  // the light is a band at the top, not a wash over the paper. The bright plate is a
  // meter in daylight and is left exactly as it is; the whole group is hidden unless
  // the dark finish is in use (`.meter-light` in the CSS).
  const lamp = svg('linearGradient', { id: `lamp-${letter}`, x1: '0', y1: '0', x2: '0', y2: '1' });
  for (const [offset, color] of [
    ['0', 'rgba(255, 186, 82, 0.80)'], // the bulbs themselves, at the frame
    ['0.05', 'rgba(255, 200, 108, 0.58)'],
    ['0.13', 'rgba(255, 214, 146, 0.26)'],
    ['0.26', 'rgba(255, 216, 160, 0.08)'],
    ['0.45', 'rgba(255, 214, 160, 0.02)'],
    ['1', 'rgba(255, 210, 150, 0)'],
  ] as const) {
    lamp.append(svg('stop', { offset, 'stop-color': color }));
  }

  // The two bulbs, where a meter of this kind has them: a little in from each corner
  // of the top edge, with the hot centre and a halo that reaches the scale.
  const bulb = svg('radialGradient', { id: `bulb-${letter}` });
  for (const [offset, color] of [
    ['0', 'rgba(255, 246, 214, 0.90)'],
    ['0.22', 'rgba(255, 206, 112, 0.42)'],
    ['0.58', 'rgba(255, 186, 84, 0.10)'],
    ['1', 'rgba(255, 180, 80, 0)'],
  ] as const) {
    bulb.append(svg('stop', { offset, 'stop-color': color }));
  }

  // The corners and the bottom keep a warm shadow: the light is behind the paper, so
  // the edges of the window are where it dies.
  const vignette = svg('radialGradient', { id: `vig-${letter}`, cx: '0.5', cy: '0.06', r: '1.02' });
  for (const [offset, color] of [
    ['0', 'rgba(74, 46, 10, 0)'],
    ['0.55', 'rgba(70, 42, 8, 0.05)'],
    ['0.85', 'rgba(58, 32, 4, 0.14)'],
    ['1', 'rgba(44, 24, 2, 0.30)'],
  ] as const) {
    vignette.append(svg('stop', { offset, 'stop-color': color }));
  }
  defs.append(lamp, bulb, vignette);
  el.insertBefore(defs, el.firstChild);

  // The light sits over the printed scale and under the needle, in the order it
  // really falls.
  const light = svg('g', { class: 'meter-light' });
  light.append(
    // The window's lip: a lit meter sits behind a dark aperture, and that shadow at
    // the edge is half of what makes the paper look lit from inside.
    svg('rect', { x: 4, y: 4, width: W - 8, height: H - 8, rx: 6, class: 'meter-lip' }),
    svg('rect', { x: 0, y: 0, width: W, height: H, rx: 8, fill: `url(#lamp-${letter})` }),
    svg('rect', { x: 0, y: 0, width: W, height: H, rx: 8, fill: `url(#vig-${letter})` }),
    svg('ellipse', { cx: cx - 74, cy: 10, rx: 66, ry: 26, fill: `url(#bulb-${letter})` }),
    svg('ellipse', { cx: cx + 74, cy: 10, rx: 66, ry: 26, fill: `url(#bulb-${letter})` }),
    // A soft glare off the glass just under the frame, which every lit meter has.
    svg('rect', { x: 10, y: 9, width: W - 20, height: 7, rx: 4, class: 'meter-glare' }),
  );
  el.insertBefore(light, needle);

  el.append(svg('rect', { x: 0, y: 0, width: W, height: H * 0.55, rx: 10, class: 'meter-glass' }));

  root.append(el);

  const channelMark = document.createElement('span');
  channelMark.className = 'meter-channel';
  channelMark.textContent = letter;
  root.append(channelMark);

  const caption = document.createElement('div');
  caption.className = 'meter-caption';
  const grReadout = document.createElement('span');
  grReadout.className = 'gr-readout';
  grReadout.textContent = '0.0';
  const grUnit = document.createElement('span');
  grUnit.className = 'gr-unit';
  grUnit.textContent = 'dB';
  caption.append(grReadout, grUnit);
  root.append(caption);

  function set(m: MeterState) {
    meter = m;
  }

  function tick(dt: number) {
    // The needle is a moving-coil instrument: it lags the signal. 300 ms to
    // settle is what the original panel specified, and what makes a GR meter
    // readable rather than a flickering line.
    const target = Math.min(METER_MAX_DB, Math.max(0, meter.reduction[channel]));
    const k = 1 - Math.exp(-dt / 0.13);
    needleDb += (target - needleDb) * k;
    const deg = angleFor(needleDb);
    needle.setAttribute('transform', `rotate(${deg.toFixed(2)} ${cx} ${cy})`);
    grReadout.textContent = needleDb.toFixed(1);
    root.setAttribute('aria-valuenow', needleDb.toFixed(1));
  }

  // Paint the rest position now. An editor that is never shown — a hidden
  // document, a host that opens the panel offscreen — must still draw a needle
  // at 0 dB rather than one pointing at 12 o'clock.
  tick(0);

  return { root, set, tick };
}

// ---------------------------------------------------------------------------
// The valve window
// ---------------------------------------------------------------------------

interface ValveView {
  /** Show the valve at this position of the selector. */
  set(tube: number): void;
  /** Feed it the input level, 0…1, and let it glow. */
  glow(level: number, dt: number): void;
}

/**
 * **The valve, in the middle of the plate.**
 *
 * Five photographs, one per valve, stacked and cross-faded as the Tube control
 * moves: what is behind the glass is the valve the engine is actually running. The
 * window is lit by two things — the filament, which never goes out while the unit is
 * powered, and the signal, which makes it bloom. That is not decoration: an
 * instrument that shows nothing while it works reads as a picture of an instrument.
 */
function buildValve(): ValveView | null {
  const slotEl = el<HTMLElement>('valve-slot');
  const found = el<HTMLElement>('valve-window');
  if (!slotEl || !found) return null;
  const slot: HTMLElement = slotEl;
  const win: HTMLElement = found;

  const layers = Array.from(win.querySelectorAll<HTMLElement>('.valve-photo'));
  const name = el('valve-name');

  // The signal's level, smoothed: a needle's worth of lag, so a transient glows
  // and falls back rather than strobing.
  let level = 0;
  let shown = -1;

  function set(tube: number) {
    const i = Math.max(0, Math.min(layers.length - 1, Math.round(tube)));
    if (i === shown) return;
    shown = i;
    layers.forEach((l, n) => l.classList.toggle('on', n === i));
    const label = state.tubes[i] ?? '';
    if (name) name.textContent = label;
    // The meter plates carry the fitted valve too, and they are drawn before the
    // state arrives, so they are refreshed here rather than at build time.
    document
      .querySelectorAll<SVGTextElement>('.meter-fitted')
      .forEach((fitted) => (fitted.textContent = label));
  }

  /** The last level written to the page, so a still needle does not repaint. */
  let written = -1;

  /** How far a full-scale signal is from the meter's own RMS figure. A sine at full
   *  scale has an RMS of 0.707; a loud master sits near 0.3–0.5. This lifts a real mix
   *  into the top of the range while keeping silence at exactly zero. */
  const LEVEL_GAIN = 2.2;

  function glow(input: number, dt: number) {
    // **Proportional to the input, and nothing else.** No dB curve, no floor, no idle
    // value: silence is dark, and the light rises in step with the signal. The only
    // shaping is the smoothing below, which is a physical lamp's own inertia rather
    // than a curve — rise and fall at the same rate, so a transient is a flash and a
    // sustained passage is a steady glow.
    const target = Math.max(0, Math.min(1, input * LEVEL_GAIN));
    const k = 1 - Math.exp(-dt / 0.12);
    level += (target - level) * k;
    // **Silence is exactly zero.** An exponential decay only approaches the target, so
    // a valve that should be dark would settle at a hundredth of a level and keep a
    // faint glow for ever. Once it is within a rounding error of nothing, it is nothing.
    if (target === 0 && level < 0.006) level = 0;
    // The glow is a `filter` on a photograph, which is not free: writing it every
    // frame would repaint the window sixty times a second for a change nobody can
    // see. A thousandth of the scale is well below that, and the needle poll is 30 Hz.
    const settled = Math.abs(level - written) < 0.004;
    if (settled) return;
    written = level;
    // **On the slot, not the window.** The slot owns the halo cast on the plate and the
    // window owns the glass; one variable on their common parent drives both, so the
    // light inside the valve and the light it throws can never disagree.
    slot.style.setProperty('--level', level.toFixed(3));
  }

  set(state.tube);
  return { set, glow };
}

let valveView: ValveView | null = null;

/** Repaint the valve window from the state, whoever moved the selector. */
function paintValve(): void {
  valveView?.set(state.tube);
}

// ---------------------------------------------------------------------------
// Build the page
// ---------------------------------------------------------------------------

function build(): { meters: MeterView[] } {
  const stage = document.querySelector<HTMLElement>('.stage');
  if (!stage) throw new Error('the panel has no .stage element');

  const bank = stage.querySelector<HTMLElement>('.bank');
  if (!bank) throw new Error('the panel has no .bank element');

  // The valve selector's names come from the engine, not from the build.
  for (const spec of CONTROLS) {
    if (spec.id === 'tube' && state.tubes.length) spec.steps = state.tubes;
    if (spec.id === 'recovery' && state.recoveries.length) {
      spec.steps = state.recoveries.map((ms) => `${ms / 1000}`);
    }
    const view = buildKnob(spec, (v) => setParam(spec.id, v));
    // The bank is a three-by-three grid with the valve window in the middle; each
    // control is placed by name so the table above reads in signal order and the
    // plate reads in the order a hand reaches for it.
    const at = GRID[spec.id];
    if (at) {
      view.root.style.gridColumn = String(at[0]);
      view.root.style.gridRow = String(at[1]);
    }
    bank.append(view.root);
    views.set(spec.id, { spec, paint: view.set });
  }

  // The valve, behind its window, in the middle of the bank.
  valveView = buildValve();

  for (const spec of TOGGLES) {
    const view = buildToggle(spec, (v) => setParam(spec.id, v));
    (stage.querySelector<HTMLElement>('.rail-mid') ?? stage).append(view.root);
    views.set(spec.id, { spec, paint: view.set });
  }

  // Two meters, one per channel: the outer bays are what a stereo unit has there.
  const bays = Array.from(stage.querySelectorAll<HTMLElement>('.bay'));
  const meters: MeterView[] = [buildMeter(0), buildMeter(1)];
  meters.forEach((m, i) => {
    if (bays[i]) bays[i].append(m.root);
    else stage.append(m.root);
  });

  // The pilot lamp, with its engraved legend beside it.
  const railLeft = stage.querySelector<HTMLElement>('.rail-left');
  if (railLeft && !railLeft.querySelector('.power')) {
    const power = document.createElement('button');
    power.className = 'power';
    power.type = 'button';
    power.setAttribute('aria-pressed', 'true');
    power.setAttribute('aria-label', 'Power');
    power.title = 'Power. Off is a true bypass.';
    const legend = document.createElement('span');
    legend.className = 'power-legend';
    legend.textContent = 'Power';
    railLeft.append(power, legend);
    // **The lamp is the Power parameter, and nothing else.** It does not light
    // itself: it asks the host to switch the unit on or off, and the echo paints it.
    // One state, one path — which is the only way the plate and the audio can never
    // disagree about whether the unit is on. With no host to answer, a page of its
    // own still lights it (the site's live panel).
    const toggle = () => {
      const next = !state.power;
      setParam('power', next ? 1 : 0);
      if (!hasHost) {
        state.power = next;
        paintPower();
      }
    };
    power.addEventListener('click', toggle);
    power.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        toggle();
      }
    });
  }

  const railRight = stage.querySelector<HTMLElement>('.rail-right');
  if (railRight && !railRight.querySelector('.rail-note')) {
    const note = document.createElement('span');
    note.className = 'rail-note';
    // The maker's mark, where a real unit of this class stamps its model number.
    note.textContent = 'NIKKOID';
    railRight.append(note);
  }

  return { meters };
}

// ---------------------------------------------------------------------------
// The API the engine calls
// ---------------------------------------------------------------------------

let meterViews: MeterView[] = [];

/** Write one value into the state and repaint just that control.
 *
 * The engine echoes what the host actually stored, so this is the only path by
 * which the panel learns a clamped or stepped value — including from automation
 * the player never touched. */
function applyValue(id: ParamId, value: number) {
  switch (id) {
    case 'limit':
      state.limit = value >= 0.5;
      break;
    case 'schp':
      state.schp = value >= 0.5;
      break;
    case 'power':
      state.power = value >= 0.5;
      break;
    case 'recovery':
      state.recovery = Math.round(value);
      break;
    case 'tube':
      state.tube = Math.round(value);
      break;
    case 'input':
      state.input = value;
      break;
    case 'thresh':
      state.thresh = value;
      break;
    case 'attack':
      state.attack = value;
      break;
    case 'output':
      state.output = value;
      break;
    case 'link':
      state.link = value;
      break;
    case 'valve':
      state.valve = value;
      break;
  }
  // **Not while the pointer holds it.** The echo says what the host stored a moment
  // ago; the hand says what the player wants. Painting the echo mid-drag is what made
  // a knob jump back under the pointer.
  if (!held.has(id)) views.get(id)?.paint(value);
  if (id === 'tube') paintValve();
  paintPower();
}

function paintAll() {
  for (const [id, view] of views) {
    if (held.has(id)) continue;
    const v = valueOf(state, id);
    view.paint(v);
  }
  paintValve();
  paintPower();
}

/** The pilot lamp, from the one fact that decides it. */
function paintPower(): void {
  document.body.classList.toggle('powered', state.power);
  const power = document.querySelector<HTMLElement>('.power');
  power?.classList.toggle('on', state.power);
  power?.setAttribute('aria-pressed', String(state.power));
}

// ---------------------------------------------------------------------------
// The session: the update check, the reminder, the registration box
// ---------------------------------------------------------------------------

const SITE = 'https://variablemu.nikkoid.com';
// The download block is a section of the site's front page, not a page of its own.
const DOWNLOADS_URL = `${SITE}/#downloads`;
const TERMS_URL = `${SITE}/terms.html`;
const CHANGELOG_URL = `${SITE}/changelog.html`;
const VERSION_URL = `${SITE}/version.js`;

/** The running version, from the host. */
let appVersion = '';

/** The price the reminder and the registration box quote. */
let priceText = '$49';

/** Whether this copy is registered, as the host last said. */
let licensed = false;

/** The reminder's interval, from the host (ten minutes). */
let nagEvery = 10 * 60 * 1000;
let nagTimer = 0;

/** The update notice must not be asked for twice in one page. */
let updateAsked = false;

/** Set by the Refresh button, so the `status` reply knows to show its result box. */
let refreshWanted = false;

function el<T extends HTMLElement>(id: string): T | null {
  return document.getElementById(id) as T | null;
}

function isOpen(modal: HTMLElement | null): boolean {
  return !!modal && modal.classList.contains('open');
}

function closeModal(modal: HTMLElement | null): void {
  modal?.classList.remove('open');
}

/** One line at the foot of the panel, for a refusal or a URL. */
function flash(text: string): void {
  const box = el('toast');
  if (!box || !text) return;
  box.textContent = text;
  box.hidden = false;
  window.clearTimeout((flash as unknown as { t?: number }).t);
  (flash as unknown as { t?: number }).t = window.setTimeout(() => {
    box.hidden = true;
  }, 4200);
}

/** Whether `a` is a newer version than `b` ("0.1.10" > "0.1.9"). */
function isNewer(a: string, b: string): boolean {
  const pa = String(a).split(/[.\-+]/).map((n) => parseInt(n, 10) || 0);
  const pb = String(b).split(/[.\-+]/).map((n) => parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const x = pa[i] || 0;
    const y = pb[i] || 0;
    if (x !== y) return x > y;
  }
  return false;
}

/** Once per session: read the published version and offer the download page if
 *  it is newer. A script, not a fetch, so the site needs no CORS headers. */
function checkForUpdate(): void {
  if (updateAsked || !appVersion) return;
  updateAsked = true;
  markUpdateChecked();
  (window as unknown as { VariableMULatest?: (info: { version?: string }) => void }).VariableMULatest = (info) => {
    if (info && info.version && isNewer(info.version, appVersion)) showUpdate(info.version);
  };
  const s = document.createElement('script');
  s.src = `${VERSION_URL}?t=${Date.now()}`;
  s.async = true;
  s.onload = s.onerror = () => s.remove();
  document.head.appendChild(s);
}

function showUpdate(version: string): void {
  const title = el('upd-new');
  const cur = el('upd-cur');
  if (title) title.textContent = version;
  if (cur) cur.textContent = appVersion;
  el('update')?.classList.add('open');
}

function scheduleNag(ms: number): void {
  window.clearTimeout(nagTimer);
  if (licensed) return;
  nagTimer = window.setTimeout(showNag, Math.max(1000, ms));
}

/** The reminder: the host mutes the output while it is on screen. */
function showNag(): void {
  const box = el('nag');
  if (licensed || isOpen(box)) return;
  // Never on top of the update notice: wait until it is answered.
  if (isOpen(el('update'))) {
    nagTimer = window.setTimeout(showNag, 3000);
    return;
  }
  const p = el('nag-price');
  if (p) p.textContent = priceText;
  box?.classList.add('open');
  nag(true);
}

function hideNag(): void {
  const box = el('nag');
  if (!isOpen(box)) return;
  closeModal(box);
  nag(false);
  scheduleNag(nagEvery);
}

/** The device numbers last reported, so a `session` reply does not blank them. */
let currentDevices: Devices | null = null;

/** Paint the registration mark and the registration box from one fact. */
function renderLicence(who: string | null, devices: Devices | null = null): void {
  licensed = !!who;
  // Only a licence reply carries the numbers; the launch `session` does not, and
  // wiping them there would offer "Activate" to a computer that already has a slot.
  if (devices) currentDevices = devices;
  else if (!licensed) currentDevices = null;
  const chip = el('lic-chip');
  if (chip) {
    chip.textContent = who ? 'Registered' : 'Unregistered';
    chip.title = who ? `Registered to ${who}` : 'Registration';
    chip.classList.toggle('ok', licensed);
  }
  const state = el('reg-state');
  if (state) {
    state.textContent = who ? `Registered to ${who}` : 'Unregistered';
    state.classList.toggle('ok', licensed);
  }
  const note = el('reg-note');
  if (note) {
    // Registered copies also say how many of the licence's computers are in use
    // (three per seat). The numbers are the ones the server gave at registration,
    // so they are shown offline too.
    const devices_line = licensed && currentDevices ? ` ${deviceLine(currentDevices)}` : '';
    note.textContent = who
      ? `This copy is registered.${devices_line} The form below registers a different key on this machine.`
      : 'The licence key is the one e-mailed after the purchase. Name and e-mail must be typed exactly as they were given at the order.';
  }
  const remove = el<HTMLButtonElement>('reg-remove');
  if (remove) remove.hidden = !licensed;
  // A licence from before device counting (or a company .key) holds no slot yet:
  // offer to take one. Once it has, the button becomes Refresh.
  const activate = el<HTMLButtonElement>('reg-activate');
  if (activate) activate.hidden = !licensed || !!currentDevices;
  const refresh = el<HTMLButtonElement>('reg-refresh');
  if (refresh) refresh.hidden = !licensed || !currentDevices;
  if (licensed) {
    // No reminder, and nothing to mute.
    window.clearTimeout(nagTimer);
    closeModal(el('nag'));
    nag(false);
  }
}

function showRegister(): void {
  el('register')?.classList.add('open');
  el<HTMLInputElement>('reg-name')?.focus();
  // **Ask the server first.** Registration is the one step that needs the network, and
  // it must never be a mystery discovered after the key is typed: an offline machine,
  // or an address that has been redirected, is reported here before the form is used.
  void checkLicenceServer();
}

/** Ask the host whether the licence server answers, and that it is the real one. */
function checkLicenceServer(): void {
  const line = el('reg-net-state');
  const hint = el('reg-net-hint');
  const retry = el<HTMLButtonElement>('reg-net-retry');
  if (line) {
    line.textContent = 'Checking the licence server...';
    line.classList.remove('bad');
  }
  if (hint) hint.hidden = true;
  if (retry) retry.hidden = true;
  el('reg-net')?.classList.remove('bad');
  checkLicense();
}

/**
 * The answer to `license.check`, drawn in the registration box.
 *
 * Success is one quiet line; failure says why — the host's words, verbatim — and
 * repeats that the network is needed for registration only, with Try again. Nothing was
 * attempted, so this is not a Success/Failed result box.
 */
function paintServerCheck(error: string | null): void {
  const line = el('reg-net-state');
  const hint = el('reg-net-hint');
  const retry = el<HTMLButtonElement>('reg-net-retry');
  el('reg-net')?.classList.toggle('bad', !!error);
  if (line) {
    line.classList.toggle('bad', !!error);
    line.textContent = error ?? 'The licence server answered, and it is the real one.';
  }
  if (hint) hint.hidden = !error;
  if (retry) retry.hidden = !error;
}

/**
 * **What a licence action did.** Register, unregister and activate each end here:
 * a box that says Success or Failed, with the reason when it failed and the device
 * count when it worked. It stays until it is read — a licence action the customer
 * cannot see the outcome of is indistinguishable from nothing happening, which is
 * exactly the complaint this answers.
 */
function showLicenceResult(ok: boolean, title: string, lines: string[]): void {
  const box = el('lic-result');
  if (!box) return;
  const mark = el('licr-mark');
  if (mark) {
    mark.textContent = ok ? '✓' : '✗';
    mark.dataset.ok = ok ? '1' : '0';
  }
  const head = el('licr-title');
  if (head) {
    head.textContent = title;
    head.classList.toggle('ok', ok);
  }
  for (let i = 0; i < 3; i++) {
    const p = el('licr-line' + (i + 1));
    if (!p) continue;
    p.textContent = lines[i] ?? '';
    p.hidden = !lines[i];
  }
  box.classList.add('open');
  el<HTMLButtonElement>('licr-ok')?.focus();
}

/** The line every licence report carries when the host gave the numbers. */
function deviceLine(devices: Devices | null): string {
  if (!devices) return '';
  return `${devices.used} of ${devices.total} computers used, ${devices.left} left.`;
}

// ---------------------------------------------------------------------------
// The finish
// ---------------------------------------------------------------------------

type Finish = 'bright' | 'dark';

/** The finish in use. The `<head>` of the page has already applied the saved one, so
 *  this only has to read back what it decided. */
function currentFinish(): Finish {
  return document.documentElement.dataset.theme === 'dark' ? 'dark' : 'bright';
}

function setFinish(finish: Finish, remember = true): void {
  document.documentElement.dataset.theme = finish;
  const btn = el<HTMLButtonElement>('theme-btn');
  if (btn) btn.setAttribute('aria-pressed', String(finish === 'dark'));
  if (!remember) return;
  try {
    localStorage.setItem('vmu.finish', finish);
  } catch {
    // A webview with storage disabled simply forgets the choice between sessions.
  }
}

/**
 * A finish the page around us asked for.
 *
 * The site embeds this page in its hero and wants the plate to wear the same finish as
 * the page: dark site, dark instrument. That is the parent's request, not the user's
 * choice, so it is applied without being saved — the saved finish and the machine's own
 * setting never move.
 *
 * Two messages arrive from the parent, and they are different things:
 *   `vmuTheme`   — what the page is wearing. Applied on load and whenever the reader
 *                  switches the page, so the instrument always matches the room.
 *   `vmuFinish`  — a *hover*: show the other finish for as long as the pointer is on
 *                  the plate, then put the page's own back.
 */
let pageFinish: Finish | null = null;
let hoveringOther = false;

function watchParent(): void {
  window.addEventListener('message', (e: MessageEvent) => {
    // Only the page that embeds us — the parent window itself. The origin is not
    // checked: a page opened from disk has no usable origin at all, and the only
    // things these messages can do are choose a finish, so the sender's identity buys
    // nothing here beyond being the frame's parent.
    if (e.source !== window.parent) return;
    const msg = e.data as { vmuTheme?: string; vmuFinish?: string } | null;
    if (!msg || typeof msg !== 'object') return;

    if (msg.vmuTheme === 'bright' || msg.vmuTheme === 'dark') {
      pageFinish = msg.vmuTheme;
      // A hover in progress wins until the pointer leaves; otherwise follow the page.
      if (!hoveringOther) setFinish(pageFinish, false);
    }

    if (msg.vmuFinish === 'show') {
      hoveringOther = true;
      const base = pageFinish ?? currentFinish();
      setFinish(base === 'dark' ? 'bright' : 'dark', false);
    } else if (msg.vmuFinish === 'restore') {
      hoveringOther = false;
      setFinish(pageFinish ?? currentFinish(), false);
    }
  });
}

/** The maker's sheet: what this is, who made it, the version, the socials. */
function showInfo(): void {
  const v = el('info-ver');
  // The host announces the version with the session; until then the mark keeps
  // the one it was built with.
  if (v && appVersion) v.textContent = `v${appVersion}`;
  el('info')?.classList.add('open');
}

// ---------------------------------------------------------------------------
// The right-click menu
// ---------------------------------------------------------------------------
//
// **There is no web page here.** A browser's own menu — Back, Reload, Save as,
// Inspect — names the technology this is built on and offers things this instrument
// does not do, so it never appears: not on the plate, not in a dialog, not in a
// field. The plate's menu is the top bar's doors, in the same order; a text field
// gets a field menu instead, because pasting a licence key is the whole point there.

/** Place a menu where the pointer is, kept inside the window. */
function openMenuAt(menu: HTMLElement | null, x: number, y: number): void {
  if (!menu) return;
  closeMenus();
  menu.hidden = false;
  // Measure after showing, so the menu can be kept inside the window.
  const box = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(4, Math.min(x, window.innerWidth - box.width - 4))}px`;
  menu.style.top = `${Math.max(4, Math.min(y, window.innerHeight - box.height - 4))}px`;
  menu.querySelector<HTMLElement>('.ctx-item:not([hidden])')?.focus();
}

function closeMenus(): void {
  for (const id of ['ctx', 'ctx-edit']) {
    const menu = el(id);
    if (menu) menu.hidden = true;
  }
}

/** The field the menu was opened on: what cut, copy and paste act on. */
let menuField: HTMLInputElement | HTMLTextAreaElement | null = null;

function openFieldMenu(x: number, y: number, field: HTMLInputElement | HTMLTextAreaElement): void {
  menuField = field;
  const has = field.value.length > 0 && field.selectionStart !== field.selectionEnd;
  const cut = el<HTMLButtonElement>('ctx-cut');
  const copy = el<HTMLButtonElement>('ctx-copy');
  if (cut) cut.hidden = !has;
  if (copy) copy.hidden = !has;
  openMenuAt(el('ctx-edit'), x, y);
}

/**
 * The plate's menu, with the top bar's doors.
 *
 * A page with no host has no registration and no patch list to open, so those items
 * are absent rather than dead — the same rule the top bar follows.
 */
function openPlateMenu(x: number, y: number): void {
  const patches = el<HTMLButtonElement>('ctx-patches');
  if (patches) patches.hidden = !hasHost;
  const register = el<HTMLButtonElement>('ctx-register');
  if (register) register.hidden = !hasHost;
  const info = el<HTMLButtonElement>('ctx-info');
  if (info) info.hidden = !hasHost;
  const sep = el('ctx-sep');
  if (sep) sep.hidden = !hasHost;
  const finish = el<HTMLButtonElement>('ctx-finish');
  if (finish) finish.textContent = currentFinish() === 'dark' ? 'Bright finish' : 'Dark finish';
  openMenuAt(el('ctx'), x, y);
}

// ---------------------------------------------------------------------------
// The patch browser
// ---------------------------------------------------------------------------

/** Every control a patch sets, in the order it is written. */
const PATCH_IDS: ParamId[] = [
  'input',
  'thresh',
  'output',
  'attack',
  'recovery',
  'limit',
  'link',
  'schp',
  'tube',
  'valve',
  'power',
];

/** The list the host last sent. */
let patches: Patch[] = [];

/**
 * **What the panel looked like before the browser opened.**
 *
 * Preview is a real change — it is written to the host so it can be *heard* — so
 * Cancel has to be able to put back exactly what was there, including the finish
 * and including a control the patch does not carry. That is this snapshot.
 */
let patchBase: { values: [ParamId, number][]; finish: Finish } | null = null;
/** The patch being auditioned, or null. */
let patchSelected: string | null = null;

function patchValue(patch: Patch, id: ParamId): number | null {
  const raw = patch.params[id];
  if (typeof raw === 'number') return raw;
  if (typeof raw === 'boolean') return raw ? 1 : 0;
  return null;
}

function snapshotPanel() {
  const values: [ParamId, number][] = [];
  for (const id of PATCH_IDS) values.push([id, valueOf(state, id)]);
  patchBase = { values, finish: currentFinish() };
}

/** Write a snapshot back to the host, one control at a time, as a hand would. */
function restorePanel(base: { values: [ParamId, number][]; finish: Finish }): void {
  for (const [id, v] of base.values) setParam(id, v);
  setFinish(base.finish, false);
}

function showPatches(): void {
  if (!hasHost) return;
  // One sheet at a time: the reminder mutes the sound it is meant to be auditioning.
  if (isOpen(el('nag')) || isOpen(el('update')) || isOpen(el('register'))) return;
  snapshotPanel();
  patchSelected = null;
  el('patches')?.classList.add('open');
  const now = el('pat-now');
  if (now) now.textContent = 'No patch selected';
  const st = el('pat-state');
  if (st) st.textContent = '';
  const apply = el<HTMLButtonElement>('pat-apply');
  if (apply) apply.disabled = true;
  const del = el<HTMLButtonElement>('pat-delete');
  if (del) del.hidden = true;
  paintPatchRows();
  listPresets();
}

/** Preview one patch: write it, and remember that it is only a preview. */
function previewPatch(patch: Patch): void {
  if (!patchBase) return;
  for (const id of PATCH_IDS) {
    // **A patch sets the sound, not the switch.** The power switch belongs to the
    // room, not to a setting: a patch that switched the unit off would look like a
    // broken plug-in. It is still snapshotted, so Cancel puts it back.
    if (id === 'power') continue;
    const v = patchValue(patch, id);
    if (v !== null) setParam(id, v);
  }
  // A patch carries the finish it was made in. Previewing does not save it: that is
  // Apply's business, and Cancel must be able to put the plate back.
  setFinish(patch.finish === 'dark' ? 'dark' : 'bright', false);
  patchSelected = patch.name;
  paintPatchRows();
  const now = el('pat-now');
  if (now) now.textContent = patch.name;
  const st = el('pat-state');
  if (st) st.textContent = 'Playing this patch — Apply keeps it, Cancel puts everything back.';
  const apply = el<HTMLButtonElement>('pat-apply');
  if (apply) apply.disabled = false;
  const del = el<HTMLButtonElement>('pat-delete');
  if (del) {
    del.hidden = patch.factory;
    del.textContent = 'Delete this patch';
  }
}

function applyPatch(): void {
  if (!patchSelected) return;
  // The finish becomes the saved one, exactly as pressing the top bar's mark would.
  setFinish(currentFinish(), true);
  const name = patchSelected;
  patchBase = null;
  patchSelected = null;
  closeModal(el('patches'));
  flash(`${name} applied.`);
}

function cancelPatches(): void {
  if (patchBase) restorePanel(patchBase);
  patchBase = null;
  patchSelected = null;
  closeModal(el('patches'));
}

function paintPatchRows(): void {
  const factory = el<HTMLOListElement>('pat-factory');
  const user = el<HTMLOListElement>('pat-user');
  if (!factory || !user) return;
  factory.textContent = '';
  user.textContent = '';

  for (const patch of patches) {
    const li = document.createElement('li');
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'pat-row';
    btn.textContent = patch.name;
    btn.classList.toggle('sel', patch.name === patchSelected);
    btn.setAttribute('aria-pressed', String(patch.name === patchSelected));
    btn.addEventListener('click', () => previewPatch(patch));
    li.append(btn);
    (patch.factory ? factory : user).append(li);
  }
  const empty = el('pat-empty');
  if (empty) empty.hidden = patches.some((p) => !p.factory);
}

function saveCurrentPatch(): void {
  const field = el<HTMLInputElement>('pat-name');
  const name = field?.value.trim() ?? '';
  if (!name) {
    flash('Give the patch a name.');
    field?.focus();
    return;
  }
  savePreset(name, currentFinish());
  if (field) field.value = '';
}

function deleteCurrentPatch(): void {
  const btn = el<HTMLButtonElement>('pat-delete');
  if (!btn || !patchSelected) return;
  // Two presses: a patch is the player's work, and one stray click must not take it.
  if (btn.dataset.armed !== '1') {
    btn.dataset.armed = '1';
    btn.textContent = 'Press again to delete';
    window.setTimeout(() => {
      btn.dataset.armed = '';
      btn.textContent = 'Delete this patch';
    }, 4000);
    return;
  }
  deletePreset(patchSelected);
  btn.dataset.armed = '';
  btn.textContent = 'Delete this patch';
  patchSelected = null;
  const apply = el<HTMLButtonElement>('pat-apply');
  if (apply) apply.disabled = true;
  const now = el('pat-now');
  if (now) now.textContent = 'No patch selected';
  const st = el('pat-state');
  if (st) st.textContent = '';
}

function submitRegistration(): void {
  const name = el<HTMLInputElement>('reg-name')?.value.trim() ?? '';
  const email = el<HTMLInputElement>('reg-email')?.value.trim() ?? '';
  const key = el<HTMLTextAreaElement>('reg-key')?.value.trim() ?? '';
  if (!name || !email) {
    showLicenceResult(false, 'Failed', ['Please enter the name and the e-mail address of the order.', 'Nothing was changed.']);
    (name ? el('reg-email') : el('reg-name'))?.focus();
    return;
  }
  if (!key) {
    showLicenceResult(false, 'Failed', ['Paste the licence key from the order e-mail.', 'Nothing was changed.']);
    el('reg-key')?.focus();
    return;
  }
  const btn = el<HTMLButtonElement>('reg-submit');
  if (btn) btn.disabled = true;
  registerLicense(name, email, key);
  // The reply re-enables the button: the host answers in the same turn.
  window.setTimeout(() => {
    if (btn) btn.disabled = false;
  }, 1200);
}

function bindSessionUi(): void {
  el('lic-chip')?.addEventListener('click', () => {
    askLicense();
    showRegister();
  });
  el('nag-buy')?.addEventListener('click', () => {
    buyLicense();
    hideNag();
  });
  el('nag-register')?.addEventListener('click', () => {
    hideNag();
    askLicense();
    showRegister();
  });
  el('nag-continue')?.addEventListener('click', hideNag);
  el('upd-download')?.addEventListener('click', () => {
    openPage(DOWNLOADS_URL);
    closeModal(el('update'));
  });
  el('upd-later')?.addEventListener('click', () => closeModal(el('update')));
  el('reg-submit')?.addEventListener('click', submitRegistration);
  // Re-run the server check without closing the box, so a customer who plugged the
  // cable back in does not have to reopen the registration window.
  el('reg-net-retry')?.addEventListener('click', checkLicenceServer);
  el('reg-buy')?.addEventListener('click', () => buyLicense());
  el('reg-remove')?.addEventListener('click', () => unregisterLicense());
  el('reg-activate')?.addEventListener('click', () => activateLicense());
  el('reg-refresh')?.addEventListener('click', () => {
    refreshWanted = true;
    askLicense();
  });
  el('licr-ok')?.addEventListener('click', () => closeModal(el('lic-result')));
  el('reg-close')?.addEventListener('click', () => closeModal(el('register')));
  el('reg-x')?.addEventListener('click', () => closeModal(el('register')));
  el('reg-terms')?.addEventListener('click', () => openPage(TERMS_URL));
  el('reg-site')?.addEventListener('click', () => openPage(SITE));
  el('info-btn')?.addEventListener('click', showInfo);
  el('info-x')?.addEventListener('click', () => closeModal(el('info')));
  el('info-register')?.addEventListener('click', () => {
    closeModal(el('info'));
    askLicense();
    showRegister();
  });
  el('info-buy')?.addEventListener('click', () => buyLicense());
  el('info-site')?.addEventListener('click', () => openPage(SITE));
  el('info-terms')?.addEventListener('click', () => openPage(TERMS_URL));
  el('info-changelog')?.addEventListener('click', () => openPage(CHANGELOG_URL));

  // A key pasted into the textarea: Enter does not submit, because a key has no
  // Enter in it and the field is multi-line on purpose.
  el('reg-key')?.addEventListener('keydown', (e) => {
    if ((e as KeyboardEvent).key === 'Enter' && ((e as KeyboardEvent).ctrlKey || (e as KeyboardEvent).metaKey)) {
      e.preventDefault();
      submitRegistration();
    }
  });

  el('ctx-patches')?.addEventListener('click', () => {
    closeMenus();
    showPatches();
  });
  el('ctx-register')?.addEventListener('click', () => {
    closeMenus();
    askLicense();
    showRegister();
  });
  el('ctx-info')?.addEventListener('click', () => {
    closeMenus();
    showInfo();
  });
  el('ctx-finish')?.addEventListener('click', () => {
    closeMenus();
    setFinish(currentFinish() === 'dark' ? 'bright' : 'dark');
  });

  // ---- the field menu ---------------------------------------------------
  el('ctx-cut')?.addEventListener('click', () => {
    closeMenus();
    menuField?.focus();
    document.execCommand('cut');
  });
  el('ctx-copy')?.addEventListener('click', () => {
    closeMenus();
    menuField?.focus();
    document.execCommand('copy');
  });
  el('ctx-paste')?.addEventListener('click', () => {
    const field = menuField;
    closeMenus();
    if (!field) return;
    field.focus();
    // The clipboard API first, because `execCommand('paste')` is refused to page
    // content by every modern engine. When neither is allowed — a webview with the
    // clipboard walled off — say so, rather than doing nothing.
    const insert = (text: string) => {
      const start = field.selectionStart ?? field.value.length;
      const end = field.selectionEnd ?? start;
      field.setRangeText(text, start, end, 'end');
      field.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const clip = navigator.clipboard as Clipboard | undefined;
    if (clip && clip.readText) {
      clip.readText().then(insert, () => fallback());
    } else {
      fallback();
    }
    function fallback() {
      flash('Press Ctrl+V to paste into this field.');
    }
  });
  el('ctx-selectall')?.addEventListener('click', () => {
    closeMenus();
    menuField?.focus();
    menuField?.select();
  });

  // ---- one handler for every right-click --------------------------------
  //
  // Capture, so nothing on the page can swallow it first, and `preventDefault`
  // unconditionally: the browser's own menu — the one that says "this is a web
  // page" — is not shown anywhere, in a field or out of one.
  document.addEventListener(
    'contextmenu',
    (e) => {
      e.preventDefault();
      const target = e.target as HTMLElement | null;
      // A text field keeps its own menu **wherever it is** — the licence key is
      // typed into a field inside the registration sheet, and pasting there is the
      // whole reason the field menu exists.
      const field = target?.closest('input, textarea') as
        | HTMLInputElement
        | HTMLTextAreaElement
        | null;
      if (field) {
        openFieldMenu(e.clientX, e.clientY, field);
        return;
      }
      // The plate's menu belongs to the plate: over a sheet, no menu at all. A sheet
      // is answered with its own buttons.
      if (target && target.closest('.modal')) {
        closeMenus();
        return;
      }
      openPlateMenu(e.clientX, e.clientY);
    },
    { capture: true },
  );

  // A press anywhere else closes a menu before it does anything else.
  document.addEventListener(
    'pointerdown',
    (e) => {
      for (const id of ['ctx', 'ctx-edit']) {
        const menu = el(id);
        if (menu && !menu.hidden && !menu.contains(e.target as Node)) closeMenus();
      }
    },
    true,
  );
  window.addEventListener('resize', closeMenus);
  window.addEventListener('blur', closeMenus);
  for (const menu of [el('ctx'), el('ctx-edit')]) {
    menu?.addEventListener('keydown', (e) => {
      const items = Array.from(menu.querySelectorAll<HTMLButtonElement>('.ctx-item:not([hidden])'));
      const i = items.indexOf(document.activeElement as HTMLButtonElement);
      if ((e as KeyboardEvent).key === 'ArrowDown') {
        e.preventDefault();
        items[(i + 1) % items.length]?.focus();
      } else if ((e as KeyboardEvent).key === 'ArrowUp') {
        e.preventDefault();
        items[(i - 1 + items.length) % items.length]?.focus();
      }
    });
  }

  // ---- the patch browser ------------------------------------------------
  el('patches-btn')?.addEventListener('click', showPatches);
  el('pat-x')?.addEventListener('click', cancelPatches);
  el('pat-cancel')?.addEventListener('click', cancelPatches);
  el('pat-apply')?.addEventListener('click', applyPatch);
  el('pat-save')?.addEventListener('click', saveCurrentPatch);
  el('pat-delete')?.addEventListener('click', deleteCurrentPatch);
  el('pat-name')?.addEventListener('keydown', (e) => {
    if ((e as KeyboardEvent).key === 'Enter') {
      e.preventDefault();
      saveCurrentPatch();
    }
  });

  // Escape closes the menu, the patch browser, the registration box and the info
  // sheet; the reminder and the update notice are answered with their own buttons.
  // F4 opens the info sheet, as it does in NikVerb.
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      if (!el('ctx')?.hidden || !el('ctx-edit')?.hidden) {
        closeMenus();
        e.stopPropagation();
        return;
      }
      if (isOpen(el('patches'))) {
        cancelPatches();
        e.stopPropagation();
        return;
      }
      for (const id of ['info', 'register']) {
        const box = el(id);
        if (isOpen(box)) {
          closeModal(box);
          e.stopPropagation();
          return;
        }
      }
    }
    if (e.key === 'F4') {
      // One sheet at a time: the reminder, the update notice, the patch browser and
      // the registration box are answered first.
      if (isOpen(el('nag')) || isOpen(el('update')) || isOpen(el('register')) || isOpen(el('patches'))) return;
      e.preventDefault();
      if (isOpen(el('info'))) closeModal(el('info'));
      else showInfo();
    }
  });
}

declare global {
  interface Window {
    ku?: {
      state: (s: unknown) => void;
      value: (m: unknown) => void;
      meter: (m: unknown) => void;
      zoom: (f: number) => void;
      session: (info: SessionInfo, licensed: boolean, who: string | null, price: string, version: string) => void;
      licensed: (
        who: string | null,
        price: string,
        devices: Devices | null,
        action?: LicenceAction | null,
        error?: string | null,
      ) => void;
      presets: (list: Patch[], note: string | null) => void;
      flash: (text: string) => void;
    };
  }
}

window.ku = {
  state(s: unknown) {
    const msg = s as { params?: ParamState; meter?: MeterState };
    if (msg.params) state = { ...state, ...msg.params };
    acceptMeter(msg.meter);
    // The valve names arrive with the state; a stepped control may not have been
    // built yet on the very first message, so the labels are refreshed here too.
    for (const spec of CONTROLS) {
      if (spec.id === 'tube' && state.tubes.length) spec.steps = state.tubes;
    }
    paintAll();
  },
  value(m: unknown) {
    const msg = m as { id?: ParamId; value?: number };
    if (!msg.id || typeof msg.value !== 'number') return;
    applyValue(msg.id, msg.value);
  },
  meter(m: unknown) {
    acceptMeter(m);
    for (const view of meterViews) view.set(meter);
  },
  /**
   * Kept for hosts built against the older page, which resized the panel by telling
   * it a factor. The plate now fits itself, so this only re-reads the window: the
   * factor a host announces has already been applied to the space we were given, and
   * applying it again here would scale everything twice.
   */
  zoom(_f: number) {
    fit();
  },
  /** The session, from the host: the reminder's clock and what is published. */
  session(info: SessionInfo, _isLicensed: boolean, who: string | null, price: string, version: string) {
    if (!info) return;
    if (price) priceText = price;
    if (version) {
      appVersion = version;
      const v = el('brand-ver');
      if (v) v.textContent = `v${version}`;
    }
    renderLicence(who);
    if (typeof info.nagIntervalMs === 'number' && info.nagIntervalMs > 0) nagEvery = info.nagIntervalMs;
    if (!info.updateChecked) checkForUpdate();
    scheduleNag(nagEvery - (info.nagElapsedMs || 0));
  },
  /** A licence reply: registered to `who`, or unregistered when it is null. */
  licensed(
    who: string | null,
    price: string,
    devices: Devices | null,
    action?: LicenceAction | null,
    error?: string | null,
  ) {
    if (price) priceText = price;
    renderLicence(who, devices);
    if (who) {
      const note = el('reg-note');
      if (note) note.textContent = `Registered to ${who}.`;
    }
    // **The server check** reports in the registration box's own line, not in a result
    // box: nothing was attempted, so there is no Success or Failed to announce.
    if (action === 'check') {
      paintServerCheck(error ?? null);
      return;
    }
    // Every action the customer asked for ends in a box. `status` is the passive
    // read when the registration box opens, so it only reports when the customer
    // pressed Refresh.
    const asked = action === 'status' ? refreshWanted : true;
    if (action === 'status') refreshWanted = false;
    if (!asked || !action) return;
    if (error) {
      showLicenceResult(false, 'Failed', [error, 'Nothing was changed.']);
      return;
    }
    if (action === 'register') {
      showLicenceResult(true, 'Success', [
        who ? `This copy is registered to ${who}.` : 'This copy is registered.',
        deviceLine(devices),
      ]);
    } else if (action === 'unregister') {
      showLicenceResult(true, 'Success', [
        'The licence was removed from this computer.',
        'This computer is the evaluation copy again, and the slot it used is free for another machine.',
      ]);
    } else if (action === 'activate') {
      showLicenceResult(true, 'Success', [
        'This computer is now registered with the licence server.',
        deviceLine(devices),
      ]);
    } else if (action === 'status') {
      showLicenceResult(true, 'Success', [
        'The device numbers were read from the licence server.',
        deviceLine(devices) || 'This computer is not registered with the licence server yet.',
      ]);
    }
  },
  /** The host's answer to `preset.list`, `preset.save` or `preset.delete`. */
  presets(list: Patch[], note: string | null) {
    patches = Array.isArray(list) ? list : [];
    // A patch being auditioned may have been renamed or replaced by the save that
    // produced this list; if it is gone, so is the selection.
    if (patchSelected && !patches.some((p) => p.name === patchSelected)) patchSelected = null;
    paintPatchRows();
    if (note) flash(note);
  },
  flash(text: string) {
    flash(text);
  },
};

// ---------------------------------------------------------------------------
// Boot
// ---------------------------------------------------------------------------

/**
 * A phrase for a panel with no host: a slow swell, an accent on the beat, and a
 * release between them. It is only ever used by the page standing on its own — the
 * site's hero, a preview — and writes the same `MeterState` a host would, so the
 * needles move exactly as they do in the product.
 */
function demoMix(): void {
  // A reader who has asked for less motion gets one honest reading, not a moving
  // needle: the instrument still reads as working, it just holds still.
  const still = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (still) {
    const m: MeterState = { reduction: [1.4, 1.1], input: 0.2, output: 0.1 };
    meter = m;
    for (const view of meterViews) view.set(m);
    return;
  }

  // A phrase with a shape rather than a jitter: phrases of two to four accents with a
  // breath between them, then a quieter bar. The needle has somewhere to go and comes
  // back — which is what makes the instrument look played instead of wiggling.
  let l = 0;
  let r = 0;
  let targetL = 0;
  let targetR = 0;
  let t = 0;
  let nextHit = 0.5;
  let remaining = 3 + Math.floor(Math.random() * 3); // accents in this phrase
  let rest = false;

  window.setInterval(() => {
    if (document.hidden) return;
    t += 0.033;

    if (t > nextHit) {
      if (rest) {
        // the breath: the needle falls back toward rest and holds there a moment
        rest = false;
        targetL = 0.15 + Math.random() * 0.3;
        targetR = 0.15 + Math.random() * 0.3;
        nextHit = t + 1.1 + Math.random() * 1.4;
        remaining = 2 + Math.floor(Math.random() * 3);
      } else {
        // an accent: 2 or 3 dB for a beat, 5 to 9 dB on a chorus. The two sides are
        // never quite equal, because two channels of real music never are.
        const strong = Math.random() < 0.38;
        const g = strong ? 4.5 + Math.random() * 4.5 : 1.8 + Math.random() * 2.2;
        targetL = g * (0.82 + Math.random() * 0.36);
        targetR = g * (0.82 + Math.random() * 0.36);
        nextHit = t + (strong ? 0.5 + Math.random() * 0.5 : 0.28 + Math.random() * 0.4);
        if (--remaining <= 0) rest = true;
      }
    } else {
      // between accents the gain creeps back, the way a vari-mu's release does
      targetL *= 0.978;
      targetR *= 0.978;
    }

    // Two poles: one fast for the attack, one slow for the recovery. A single pole
    // makes an accent that arrives and leaves at the same speed, which no meter does.
    const up = 0.42;
    const down = 0.075;
    l += (targetL - l) * (targetL > l ? up : down);
    r += (targetR - r) * (targetR > r ? up : down);

    const m: MeterState = {
      reduction: [l, r],
      input: Math.min(1, 0.18 + l * 0.03),
      output: Math.min(1, 0.1 + l * 0.02),
    };
    meter = m;
    for (const view of meterViews) view.set(m);
  }, 33);
}

function boot() {
  // Pick how the plate is scaled before anything is measured, so the first frame is
  // already the right size rather than a jump from 1:1.
  document.body.classList.add(CAN_ZOOM ? 'fit-zoom' : 'fit-scale');
  fit();

  const built = build();
  meterViews = built.meters;
  paintAll();
  requestState();

  // **One line for the plugin's `editor.log`.** A page the engine reports hidden is
  // given no animation frames and its timers are throttled to about one a minute,
  // which freezes the needles and the valve while the knobs keep working — so if the
  // meters ever look dead again, this line says whether that is the reason.
  if (window.KU_PLUGIN && window.ipc) {
    window.ipc.postMessage(
      JSON.stringify({
        cmd: 'diag',
        text: `${document.visibilityState} hidden=${document.hidden} rAF=${typeof requestAnimationFrame}`,
      }),
    );
  }

  // The finish is the page's own business, not the host's: it works the same in a
  // plug-in window, the app and a browser preview.
  const themeBtn = el<HTMLButtonElement>('theme-btn');
  setFinish(currentFinish());
  themeBtn?.addEventListener('click', () => {
    // Pressing the mark in an embedded frame sets the page's finish from here on, so a
    // reader who turns the instrument over does not have it snapped back.
    hoveringOther = false;
    setFinish(currentFinish() === 'dark' ? 'bright' : 'dark');
    pageFinish = currentFinish();
  });
  // A page that embeds this one (the site's hero) may ask to see the other finish.
  if (window.parent !== window) watchParent();

  // The registration mark, the info mark, the reminder and the update notice exist
  // only where a host can answer them. A page opened on its own — the site's live
  // panel, a preview — draws the plate and leaves them out.
  if (hasHost) {
    bindSessionUi();
    askSession();
  } else {
    el('lic-chip')?.remove();
    el('info-btn')?.remove();
    el('patches-btn')?.remove();
    // Still no browser menu: a page of the instrument must not offer "Save as…" or
    // "Reload", even where there is no host to draw a menu of our own.
    document.addEventListener('contextmenu', (e) => e.preventDefault(), { capture: true });
  }

  // **A page with no host plays its own mix.** On the site the panel is embedded and
  // nobody is sending it meters, so without this the needles would sit at zero and the
  // instrument would read as a picture. The demo lives here rather than in the page
  // that embeds it: a parent has to reach across a document boundary to drive another
  // frame, which a browser may refuse, while the frame can always drive itself.
  if (!hasHost) demoMix();

  // **One clock for the needles, the valve and the meter poll.**
  //
  // A plain interval, not `requestAnimationFrame`, and never gated on
  // `document.hidden`. Inside a host's editor the page can be reported hidden while
  // it is on screen on the desk; a document in that state gets no animation frames at
  // all, and the old code also stopped asking for meters — which left both needles
  // and the valve frozen at rest for the life of the window while every knob still
  // worked. 30 Hz is the rate the meter is fed at, and far more than a needle with a
  // 130 ms lag needs.
  let last = performance.now();
  window.setInterval(() => {
    const now = performance.now();
    const dt = Math.min(0.1, (now - last) / 1000);
    last = now;
    for (const view of built.meters) view.tick(dt);
    // The valve glows with the signal: the same level the needles read, so the
    // glass and the meters are describing one thing.
    valveView?.glow(meter.input, dt);
    requestMeter();
  }, 33);

  // A window resize is the ordinary case. The observer catches the one the `resize`
  // event misses: a webview whose element is resized by its host without the window
  // itself changing, which is what some hosts do when they restore an editor.
  window.addEventListener('resize', fit);
  if (typeof ResizeObserver !== 'undefined') {
    new ResizeObserver(fit).observe(document.documentElement);
  }
}

if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', boot, { once: true });
} else {
  boot();
}

// The corner grip, when the page is inside a plugin window.
export function attachGrip(): void {
  const grip = document.querySelector<HTMLElement>('.grip');
  if (!grip) return;
  grip.hidden = false;
  grip.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    grip.setPointerCapture(e.pointerId);
  });
  grip.addEventListener('pointermove', (e) => {
    if (grip.hasPointerCapture && !grip.hasPointerCapture(e.pointerId)) return;
    requestResize(
      Math.max(720, window.innerWidth + e.movementX),
      Math.max(448, window.innerHeight + e.movementY),
    );
  });
}

if (window.KU_PLUGIN) attachGrip();
