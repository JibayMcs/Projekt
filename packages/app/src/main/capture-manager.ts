import { existsSync } from 'node:fs';
import { join } from 'node:path';
import type { LinkMessage, LinkState, Scene } from '@projekt/core';
import { CaptureWriter, captureDirName, type CaptureFileMeta } from './capture-writer.ts';

/** État de capture envoyé au Master : 0 désarmée, 1 armée, 2 enregistre. */
export type CaptureState = 0 | 1 | 2;

export interface CaptureSceneInfo {
  scene: Scene;
  scenePath?: string;
  /** Numéro de la table des scènes si la scène vient d'une commande du Master. */
  sceneNumber?: number;
}

export interface CaptureManagerOptions {
  /** Dossier des captures (<userData>/captures). */
  root: () => string;
  sceneInfo: () => CaptureSceneInfo;
  /** Appelé à chaque changement d'état (armée, début, fin). */
  onChange: (finished?: CaptureFileMeta) => void;
  log?: (message: string) => void;
}

/** État déjà connu au départ, rejoué à t = 0 pour que le rejeu retrouve les macros et les slots. */
function initialEvents(state: LinkState): { address: string; args: (number | string)[] }[] {
  const out: { address: string; args: (number | string)[] }[] = [];
  for (const [key, slot] of Object.entries(state.slots)) {
    const n = Number(key);
    if (slot.helloAt === null) continue;
    out.push({ address: '/projekt/hello', args: [n, slot.kind ?? 'notes', 'capture'] });
    slot.macros.forEach((v, i) => v !== 0 && out.push({ address: '/projekt/macro', args: [n, i + 1, v] }));
  }
  return out;
}

/**
 * Armement et déroulement de la capture : armée, elle démarre au premier transport en lecture
 * et s'arrête à l'arrêt du transport (ou au désarmement).
 */
export class CaptureManager {
  private armed = false;
  private writer: CaptureWriter | null = null;
  private starting: { buffered: { m: LinkMessage; at: number }[] } | null = null;
  private lastFinished: CaptureFileMeta | null = null;
  private lastFinishedDir: string | null = null;
  private pendingFinish: Promise<unknown> = Promise.resolve();
  /** Création du dossier et du writer en cours (pour que `flush` ne rate pas une capture qui démarre). */
  private startDone: Promise<unknown> = Promise.resolve();

  private readonly opts: CaptureManagerOptions;

  constructor(opts: CaptureManagerOptions) {
    this.opts = opts;
  }

  get state(): CaptureState {
    if (!this.armed) return 0; // désarmée pendant la création du dossier : la capture se termine toute seule
    return this.writer || this.starting ? 2 : 1;
  }

  /** Dossier de la capture en cours. */
  get currentDir(): string | null {
    return this.writer?.dir ?? null;
  }

  get currentDuration(): number {
    return this.writer?.duration ?? 0;
  }

  get last(): CaptureFileMeta | null {
    return this.lastFinished;
  }

  /** Dossier de la dernière capture terminée. */
  get lastDir(): string | null {
    return this.lastFinishedDir;
  }

  setArmed(on: boolean): void {
    if (this.armed === on) return;
    this.armed = on;
    if (!on) this.stop();
    this.opts.onChange();
  }

  /** Attend la fin des écritures en cours (arrêt de l'application, tests). */
  async flush(): Promise<void> {
    await this.startDone;
    await this.pendingFinish;
  }

  /** À appeler pour chaque message reçu, après la mise à jour de `state`. `nowMs` : horloge en millisecondes. */
  onMessage(m: LinkMessage, state: LinkState, nowMs: number): void {
    if (this.starting) {
      this.starting.buffered.push({ m, at: nowMs });
      return;
    }
    if (this.writer) {
      this.writer.handle(m, nowMs);
      if (m.address === '/projekt/transport' && !state.transport.playing) this.stop();
      return;
    }
    if (this.armed && m.address === '/projekt/transport' && state.transport.playing) this.start(m, state, nowMs);
  }

  private start(first: LinkMessage, state: LinkState, nowMs: number): void {
    const buffered = [{ m: first, at: nowMs }];
    this.starting = { buffered };
    const startedAt = new Date();
    const info = this.opts.sceneInfo();
    let dir = join(this.opts.root(), captureDirName(startedAt));
    for (let i = 2; existsSync(dir); i++) dir = join(this.opts.root(), `${captureDirName(startedAt)}-${i}`);
    this.opts.onChange();
    this.startDone = CaptureWriter.create({
      dir,
      startedAt,
      nowMs,
      bpm: state.transport.bpm,
      beats: state.transport.beats,
      scene: info.scene,
      scenePath: info.scenePath,
      sceneNumber: info.sceneNumber,
      initial: initialEvents(state),
    })
      .then((w) => {
        this.writer = w;
        this.starting = null;
        for (const b of buffered) w.handle(b.m, b.at);
        // Le transport s'est arrêté, ou la capture a été désarmée, pendant la création du dossier.
        if (!this.armed || buffered.some((b) => b.m.address === '/projekt/transport' && b.m.args[0] === 0 && b !== buffered[0])) this.stop();
        else this.opts.onChange();
      })
      .catch((e: Error) => {
        this.starting = null;
        this.armed = false;
        this.opts.log?.(`Capture impossible : ${e.message}`);
        this.opts.onChange();
      });
  }

  private stop(): void {
    const w = this.writer;
    if (!w) return;
    this.writer = null;
    this.pendingFinish = this.pendingFinish.then(() =>
      w
        .finish()
        .then((meta) => {
          this.lastFinished = meta;
          this.lastFinishedDir = w.dir;
          this.opts.onChange(meta);
        })
        .catch((e: Error) => {
          this.opts.log?.(`Capture : écriture incomplète (${e.message})`);
          this.opts.onChange();
        }),
    );
    this.opts.onChange();
  }
}
