import { LINK_MACROS, LINK_SLOTS, linkBeatsAt, type LinkState, type Scene, type SceneOp } from '@projekt/core';
import { h } from './dom.ts';

/** Un slot est connecté si son dernier hello date de moins de cette durée (s). */
export const HELLO_TIMEOUT = 5;

const NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];

/** Nom d'une note MIDI selon la convention d'Ableton (60 = C3). -1 = toutes les notes. */
export function noteName(note: number): string {
  if (note < 0) return 'toutes';
  return `${NOTE_NAMES[note % 12]}${Math.floor(note / 12) - 2}`;
}

/** Ce que l'apprentissage a capté : une note (slot, note) ou une macro (slot, index). */
export type LearnResult = { slot: number; note?: number; index?: number };

interface Learning {
  id: string;
  mode: 'note' | 'macro';
  since: number;
  macros: Record<string, number[]>;
  done: (r: LearnResult) => void;
}

const now = () => Date.now() / 1000;

/** État Ableton partagé entre le panneau (réglages, section Ableton) et la console (réception). */
export class LinkHub {
  state: LinkState | undefined;
  private learning: Learning | null = null;
  private onFrame: (() => void) | null = null;

  /** Identifiant de la modulation en cours d'apprentissage, pour afficher son bouton en attente. */
  get learningId(): string | null {
    return this.learning?.id ?? null;
  }

  setState(state: LinkState): void {
    this.state = state;
    this.checkLearn();
  }

  /** Rafraîchit les éléments en direct de la section Ableton (appelé à chaque image). */
  tick(): void {
    this.onFrame?.();
  }

  setFrameHandler(fn: (() => void) | null): void {
    this.onFrame = fn;
  }

  /** Attend la prochaine note (mode « note ») ou le prochain mouvement de macro (mode « macro »). */
  learn(id: string, mode: 'note' | 'macro', done: (r: LearnResult) => void): void {
    const macros: Record<string, number[]> = {};
    for (const [k, s] of Object.entries(this.state?.slots ?? {})) macros[k] = s.macros.slice();
    this.learning = { id, mode, since: now(), macros, done };
  }

  cancelLearn(): void {
    this.learning = null;
  }

  private checkLearn(): void {
    const l = this.learning;
    if (!l || !this.state) return;
    for (const [key, slot] of Object.entries(this.state.slots)) {
      let result: LearnResult | null = null;
      if (l.mode === 'note') {
        const e = slot.notes.findLast((n) => n.on >= l.since);
        if (e) result = { slot: Number(key), note: e.note };
      } else {
        const before = l.macros[key];
        const i = slot.macros.findIndex((v, k) => Math.abs(v - (before?.[k] ?? 0)) > 0.02);
        if (i >= 0) result = { slot: Number(key), index: i + 1 };
      }
      if (result) {
        this.learning = null;
        l.done(result);
        return;
      }
    }
  }
}

/**
 * Opération qui enregistre le nom d'un slot dans scene.link.slots (chaîne vide = nom retiré).
 * Le cœur n'a pas encore d'opération dédiée : « set_link » (remplace scene.link) est celle qu'il doit exposer.
 */
export function slotNameOp(scene: Scene, slot: number, name: string): SceneOp {
  const slots = { ...(scene.link?.slots ?? {}) };
  if (name) slots[String(slot)] = name;
  else delete slots[String(slot)];
  return { op: 'set_link', link: { slots } } as unknown as SceneOp;
}

/** Libellé d'un slot : « 2 - Kick » ou « 2 ». */
export function slotLabel(scene: Scene, slot: number): string {
  const name = scene.link?.slots[String(slot)];
  return name ? `${slot} - ${name}` : String(slot);
}

interface SlotView {
  kind: HTMLElement;
  level: HTMLElement;
  macros: HTMLElement[];
  notes: HTMLElement;
}

/** Section « Ableton » : le squelette est construit une fois, puis seuls les textes et jauges bougent. */
export function abletonSection(scene: Scene, hub: LinkHub, apply: (ops: SceneOp[]) => void): HTMLElement[] {
  const status = h('span', { class: 'grow' });
  const transport = h('span', { class: 'grow' });
  const slotsBox = h('div', {});
  const views = new Map<string, SlotView>();
  let signature = '';

  const buildSlot = (n: number): HTMLElement => {
    const key = String(n);
    const name = h('input', {
      type: 'text',
      class: 'grow',
      placeholder: `Slot ${n}`,
      value: scene.link?.slots[key] ?? '',
      onchange: (e: Event) => apply([slotNameOp(scene, n, (e.target as HTMLInputElement).value.trim())]),
    });
    const kind = h('span', { class: 'value link-kind' });
    const level = h('div');
    const macros = Array.from({ length: LINK_MACROS }, () => h('div'));
    const notes = h('div', { class: 'link-notes muted' });
    views.set(key, { kind, level, macros, notes });
    return h(
      'div',
      { class: 'card' },
      h('div', { class: 'row' }, h('label', {}, `Slot ${n}`), name, kind),
      h('div', { class: 'row' }, h('label', {}, 'Niveau'), h('div', { class: 'meter' }, level)),
      h('div', { class: 'link-macros', title: 'Macros 1 à 8' }, ...macros.map((m, i) => h('div', { class: 'meter vertical', title: `Macro ${i + 1}` }, m))),
      notes,
    );
  };

  const update = () => {
    const state = hub.state;
    const t = now();
    const active: string[] = [];
    if (state) {
      for (let n = 1; n <= LINK_SLOTS; n++) {
        const s = state.slots[String(n)];
        if (s?.helloAt != null && t - s.helloAt < HELLO_TIMEOUT) active.push(String(n));
      }
    }
    status.textContent = active.length ? `Connecté (${active.length} slot${active.length > 1 ? 's' : ''})` : 'Aucun plugin détecté';
    status.className = active.length ? 'grow' : 'grow muted';

    if (state) {
      const tr = state.transport;
      const barBeats = (tr.num * 4) / tr.den;
      const beats = Math.max(0, linkBeatsAt(state, t));
      const bar = Math.floor(beats / barBeats) + 1;
      const beat = Math.floor(beats % barBeats) + 1;
      transport.textContent = `${tr.playing ? 'Lecture' : 'Arrêt'} - ${tr.bpm.toFixed(1)} bpm - mesure ${bar}, temps ${beat} (${tr.num}/${tr.den})`;
    } else transport.textContent = '-';

    // On ne reconstruit la liste que si les slots actifs changent, et jamais pendant une saisie de nom.
    const sig = active.join(',');
    if (sig !== signature && !slotsBox.contains(document.activeElement)) {
      signature = sig;
      views.clear();
      slotsBox.replaceChildren(
        ...(active.length ? active.map((k) => buildSlot(Number(k))) : [h('p', { class: 'empty' }, 'Aucun slot actif : chargez Projekt Link dans Ableton.')]),
      );
    }
    for (const k of active) {
      const v = views.get(k);
      const s = state!.slots[k]!;
      if (!v) continue;
      v.kind.textContent = s.kind ?? '';
      v.level.style.width = `${Math.min(1, s.rms) * 100}%`;
      v.macros.forEach((m, i) => (m.style.height = `${(s.macros[i] ?? 0) * 100}%`));
      const last = s.notes.slice(-5).reverse();
      v.notes.textContent = last.length
        ? `Notes : ${last.map((e) => `${noteName(e.note)}${e.off === null ? '*' : ''} (${e.velocity.toFixed(2)})`).join(', ')}`
        : 'Aucune note reçue';
    }
  };

  hub.setFrameHandler(update);
  update();
  return [h('h2', {}, 'Ableton'), h('div', { class: 'row' }, h('label', {}, 'Connexion'), status), h('div', { class: 'row' }, h('label', {}, 'Transport'), transport), slotsBox];
}
