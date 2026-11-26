/**
 * État reçu d'Ableton via le plugin Projekt Link (voir docs/projekt-link.md) et fonctions pures pour le lire.
 * L'état est du JSON pur (il passe par IPC Electron) ; les instants sont en secondes, dans une horloge
 * commune à l'appelant (par exemple Date.now() / 1000).
 */

export const LINK_SLOTS = 16;
export const LINK_MACROS = 8;
/** Au plus ce nombre d'évènements de note gardés par slot. */
const MAX_EVENTS = 64;
/** Une note terminée depuis plus longtemps que cela (s) est oubliée. */
const KEEP_AFTER_OFF = 30;

export interface LinkNoteEvent {
  note: number;
  /** 0 à 1. */
  velocity: number;
  channel: number;
  /** Instant du note on. */
  on: number;
  /** Instant du note off, null tant que la note est tenue. */
  off: number | null;
}

export interface LinkSlotState {
  /** Instant du dernier hello reçu et son kind (« notes » ou « fx »). */
  helloAt: number | null;
  kind: string | null;
  macros: number[];
  rms: number;
  peak: number;
  /** Notes en cours et historique récent, de la plus ancienne à la plus récente. */
  notes: LinkNoteEvent[];
}

export interface LinkTransport {
  playing: boolean;
  bpm: number;
  /** Position en noires au moment de la réception. */
  beats: number;
  num: number;
  den: number;
  /** Instant de réception. */
  receivedAt: number;
}

export interface LinkState {
  /** Clés "1" à "16". */
  slots: Record<string, LinkSlotState>;
  transport: LinkTransport;
}

/**
 * Argument OSC décodé : i, f, d = number ; s = string ; h = number si l'entier tient dans un number
 * sûr, sinon bigint ; b = Uint8Array.
 */
export type OscArg = number | string | bigint | Uint8Array;

/** Message OSC décodé. */
export interface LinkMessage {
  address: string;
  args: OscArg[];
}

export function createLinkState(): LinkState {
  return {
    slots: {},
    transport: { playing: false, bpm: 120, beats: 0, num: 4, den: 4, receivedAt: 0 },
  };
}

function createSlot(): LinkSlotState {
  return { helloAt: null, kind: null, macros: Array<number>(LINK_MACROS).fill(0), rms: 0, peak: 0, notes: [] };
}

const clamp01 = (v: number) => Math.min(1, Math.max(0, v));

function int(v: unknown): number | null {
  return typeof v === 'number' && Number.isFinite(v) ? Math.round(v) : null;
}
function num(v: unknown): number | null {
  return typeof v === 'number' && Number.isFinite(v) ? v : null;
}

/**
 * Applique un message décodé à l'état et renvoie le nouvel état (l'ancien n'est pas modifié).
 * Les messages inconnus ou mal formés sont ignorés (l'état d'origine est renvoyé tel quel).
 */
export function applyLinkMessage(state: LinkState, message: LinkMessage, now: number): LinkState {
  const a = message.args;
  if (message.address === '/projekt/transport') {
    const playing = int(a[0]), bpm = num(a[1]), beats = num(a[2]), n = int(a[3]), d = int(a[4]);
    if (playing === null || bpm === null || beats === null) return state;
    return {
      ...state,
      transport: {
        playing: playing !== 0,
        bpm: bpm > 0 ? bpm : state.transport.bpm,
        beats,
        num: n && n > 0 ? n : state.transport.num,
        den: d && d > 0 ? d : state.transport.den,
        receivedAt: now,
      },
    };
  }

  const slot = int(a[0]);
  if (slot === null || slot < 1 || slot > LINK_SLOTS) return state;
  const key = String(slot);
  const cur = state.slots[key] ?? createSlot();
  let next: LinkSlotState;

  switch (message.address) {
    case '/projekt/hello':
      next = { ...cur, helloAt: now, kind: typeof a[1] === 'string' ? a[1] : cur.kind };
      break;
    case '/projekt/macro': {
      const index = int(a[1]), value = num(a[2]);
      if (index === null || value === null || index < 1 || index > LINK_MACROS) return state;
      const macros = cur.macros.slice();
      macros[index - 1] = clamp01(value);
      next = { ...cur, macros };
      break;
    }
    case '/projekt/level': {
      const rms = num(a[1]), peak = num(a[2]);
      if (rms === null || peak === null) return state;
      next = { ...cur, rms: clamp01(rms), peak: clamp01(peak) };
      break;
    }
    case '/projekt/note': {
      const note = int(a[1]), velocity = num(a[2]), channel = int(a[3]) ?? 1;
      if (note === null || velocity === null || note < 0 || note > 127) return state;
      let notes = cur.notes.slice();
      if (velocity > 0) {
        // Une note déjà tenue qui est rejouée est close à cet instant.
        notes = notes.map((n) => (n.note === note && n.channel === channel && n.off === null ? { ...n, off: now } : n));
        notes.push({ note, velocity: clamp01(velocity), channel, on: now, off: null });
      } else {
        const i = notes.findLastIndex((n) => n.note === note && n.channel === channel && n.off === null);
        if (i < 0) return state;
        notes[i] = { ...notes[i]!, off: now };
      }
      notes = notes.filter((n) => n.off === null || now - n.off < KEEP_AFTER_OFF);
      if (notes.length > MAX_EVENTS) notes = notes.slice(notes.length - MAX_EVENTS);
      next = { ...cur, notes };
      break;
    }
    default:
      return state;
  }
  return { ...state, slots: { ...state.slots, [key]: next } };
}

/** Position en noires à l'instant `now`, extrapolée depuis le dernier message de transport. */
export function linkBeatsAt(state: LinkState, now: number): number {
  const t = state.transport;
  if (!t.playing) return t.beats;
  return t.beats + (Math.max(0, now - t.receivedAt) * t.bpm) / 60;
}

const frac = (v: number) => v - Math.floor(v);

/** Phase dans la noire (0 → 1). */
export function linkBeatPhase(state: LinkState, now: number): number {
  return frac(linkBeatsAt(state, now));
}

/** Phase dans la mesure (0 → 1). */
export function linkBarPhase(state: LinkState, now: number): number {
  const t = state.transport;
  const barBeats = (t.num * 4) / t.den;
  return barBeats > 0 ? frac(linkBeatsAt(state, now) / barBeats) : 0;
}

function decay(elapsed: number, release: number): number {
  if (elapsed < 0) return 0;
  if (release <= 0) return elapsed === 0 ? 1 : 0;
  return Math.max(0, 1 - elapsed / release);
}

/** 1 à chaque temps puis décroît en `release` s ; 0 à l'arrêt. */
export function linkPulse(state: LinkState, release: number, now: number): number {
  const t = state.transport;
  if (!t.playing) return 0;
  return decay((linkBeatPhase(state, now) * 60) / t.bpm, release);
}

export function linkMacro(state: LinkState, slot: number, index: number): number {
  return state.slots[String(slot)]?.macros[index - 1] ?? 0;
}

export function linkLevel(state: LinkState, slot: number): number {
  return state.slots[String(slot)]?.rms ?? 0;
}

/** Enveloppe attack / tenue / release d'une note, sans la vélocité. */
function envelope(e: LinkNoteEvent, attack: number, release: number, now: number): number {
  const rise = (t: number) => (attack > 0 ? Math.min(1, Math.max(0, t / attack)) : t >= 0 ? 1 : 0);
  if (e.off === null || now < e.off) return rise(now - e.on);
  return rise(e.off - e.on) * decay(now - e.off, release);
}

/** Enveloppe pondérée par la vélocité ; note -1 = toutes les notes (le maximum est retenu). */
export function linkNote(state: LinkState, slot: number, note: number, attack: number, release: number, now: number): number {
  let v = 0;
  for (const e of state.slots[String(slot)]?.notes ?? []) {
    if (note >= 0 && e.note !== note) continue;
    if (now < e.on) continue;
    v = Math.max(v, e.velocity * envelope(e, attack, release, now));
  }
  return v;
}

/** Vélocité à chaque note on puis décroît en `release` s, même si la note est tenue. */
export function linkHit(state: LinkState, slot: number, note: number, release: number, now: number): number {
  let v = 0;
  for (const e of state.slots[String(slot)]?.notes ?? []) {
    if (note >= 0 && e.note !== note) continue;
    v = Math.max(v, e.velocity * decay(now - e.on, release));
  }
  return v;
}
