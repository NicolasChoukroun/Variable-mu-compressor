// The panel <-> engine protocol.
//
// One message in, one script out. Both the plugin's editor and the Tauri app
// implement the same two functions the page calls, so this module is the only
// place that knows which one is hosting it.

/** A control, as the engine describes it. */
export type ParamId =
  | 'input'
  | 'thresh'
  | 'attack'
  | 'recovery'
  | 'limit'
  | 'link'
  | 'schp'
  | 'output'
  | 'tube'
  | 'valve'
  | 'power';

/** One patch, as the host keeps it. */
export interface Patch {
  name: string;
  /** `bright` or `dark`: a patch carries the finish it was made in. */
  finish: string;
  factory: boolean;
  params: Record<string, number | boolean | string[] | number[]>;
}

/** The state the engine sends on `ready` and after a host change. */
export interface ParamState {
  input: number;
  thresh: number;
  attack: number;
  recovery: number;
  limit: boolean;
  link: number;
  schp: boolean;
  output: number;
  tube: number;
  /** The valve drive, 0-100 %. */
  valve: number;
  power: boolean;
  /** The five valve names, in selector order. */
  tubes: string[];
  /** The five recovery steps, milliseconds. */
  recoveries: number[];
}

/** What the two needles read. */
export interface MeterState {
  /** Gain reduction, dB, positive: `[left, right]`. */
  reduction: [number, number];
  /** Input RMS, linear. */
  input: number;
  /** Output RMS, linear. */
  output: number;
}

export interface StateMessage {
  params: ParamState;
  meter: MeterState;
}

/** A message the page sends to the engine. */
export interface Outgoing {
  cmd: string;
  id?: string;
  value?: number;
  text?: string;
  name?: string;
  email?: string;
  key?: string;
  /** The finish a patch was made in, for `preset.save`. */
  finish?: string;
}

/** The session, as the host reports it. */
/** Three computers per seat; the numbers the licence server gave at registration. */
export interface Devices {
  total: number;
  used: number;
  left: number;
  label?: string;
}

export interface SessionInfo {
  updateChecked: boolean;
  nagElapsedMs: number;
  nagIntervalMs: number;
}

/** What the engine answers with. Mirrors `Reply` in the plugin's bridge.rs. */
export interface Reply {
  kind: 'state' | 'value' | 'meter' | 'session' | 'licence' | 'flash' | 'presets' | 'none';
  params?: ParamState;
  meter?: MeterState;
  id?: ParamId;
  value?: number;
  session?: SessionInfo;
  licensed?: boolean;
  who?: string | null;
  /** how many machines the licence covers, for `kind: 'licence'` */
  devices?: Devices | null;
  price?: string;
  flash?: string;
  version?: string;
  /** The whole patch list, for `kind: 'presets'`. */
  presets?: Patch[];
  /** Which licence action answered: `register`, `unregister`, `activate` or `status`. */
  action?: LicenceAction | null;
  /** Why a licence action failed. Absent (or null) means it worked. */
  error?: string | null;
}

/** The four things the page can ask about the licence. */
export type LicenceAction = 'register' | 'unregister' | 'activate' | 'status' | 'check';

/** Apply a structured reply from the app's bridge.
 *
 * The plugin's editor receives the same information as a call into `window.ku`;
 * this is the same path without a string of JavaScript in the middle. */
export function applyReply(reply: Reply | null | undefined): void {
  if (!reply || reply.kind === 'none' || !window.ku) return;
  switch (reply.kind) {
    case 'state':
      window.ku.state({ params: reply.params, meter: reply.meter });
      break;
    case 'value':
      window.ku.value({ id: reply.id, value: reply.value });
      break;
    case 'meter':
      window.ku.meter(reply.meter);
      break;
    case 'session':
      if (reply.session) {
        window.ku.session(reply.session, !!reply.licensed, reply.who ?? null, reply.price ?? '', reply.version ?? '');
      }
      break;
    case 'licence':
      window.ku.licensed(
        reply.who ?? null,
        reply.price ?? '',
        reply.devices ?? null,
        reply.action ?? null,
        reply.error ?? null,
      );
      break;
    case 'flash':
      window.ku.flash(reply.flash ?? '');
      break;
    case 'presets':
      window.ku.presets(reply.presets ?? [], reply.flash ?? null);
      break;
  }
}

/** The patch browser: the twenty factory settings and the player's own. */
export function listPresets(): void {
  send({ cmd: 'preset.list' });
}

/** Save the panel's current state under a name, with the finish it is wearing. */
export function savePreset(name: string, finish: string): void {
  send({ cmd: 'preset.save', name, finish });
}

export function deletePreset(name: string): void {
  send({ cmd: 'preset.delete', name });
}

/** The session: the reminder's clock and whether the update check has run. */
export function askSession(): void {
  send({ cmd: 'session' });
}

/** Record that this session has looked for a newer version. */
export function markUpdateChecked(): void {
  send({ cmd: 'update.checked' });
}

/** The reminder appeared (`on`) or was dismissed. */
export function nag(on: boolean): void {
  send({ cmd: 'nag', value: on ? 1 : 0 });
}

/** Verify and store a licence key. */
export function registerLicense(name: string, email: string, key: string): void {
  send({ cmd: 'license.register', name, email, key });
}

export function unregisterLicense(): void {
  send({ cmd: 'license.unregister' });
}

/** Take this computer's device slot for a licence already on disk. */
export function activateLicense(): void {
  send({ cmd: 'license.activate' });
}

export function askLicense(): void {
  send({ cmd: 'license.status' });
}

/** **Is the licence server reachable, and really ours?** Sent when the registration
 *  box opens: the host asks the server to sign a fresh challenge, which an offline
 *  machine cannot answer and a redirected address cannot sign. The answer arrives as
 *  a licence reply with `action: 'check'`, and the box shows it in place. */
export function checkLicense(): void {
  send({ cmd: 'license.check' });
}

export function buyLicense(): void {
  send({ cmd: 'license.buy' });
}

/** Open one of the product's own pages. The host decides what it will open. */
export function openPage(url: string): void {
  send({ cmd: 'open', text: url });
}

/** How a host delivers a message. */
type Transport = (msg: Outgoing) => void;

declare global {
  interface Window {
    ipc?: { postMessage: (m: string) => void };
    KU_PLUGIN?: boolean;
    __TAURI__?: { core?: { invoke: (cmd: string, args?: unknown) => Promise<Reply> } };
  }
}

/** The transport for whichever shell is hosting this page. */
function resolveTransport(): Transport {
  // In a plugin: wry's IPC channel, a JSON string.
  if (window.ipc && window.KU_PLUGIN) {
    return (msg) => window.ipc!.postMessage(JSON.stringify(msg));
  }
  // In the Tauri app: a command that returns the reply as data. The page applies
  // it itself, so nothing the page sent is ever evaluated as code.
  const invoke = window.__TAURI__?.core?.invoke;
  if (invoke) {
    return (msg) => {
      void invoke('bridge_msg', { msg: JSON.stringify(msg) })
        .then((reply) => applyReply(reply as Reply))
        .catch(() => {});
    };
  }
  // Opened in a plain browser: drive the panel from the demo state so it can be
  // looked at without a host. `scripts/make_preview` relies on this.
  return () => {};
}

export const send: Transport = resolveTransport();

/** Whether a host is on the other end, or this is the page opened on its own.
 *
 * The registration mark, the reminder and the update check are the host's to answer:
 * a page opened in a plain browser (the site's live panel, a preview) has nobody to
 * ask, so it draws the plate and nothing else. */
export const hasHost: boolean =
  typeof window !== 'undefined' &&
  ((!!window.ipc && !!window.KU_PLUGIN) || !!window.__TAURI__?.core?.invoke);

/** Ask for the whole state. */
export function requestState(): void {
  send({ cmd: 'ready' });
}

/** Write one control. The engine echoes back what the host actually took. */
export function setParam(id: ParamId, value: number): void {
  send({ cmd: 'set', id, value });
}

/** Ask for the needle. Polled while the editor is open. */
export function requestMeter(): void {
  send({ cmd: 'meter' });
}

/** Ask the host for a new window size, in CSS pixels. */
export function requestResize(width: number, height: number): void {
  send({ cmd: 'resize', text: `${Math.round(width)}x${Math.round(height)}` });
}
