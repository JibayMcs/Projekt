/**
 * Preload de la fenêtre de rendu de l'export (cachée). Cette fenêtre ne charge que la page locale
 * d'export : elle tourne sans isolation de contexte pour que les pixels partent directement dans
 * l'IPC, sans la copie supplémentaire qu'imposerait le pont contextBridge.
 */
import { ipcRenderer } from 'electron';
import type { AudioFrame, CaptureEvent, EffectModule, Scene } from '@projekt/core';

/** Ce que la fenêtre d'export doit rendre. */
export interface ExportJob {
  width: number;
  height: number;
  fps: number;
  /** Nombre d'images : durée de l'audio x fps. */
  frames: number;
  /** Scène au début de la capture (assets en chemins absolus). */
  scene: Scene;
  /** Scènes de la table chargées pendant la capture (commandes « scene n »), par numéro. */
  scenes: Record<string, Scene>;
  /** Modules d'effets de l'utilisateur. */
  modules: EffectModule[];
  /** events.jsonl, trié par temps. */
  events: CaptureEvent[];
  /** Une image d'analyse audio par image vidéo. */
  audio: AudioFrame[];
}

const api = {
  job: (): Promise<ExportJob> => ipcRenderer.invoke('export:job'),
  /**
   * Envoie l'image `index` (RGBA, lignes de bas en haut). La promesse se résout quand ffmpeg l'a acceptée
   * (contre-pression) : false si l'export est arrêté.
   */
  frame: (index: number, pixels: Uint8Array): Promise<boolean> => ipcRenderer.invoke('export:frame', index, pixels),
  /** Erreur de rendu : l'export s'arrête avec ce message. */
  fail: (message: string): void => ipcRenderer.send('export:fail', message),
  /** Avertissement affiché dans le journal (ressource absente, vidéo non calée...). */
  warn: (message: string): void => ipcRenderer.send('export:warn', message),
  assetUrl: (path: string) => `projekt-asset://local${encodeURI(path)}`,
};

export type ExportApi = typeof api;

(window as unknown as { projektExport: ExportApi }).projektExport = api;
