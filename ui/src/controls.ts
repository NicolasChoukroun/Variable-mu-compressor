// The controls, described once.
//
// The panel builds every knob from this table, the engine's parameter list is
// written against the same ids, and `protocol.ts` types them. A control that is
// not in here does not exist.

import type { ParamId, ParamState } from './protocol';

export type ControlKind = 'knob' | 'stepped' | 'toggle';

export interface ControlSpec {
  id: ParamId;
  /** The legend engraved under the control, as the panel would letter it. */
  label: string;
  kind: ControlKind;
  min: number;
  max: number;
  /** The value a double-click returns to. */
  reset: number;
  /** The unit shown while dragging. */
  unit: string;
  /** How many decimals to show. */
  decimals: number;
  /** For a stepped control: the labels of its positions. */
  steps?: string[];
  /** The position of 0 dB on a dB knob, as a fraction of travel, so the panel can
   *  engrave the zero mark where the control really reaches it. */
  zeroAt?: number;
  /** The engraved scale around the dial: `at` is in the control's own units, and
   *  `label` is what the plate letters there. A knob with no marks is unlabelled. */
  marks?: { at: number; label: string }[];
  /** A longer explanation for the tooltip. */
  hint: string;
}

export const CONTROLS: ControlSpec[] = [
  // The bank is filled in this order: two rows of three, read left to right, as the
  // reference unit arranges its knobs.
  {
    id: 'input',
    label: 'Input',
    kind: 'knob',
    min: -12,
    max: 12,
    reset: 0,
    unit: ' dB',
    decimals: 1,
    zeroAt: 0.5,
    marks: [{ at: -12, label: "-12" }, { at: -6, label: "-6" }, { at: 0, label: "0" }, { at: 6, label: "6" }, { at: 12, label: "12" }],
    hint: 'Drive into the input transformer. This is the way to more gain reduction.',
  },
  {
    id: 'thresh',
    label: 'Compression',
    kind: 'knob',
    min: 0,
    max: 100,
    reset: 0,
    unit: ' %',
    decimals: 0,
    marks: [{ at: 0, label: "0" }, { at: 25, label: "25" }, { at: 50, label: "50" }, { at: 75, label: "75" }, { at: 100, label: "100" }],
    hint: 'How far the valve is pushed into its curve. 0 % cannot compress.',
  },
  {
    id: 'output',
    label: 'Output',
    kind: 'knob',
    min: -12,
    max: 24,
    reset: 0,
    unit: ' dB',
    decimals: 1,
    zeroAt: 12 / 36,
    marks: [{ at: -12, label: "-12" }, { at: 0, label: "0" }, { at: 12, label: "12" }, { at: 24, label: "24" }],
    hint: 'The T-pad after the output transformer. Match it to bypass and compare.',
  },
  {
    id: 'attack',
    label: 'Attack',
    kind: 'knob',
    // **5 ms at the fast end.** The old floor of 25 ms never caught a drum hit: the
    // transient that sets a master's peak passed at full level, so the unit could not
    // gain loudness — measured at 120 settings, not one came out louder than bypass.
    // 5 ms holds the peak; 70 ms still lets a transient through, which is the sound
    // people reach for on a mix bus.
    min: 5,
    max: 70,
    reset: 50,
    unit: ' ms',
    decimals: 0,
    marks: [{ at: 5, label: "5" }, { at: 20, label: "20" }, { at: 40, label: "40" }, { at: 55, label: "55" }, { at: 70, label: "70" }],
    hint: 'How fast the control voltage rises. Fast holds the peaks and lets the level come up behind them; slow lets transients through.',
  },
  {
    id: 'recovery',
    label: 'Recovery',
    kind: 'stepped',
    min: 0,
    max: 4,
    reset: 2,
    unit: '',
    decimals: 0,
    steps: ['0.2', '0.4', '0.6', '4', '8'],
    marks: [{ at: 0, label: "0.2" }, { at: 1, label: "0.4" }, { at: 2, label: "0.6" }, { at: 3, label: "4" }, { at: 4, label: "8" }],
    hint: 'Five positions. The slow settings are the least audible.',
  },
  {
    id: 'tube',
    label: 'Tube',
    kind: 'stepped',
    min: 0,
    max: 4,
    reset: 0,
    unit: '',
    decimals: 0,
    steps: ['6386U', '6BA6', '6BC8', '6K7', '6SK7'],
    marks: [{ at: 0, label: "1" }, { at: 1, label: "2" }, { at: 2, label: "3" }, { at: 3, label: "4" }, { at: 4, label: "5" }],
    hint: 'The valve. It changes the curve, the knee, the timing and the character.',
  },
  // **The valve drive.** Not a clean/dirty switch: an amount. It works on the gain
  // cell itself, pushing the curve harder and taking the pair off balance, so what
  // it adds is the valve's own distortion rather than a fuzz box in parallel. At
  // 0 % the engine is exactly the measured one.
  {
    id: 'valve',
    label: 'Valve Drive',
    kind: 'knob',
    min: 0,
    max: 100,
    reset: 0,
    unit: ' %',
    decimals: 0,
    marks: [{ at: 0, label: "0" }, { at: 25, label: "25" }, { at: 50, label: "50" }, { at: 75, label: "75" }, { at: 100, label: "100" }],
    hint: 'Pushes the valve itself into saturation. Each valve distorts differently, and the two channels never in step. 0 % is the clean engine.',
  },
];

/** Where each control sits in the bank: `[column, row]`, both 1-based.
 *
 * The bank is three by three with the valve window in the middle two cells, so the
 * signal reads down the left (in, compression, attack) and up the right (output,
 * recovery, drive) with the valve — the thing doing the work — between them.
 */
export const GRID: Partial<Record<ParamId, [number, number]>> = {
  input: [1, 1],
  output: [3, 1],
  thresh: [1, 2],
  recovery: [3, 2],
  attack: [1, 3],
  tube: [2, 3],
  valve: [3, 3],
};

/** The switches, which are not knobs. */
export interface ToggleSpec {
  id: ParamId;
  label: string;
  /** The two positions, off first. */
  states: [string, string];
  /** The value written when the switch goes off. Defaults to 0. */
  offValue?: number;
  /** The value written when it goes on. Defaults to 1. */
  onValue?: number;
  /** At or above this, the switch reads as on. Defaults to 0.5. */
  threshold?: number;
  hint: string;
}

export const TOGGLES: ToggleSpec[] = [
  {
    id: 'limit',
    label: 'Mode',
    states: ['Compress', 'Limit'],
    hint: 'Compress is a soft knee near 1.5:1. Limit is sharper and firmer.',
  },
  {
    id: 'link',
    label: 'Link',
    states: ['Separate', 'Linked'],
    // `link` is a continuous parameter in the engine (0-100 %). The panel offers
    // it as the switch the hardware has, writing the two ends of that range.
    offValue: 0,
    onValue: 100,
    threshold: 50,
    hint: 'Linked shares one control voltage between the channels, so the centre stays put.',
  },
  {
    id: 'schp',
    label: 'HP SC',
    states: ['Off', 'On'],
    hint: 'High-passes the detector at 100 Hz. The audio path is untouched.',
  },
];

/** Clamp a value into a spec's range. */
export function clampTo(spec: ControlSpec, v: number): number {
  if (!Number.isFinite(v)) return spec.reset;
  return Math.min(spec.max, Math.max(spec.min, v));
}

/** A value as the panel prints it. */
export function format(spec: ControlSpec, v: number): string {
  if (spec.kind === 'stepped' && spec.steps) {
    const i = Math.round(v);
    return spec.steps[Math.min(spec.steps.length - 1, Math.max(0, i))] ?? '';
  }
  const n = v.toFixed(spec.decimals);
  // A leading plus on dB reads as an offset, which is what it is.
  const signed = spec.unit === ' dB' && v > 0 ? `+${n}` : n;
  return spec.unit === ' dB' && Math.abs(v) < 1e-9 ? '0.0 dB' : `${signed}${spec.unit}`;
}

/** Read a control's value out of the engine's state. */
export function valueOf(state: ParamState, id: ParamId): number {
  const raw = state[id];
  if (typeof raw === 'number') return raw;
  return raw ? 1 : 0;
}
