// The Variable MU Compressor panel.
//
// One page, drawn by the plugin's editor and by the Tauri app. It never holds the
// truth: it asks for the state, writes one control at a time, and takes back the
// value the host actually stored.

import { CONTROLS, TOGGLES, clampTo, format, valueOf } from './controls';
import type { ControlSpec, ToggleSpec } from './controls';
import {
  askLicense,
  askSession,
  buyLicense,
  hasHost,
  markUpdateChecked,
  nag,
  openPage,
  registerLicense,
  requestMeter,
  requestResize,
  requestState,
  setParam,
  unregisterLicense,
  type MeterState,
  type ParamId,
  type ParamState,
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
  power: true,
  tubes: ['6386U', '6BA6', '6BC8', '6K7', '6SK7'],
  recoveries: [200, 400, 600, 4000, 8000],
};

/** The needle's target and its smoothed position, in dB of reduction. */
let meter: MeterState = { reduction: [0, 0], input: 0, output: 0 };

/** Every live control, by id, so a single value can be pushed without a rebuild. */
const views = new Map<ParamId, { spec: ControlSpec | ToggleSpec; paint: (v: number) => void }>();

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

  const step = spec.kind === 'stepped' ? 1 : spec.id === 'thresh' ? 0.5 : spec.id === 'attack' ? 0.5 : 0.1;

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

  root.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    dragging = true;
    startY = e.clientY;
    startValue = current;
    pointerId = e.pointerId;
    root.setPointerCapture(e.pointerId);
    root.classList.add('dragging');
    e.preventDefault();
  });

  root.addEventListener('pointermove', (e) => {
    if (!dragging || e.pointerId !== pointerId) return;
    // Vertical drag: 200 px of travel covers the whole range, so a knob can be
    // set precisely without a modifier. Shift makes it ten times finer.
    const scale = e.shiftKey ? 0.1 : 1;
    const span = spec.max - spec.min;
    const delta = ((startY - e.clientY) / 200) * span * scale;
    commit(startValue + delta);
  });

  function endDrag(e: PointerEvent) {
    if (!dragging || e.pointerId !== pointerId) return;
    dragging = false;
    pointerId = null;
    root.classList.remove('dragging');
    if (root.hasPointerCapture(e.pointerId)) root.releasePointerCapture(e.pointerId);
  }
  root.addEventListener('pointerup', endDrag);
  root.addEventListener('pointercancel', endDrag);

  root.addEventListener('wheel', (e) => {
    e.preventDefault();
    const dir = e.deltaY > 0 ? -1 : 1;
    commit(current + dir * step * (e.shiftKey ? 0.25 : 1));
  }, { passive: false });

  root.addEventListener('dblclick', () => commit(spec.reset));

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
  el.insertBefore(defs, el.firstChild);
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
    bank.append(view.root);
    views.set(spec.id, { spec, paint: view.set });
  }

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
    const toggle = () => {
      const on = !power.classList.contains('on');
      power.classList.toggle('on', on);
      power.setAttribute('aria-pressed', String(on));
      setParam('power', on ? 1 : 0);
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
  }
  views.get(id)?.paint(value);
  document.body.classList.toggle('powered', state.power);
  const power = document.querySelector<HTMLElement>('.power');
  power?.classList.toggle('on', state.power);
  power?.setAttribute('aria-pressed', String(state.power));
}

function paintAll() {
  for (const [id, view] of views) {
    const v = valueOf(state, id);
    view.paint(v);
  }
  document.body.classList.toggle('powered', state.power);
  const power = document.querySelector<HTMLElement>('.power');
  power?.classList.toggle('on', state.power);
  power?.setAttribute('aria-pressed', String(state.power));
}

// ---------------------------------------------------------------------------
// The session: the update check, the reminder, the registration box
// ---------------------------------------------------------------------------

const SITE = 'https://variablemu.nikkoid.com';
const DOWNLOADS_URL = `${SITE}/downloads.html`;
const TERMS_URL = `${SITE}/terms.html`;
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

/** Paint the registration mark and the registration box from one fact. */
function renderLicence(who: string | null): void {
  licensed = !!who;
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
    note.textContent = who
      ? 'This copy is registered. The form below registers a different key on this machine.'
      : 'The licence key is the one e-mailed after the purchase. Name and e-mail must be typed exactly as they were given at the order.';
  }
  const remove = el<HTMLButtonElement>('reg-remove');
  if (remove) remove.hidden = !licensed;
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
}

function submitRegistration(): void {
  const name = el<HTMLInputElement>('reg-name')?.value.trim() ?? '';
  const email = el<HTMLInputElement>('reg-email')?.value.trim() ?? '';
  const key = el<HTMLTextAreaElement>('reg-key')?.value.trim() ?? '';
  if (!name || !email) {
    flash('Please enter the name and the e-mail address of the order.');
    (name ? el('reg-email') : el('reg-name'))?.focus();
    return;
  }
  if (!key) {
    flash('Paste the licence key from the order e-mail.');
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
  el('reg-buy')?.addEventListener('click', () => buyLicense());
  el('reg-remove')?.addEventListener('click', () => unregisterLicense());
  el('reg-close')?.addEventListener('click', () => closeModal(el('register')));
  el('reg-terms')?.addEventListener('click', () => openPage(TERMS_URL));
  el('reg-site')?.addEventListener('click', () => openPage(SITE));

  // A key pasted into the textarea: Enter does not submit, because a key has no
  // Enter in it and the field is multi-line on purpose.
  el('reg-key')?.addEventListener('keydown', (e) => {
    if ((e as KeyboardEvent).key === 'Enter' && ((e as KeyboardEvent).ctrlKey || (e as KeyboardEvent).metaKey)) {
      e.preventDefault();
      submitRegistration();
    }
  });

  // Escape closes the registration box only: the reminder and the update notice
  // are answered with their own buttons.
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && isOpen(el('register'))) {
      closeModal(el('register'));
      e.stopPropagation();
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
      licensed: (who: string | null, price: string) => void;
      flash: (text: string) => void;
    };
  }
}

window.ku = {
  state(s: unknown) {
    const msg = s as { params?: ParamState; meter?: MeterState };
    if (msg.params) state = { ...state, ...msg.params };
    if (msg.meter) meter = msg.meter;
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
    meter = m as MeterState;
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
  licensed(who: string | null, price: string) {
    if (price) priceText = price;
    renderLicence(who);
    if (who) {
      const note = el('reg-note');
      if (note) note.textContent = `Registered to ${who}.`;
    }
  },
  flash(text: string) {
    flash(text);
  },
};

// ---------------------------------------------------------------------------
// Boot
// ---------------------------------------------------------------------------

function boot() {
  // Pick how the plate is scaled before anything is measured, so the first frame is
  // already the right size rather than a jump from 1:1.
  document.body.classList.add(CAN_ZOOM ? 'fit-zoom' : 'fit-scale');
  fit();

  const built = build();
  meterViews = built.meters;
  paintAll();
  requestState();

  // The registration mark, the reminder and the update notice exist only where a
  // host can answer them. A page opened on its own — the site's live panel, a
  // preview — draws the plate and leaves them out.
  if (hasHost) {
    bindSessionUi();
    askSession();
  } else {
    el('lic-chip')?.remove();
  }

  // The needle animates; the rest of the panel does not. One loop, paused when the
  // window is hidden so a closed editor costs nothing.
  let last = performance.now();
  function frame(now: number) {
    const dt = Math.min(0.1, (now - last) / 1000);
    last = now;
    if (!document.hidden) for (const view of built.meters) view.tick(dt);
    requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);

  // The needle is fed at 30 Hz: smooth to the eye, a tenth of the audio rate, and
  // cheap enough that a host with twenty instances does not notice.
  window.setInterval(() => {
    if (!document.hidden) requestMeter();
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
    if (!grip.hasPointerCapture(e.pointerId)) return;
    requestResize(
      Math.max(720, window.innerWidth + e.movementX),
      Math.max(448, window.innerHeight + e.movementY),
    );
  });
}

if (window.KU_PLUGIN) attachGrip();
