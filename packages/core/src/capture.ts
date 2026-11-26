/**
 * Format de capture de Projekt Link v2 (voir docs/projekt-link.md, « Capture ») et rejeu.
 * Une capture est un dossier : `capture.json` (CaptureMeta), `events.jsonl` (un CaptureEvent par ligne)
 * et `audio.wav`. Module pur : aucune entrée-sortie, tout passe par des chaînes et des objets.
 */
import { applyLinkMessage, createLinkState } from './link.ts';
import type { LinkState } from './link.ts';

/** Contenu de capture.json. Les champs optionnels peuvent manquer dans une capture plus ancienne. */
export interface CaptureMeta {
  version: number;
  /** Position de départ de l'audio, en échantillons depuis le temps 0 du morceau. */
  startSample: number;
  /** Début en temps (noires). */
  startBeats?: number;
  sampleRate: number;
  channels?: number;
  /** Tempo au départ. */
  bpm?: number;
  /** Durée de la capture, en secondes. */
  duration: number;
  /** Nom ou numéro de la scène utilisée. */
  scene?: string | number;
}

/** Une ligne de events.jsonl : un message OSC reçu, daté sur l'horloge audio de la capture (secondes). */
export interface CaptureEvent {
  t: number;
  address: string;
  /** Arguments OSC en JSON (les blobs et int64 hors plage ne sont pas conservés). */
  args: (number | string)[];
}

/**
 * Lit un events.jsonl de façon tolérante : lignes vides, JSON invalide, lignes sans `t` fini ou sans
 * adresse sont ignorées (une capture interrompue peut finir par une ligne tronquée). Les arguments
 * qui ne sont ni nombre ni chaîne sont écartés. Le résultat est trié par `t` (tri stable : l'ordre
 * d'arrivée est gardé à temps égal).
 */
export function parseCaptureEvents(jsonl: string): CaptureEvent[] {
  const events: CaptureEvent[] = [];
  for (const line of jsonl.split('\n')) {
    const text = line.trim();
    if (!text) continue;
    let o: unknown;
    try {
      o = JSON.parse(text);
    } catch {
      continue;
    }
    if (typeof o !== 'object' || o === null) continue;
    const r = o as Record<string, unknown>;
    if (typeof r.t !== 'number' || !Number.isFinite(r.t) || typeof r.address !== 'string' || !r.address) continue;
    const args = Array.isArray(r.args) ? r.args.filter((a): a is number | string => typeof a === 'string' || (typeof a === 'number' && Number.isFinite(a))) : [];
    events.push({ t: r.t, address: r.address, args });
  }
  return events.sort((a, b) => a.t - b.t);
}

/** Sérialise un évènement en une ligne JSONL (sans retour à la ligne final). */
export function formatCaptureEvent(e: CaptureEvent): string {
  return JSON.stringify({ t: e.t, address: e.address, args: e.args });
}

/** Lit capture.json ; renvoie null s'il est illisible ou sans cadence d'échantillonnage valide. */
export function parseCaptureMeta(json: string): CaptureMeta | null {
  try {
    const o = JSON.parse(json) as Partial<CaptureMeta> | null;
    if (!o || typeof o !== 'object') return null;
    if (typeof o.sampleRate !== 'number' || !(o.sampleRate > 0)) return null;
    return {
      ...o,
      version: typeof o.version === 'number' ? o.version : 1,
      startSample: typeof o.startSample === 'number' ? o.startSample : 0,
      duration: typeof o.duration === 'number' && o.duration >= 0 ? o.duration : 0,
    } as CaptureMeta;
  } catch {
    return null;
  }
}

/**
 * Rejoue une capture : `stateAt(t)` renvoie l'état Link tel qu'il était à l'instant `t` de la capture,
 * en appliquant les évènements de t' <= t avec `now` = leur propre temps. Avec un `t` croissant, seuls
 * les nouveaux évènements sont appliqués ; avec un `t` plus petit que le précédent, le rejeu repart
 * du début. Lire ensuite l'état avec la même horloge (linkBeatsAt(state, t), modulations évaluées à t).
 */
export class CaptureReplayer {
  private readonly events: CaptureEvent[];
  private state: LinkState = createLinkState();
  /** Nombre d'évènements déjà appliqués. */
  private next = 0;
  private last = -Infinity;

  /** `events` est trié par temps ; une liste non triée est triée sur une copie. */
  constructor(events: readonly CaptureEvent[]) {
    let sorted = true;
    for (let i = 1; i < events.length; i++) if (events[i]!.t < events[i - 1]!.t) sorted = false;
    this.events = sorted ? events.slice() : events.slice().sort((a, b) => a.t - b.t);
  }

  /** Durée couverte par les évènements (temps du dernier), 0 si vide. */
  get duration(): number {
    return this.events.length ? this.events[this.events.length - 1]!.t : 0;
  }

  /** Repart d'un état vide, avant le premier évènement. */
  reset(): void {
    this.state = createLinkState();
    this.next = 0;
    this.last = -Infinity;
  }

  stateAt(t: number): LinkState {
    if (t < this.last) this.reset();
    this.last = t;
    while (this.next < this.events.length && this.events[this.next]!.t <= t) {
      const e = this.events[this.next++]!;
      this.state = applyLinkMessage(this.state, { address: e.address, args: e.args }, e.t);
    }
    return this.state;
  }
}
