import type { LinkMessage } from '@projekt/core';
import { encodeOsc } from './osc.ts';

export const MASTER_KIND = 'master';
export const DEFAULT_EXPORT = { width: 3840, height: 2160, fps: 60 };

export interface MasterStatus {
  /** Nom de la scène en cours. */
  scene: string;
  /** 0 désarmée, 1 armée, 2 enregistre. */
  capture: 0 | 1 | 2;
  /** -1 aucun export, 0 à 1 en cours. */
  exportProgress: number;
  /** Dernier état lisible. */
  message: string;
}

/** Message `/projekt/status` du contrat : i connected (1), s scene, i capture, f exportProgress, s message. */
export function encodeStatus(s: MasterStatus): Buffer {
  return encodeOsc('/projekt/status', [1, s.scene, s.capture, { f: s.exportProgress }, s.message]);
}

/** Actions de /projekt/control, décodées. */
export type ControlAction =
  | { action: 'scene'; n: number }
  | { action: 'black'; value: number }
  | { action: 'fullscreen'; on: boolean }
  | { action: 'capture'; on: boolean }
  | { action: 'export'; width: number; height: number; fps: number }
  | { action: 'export_cancel' };

const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const posInt = (v: unknown, fallback: number): number => {
  const n = num(v);
  return n !== null && n >= 1 ? Math.round(n) : fallback;
};

/** Décode les arguments de /projekt/control ; null si l'action est inconnue ou mal formée. */
export function parseControl(args: LinkMessage['args']): ControlAction | null {
  const action = args[0];
  if (typeof action !== 'string') return null;
  switch (action) {
    case 'scene': {
      const n = num(args[1]);
      return n !== null && Number.isInteger(n) ? { action, n } : null;
    }
    case 'black': {
      const v = num(args[1]);
      return v === null ? null : { action, value: Math.min(1, Math.max(0, v)) };
    }
    case 'fullscreen':
    case 'capture': {
      const v = num(args[1]);
      return v === null ? null : { action, on: v !== 0 };
    }
    case 'export':
      return {
        action,
        width: posInt(args[1], DEFAULT_EXPORT.width),
        height: posInt(args[2], DEFAULT_EXPORT.height),
        fps: posInt(args[3], DEFAULT_EXPORT.fps),
      };
    case 'export_cancel':
      return { action };
    default:
      return null;
  }
}

export interface MasterDeps {
  send: (data: Buffer, port: number, address: string) => void;
  status: () => Omit<MasterStatus, 'message'>;
  /** Charge la scène n de la table ; renvoie le message à afficher. Ne lève pas si le numéro est vide. */
  loadSceneNumber: (n: number) => Promise<string>;
  setBlack: (v: number) => void;
  setFullscreen: (on: boolean) => Promise<void> | void;
  setCapture: (on: boolean) => void;
  startExport: (p: { width: number; height: number; fps: number }) => { ok: boolean; message: string };
  cancelExport: () => { ok: boolean; message: string };
  /** Appelé quand le message de status change (pour prévenir la console). */
  changed?: () => void;
  log?: (message: string) => void;
}

/** Pilotage depuis le plugin Master : commandes /projekt/control et retour /projekt/status. */
export class MasterController {
  private target: { address: string; port: number } | null = null;
  private message = '';

  private readonly deps: MasterDeps;

  constructor(deps: MasterDeps) {
    this.deps = deps;
  }

  /** Adresse du dernier hello de kind master, ou null. */
  get master(): { address: string; port: number } | null {
    return this.target;
  }

  get lastMessage(): string {
    return this.message;
  }

  /** Change le message de status et l'envoie. */
  setMessage(message: string): void {
    this.message = message;
    this.sendStatus();
    this.deps.changed?.();
  }

  /** Envoie le status au Master connu (sans effet s'il n'y en a pas). */
  sendStatus(): void {
    if (!this.target) return;
    this.deps.send(encodeStatus({ ...this.deps.status(), message: this.message }), this.target.port, this.target.address);
  }

  /** À appeler pour chaque message reçu. */
  async handle(m: LinkMessage, from: { address: string; port: number }): Promise<void> {
    if (m.address === '/projekt/hello' && m.args[1] === MASTER_KIND) {
      this.target = { address: from.address, port: from.port };
      this.sendStatus();
      return;
    }
    if (m.address !== '/projekt/control') return;
    const c = parseControl(m.args);
    if (!c) {
      this.deps.log?.(`Projekt Link : commande inconnue ${JSON.stringify(m.args.map(String))}`);
      return;
    }
    try {
      await this.run(c);
    } catch (e) {
      this.setMessage(`Erreur : ${(e as Error).message}`);
    }
  }

  private async run(c: ControlAction): Promise<void> {
    switch (c.action) {
      case 'scene':
        this.setMessage(await this.deps.loadSceneNumber(c.n));
        return;
      case 'black':
        this.deps.setBlack(c.value);
        return;
      case 'fullscreen':
        await this.deps.setFullscreen(c.on);
        this.setMessage(c.on ? 'Sortie projecteur ouverte' : 'Sortie projecteur fermée');
        return;
      case 'capture':
        this.deps.setCapture(c.on);
        return;
      case 'export':
        this.setMessage(this.deps.startExport(c).message);
        return;
      case 'export_cancel':
        this.setMessage(this.deps.cancelExport().message);
        return;
    }
  }
}
