import { effectParams, getEffect } from './effects.ts';
import { linkBarPhase, linkBeatsAt, linkBeatPhase, linkHit, linkLevel, linkMacro, linkNote, linkPulse } from './link.ts';
import type { LinkState } from './link.ts';
import type { Modulation, Scene } from './scene.ts';

/** Valeurs audio normalisées entre 0 et 1, produites à chaque image par l'analyseur. */
export interface AudioFrame {
  bass: number;
  mid: number;
  high: number;
  energy: number;
  /** 1 au moment d'une attaque détectée, puis décroît. */
  onset: number;
}

export const SILENCE: AudioFrame = { bass: 0, mid: 0, high: 0, energy: 0, onset: 0 };

/** Valeur brute (avant lissage et amount) d'une source, `linkNow` étant l'instant courant dans l'horloge de `link`. */
export function modulationSourceValue(
  m: Modulation,
  audio: AudioFrame,
  time: number,
  link: LinkState | undefined,
  linkNow: number,
): number {
  const rate = m.rate;
  const slot = m.slot ?? 1;
  const release = m.release ?? 0.3;
  switch (m.source) {
    case 'audio.bass':
      return audio.bass;
    case 'audio.mid':
      return audio.mid;
    case 'audio.high':
      return audio.high;
    case 'audio.energy':
      return audio.energy;
    case 'audio.onset':
      return audio.onset;
    case 'lfo.sine':
      return 0.5 + 0.5 * Math.sin(2 * Math.PI * rate * time);
    case 'lfo.triangle': {
      const p = (rate * time) % 1;
      return p < 0.5 ? p * 2 : 2 - p * 2;
    }
    case 'lfo.saw':
      return (rate * time) % 1;
    case 'lfo.square':
      return (rate * time) % 1 < 0.5 ? 1 : 0;
    case 'lfo.random':
      return smoothRandom(rate * time);
    case 'link.macro':
      return link ? linkMacro(link, slot, m.index ?? 1) : 0;
    case 'link.level':
      return link ? linkLevel(link, slot) : 0;
    case 'link.note':
      return link ? linkNote(link, slot, m.note ?? -1, m.attack ?? 0.01, release, linkNow) : 0;
    case 'link.hit':
      return link ? linkHit(link, slot, m.note ?? -1, release, linkNow) : 0;
    case 'link.beat':
      return link ? linkBeatPhase(link, linkNow) : 0;
    case 'link.bar':
      return link ? linkBarPhase(link, linkNow) : 0;
    case 'link.pulse':
      return link ? linkPulse(link, release, linkNow) : 0;
    case 'link.position':
      return link ? linkBeatsAt(link, linkNow) : 0;
  }
}

function hash(n: number): number {
  const x = Math.sin(n * 127.1) * 43758.5453;
  return x - Math.floor(x);
}

/** Valeur aléatoire qui glisse doucement d'un tirage au suivant (une fois par période). */
function smoothRandom(t: number): number {
  const i = Math.floor(t);
  const f = t - i;
  const u = f * f * (3 - 2 * f);
  return hash(i) * (1 - u) + hash(i + 1) * u;
}

/**
 * Calcule, image par image, la valeur effective des paramètres d'effets
 * après application des modulations (valeur = base + source lissée * amount).
 */
export class ModulationEngine {
  private smoothed = new Map<string, number>();

  /**
   * `link` : état Projekt Link (sans lui, les sources link.* valent 0).
   * `linkNow` : instant courant dans la même horloge (en secondes) que ceux de `link` ; par défaut `time`.
   */
  evaluate(
    scene: Scene,
    audio: AudioFrame,
    time: number,
    link?: LinkState,
    linkNow: number = time,
  ): Map<string, Record<string, number>> {
    const out = new Map<string, Record<string, number>>();
    for (const e of scene.effects) out.set(e.id, effectParams(e.type, e.params));

    for (const m of scene.modulations) {
      const params = out.get(m.target.effectId);
      const effect = scene.effects.find((e) => e.id === m.target.effectId);
      const def = effect && getEffect(effect.type)?.params[m.target.param];
      if (!params || !def) continue;

      const raw = modulationSourceValue(m, audio, time, link, linkNow);
      const prev = this.smoothed.get(m.id) ?? raw;
      const v = prev * m.smoothing + raw * (1 - m.smoothing);
      this.smoothed.set(m.id, v);

      const base = params[m.target.param] ?? def.default;
      params[m.target.param] = Math.min(def.max, Math.max(def.min, base + v * m.amount));
    }
    return out;
  }
}
