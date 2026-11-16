import { contextBridge, ipcRenderer, type IpcRendererEvent } from 'electron';
import type { AudioFrame, LinkState, EffectModule, Scene, SceneOp } from '@projekt/core';

function on<T>(channel: string, cb: (payload: T) => void): () => void {
  const listener = (_e: IpcRendererEvent, payload: T) => cb(payload);
  ipcRenderer.on(channel, listener);
  return () => ipcRenderer.removeListener(channel, listener);
}

export interface MaskPatch {
  x: number;
  y: number;
  w: number;
  h: number;
  data: Uint8Array;
}

const api = {
  getScene: (): Promise<Scene> => ipcRenderer.invoke('scene:get'),
  newScene: (): Promise<Scene> => ipcRenderer.invoke('scene:new'),
  apply: (ops: SceneOp[], coalesceKey?: string): Promise<Scene> => ipcRenderer.invoke('scene:apply', ops, coalesceKey),
  undo: (): Promise<boolean> => ipcRenderer.invoke('scene:undo'),
  redo: (): Promise<boolean> => ipcRenderer.invoke('scene:redo'),
  save: (saveAs = false): Promise<string | null> => ipcRenderer.invoke('scene:save', saveAs),
  open: (): Promise<Scene | null> => ipcRenderer.invoke('scene:open'),
  pickFile: (kind: 'image' | 'audio' | 'media'): Promise<string | null> => ipcRenderer.invoke('file:pick', kind),
  getEffectModules: (): Promise<{ modules: EffectModule[] }> => ipcRenderer.invoke('effects:get'),
  onEffectModules: (cb: (modules: EffectModule[]) => void) => on('effects:changed', cb),
  /** La console compile un shader candidat et renvoie l'erreur éventuelle. */
  onEffectCheck: (cb: (req: { id: number; modules: EffectModule[] }) => string | null) =>
    on<{ id: number; modules: EffectModule[] }>('effects:check', (req) => ipcRenderer.send(`effects:check:${req.id}`, cb(req))),
  onScene: (cb: (scene: Scene) => void) => on('scene:changed', cb),

  listDisplays: (): Promise<{ id: number; label: string }[]> => ipcRenderer.invoke('displays:list'),
  openProjector: (displayId?: number): Promise<void> => ipcRenderer.invoke('projector:open', displayId),
  getProjectorSize: (): Promise<{ width: number; height: number } | null> => ipcRenderer.invoke('projector:size'),
  onProjectorSize: (cb: (size: { width: number; height: number }) => void) => on('projector:size', cb),

  sendMaskPatch: (patch: MaskPatch) => ipcRenderer.send('mask:patch', patch),
  onMaskPatch: (cb: (patch: MaskPatch) => void) => on('mask:patch', cb),
  /** Carte complète (création, chargement) : évite d'attendre un fichier. */
  sendMaskReplace: (map: { width: number; height: number; data: Uint8Array }) => ipcRenderer.send('mask:replace', map),
  onMaskReplace: (cb: (map: { width: number; height: number; data: Uint8Array }) => void) => on('mask:replace', cb),
  sendCursor: (c: { x: number; y: number; radius: number } | null) => ipcRenderer.send('mask:cursor', c),
  onCursor: (cb: (c: { x: number; y: number; radius: number } | null) => void) => on('mask:cursor', cb),
  sendFocus: (f: { index: number; dim: number }) => ipcRenderer.send('mask:focus', f),
  onFocus: (cb: (f: { index: number; dim: number }) => void) => on('mask:focus', cb),
  saveIndexMap: (p: { width: number; height: number; data: Uint8Array; touched: number[] }): Promise<Scene> =>
    ipcRenderer.invoke('mask:save', p),
  newSheet: (width: number, height: number): Promise<Scene> => ipcRenderer.invoke('mask:new-sheet', width, height),

  sendAudio: (frame: AudioFrame) => ipcRenderer.send('audio:frame', frame),
  onAudio: (cb: (frame: AudioFrame) => void) => on('audio:frame', cb),
  /** État Projekt Link (Ableton), au plus 60 fois par seconde. */
  onLink: (cb: (state: LinkState) => void) => on('link:state', cb),

  onSnapshotRequest: (cb: (req: { id: number; width?: number }) => string) =>
    on<{ id: number; width?: number }>('snapshot:request', (req) => ipcRenderer.send(`snapshot:${req.id}`, cb(req))),

  assetUrl: (path: string) => `projekt-asset://local${encodeURI(path)}`,
};

export type ProjektApi = typeof api;

contextBridge.exposeInMainWorld('projekt', api);
