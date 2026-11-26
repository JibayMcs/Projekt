/**
 * Export hors ligne du clip MP4 (docs/projekt-link.md, « Export hors ligne »).
 *
 * Une fenêtre cachée rend la capture image par image (rejeu des évènements, horloge manuelle,
 * rendu sans calage) et envoie les pixels ici ; ils partent dans l'entrée standard de ffmpeg,
 * qui assemble les images et audio.wav en MP4. Une seule image est rendue d'avance : la fenêtre
 * attend que ffmpeg ait accepté l'image précédente (contre-pression), rien ne s'empile en mémoire.
 */
import { BrowserWindow, ipcMain, type IpcMainEvent, type IpcMainInvokeEvent } from 'electron';
import { spawn, type ChildProcessByStdio } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, readFile, rename, rm } from 'node:fs/promises';
import { basename, join } from 'node:path';
import type { Readable, Writable } from 'node:stream';
import { parseCaptureEvents, parseCaptureMeta, SILENCE, userEffects, type Scene } from '@projekt/core';
import type { ExportJob } from '../preload/export.ts';
import { analyzeAudio, parseWav } from './audio-offline.ts';
import { listCaptures, type CaptureFileMeta } from './capture-writer.ts';
import { chooseEncoder, exportFileName, exportSize, ffmpegArgs, resolveFfmpeg } from './ffmpeg.ts';
import { readSceneFile } from './scene-file.ts';

export interface ExportParams {
  width: number;
  height: number;
  fps: number;
  /** Dossier de la capture à rendre ; défaut : la dernière capture. */
  captureDir?: string;
}

export interface ExportResult {
  ok: boolean;
  /** Message lisible, repris dans le status envoyé au Master. */
  message: string;
}

/** Fin d'un export : réussi (file), en erreur, ou annulé. */
export interface ExportEnd {
  ok: boolean;
  cancelled: boolean;
  message: string;
  file?: string;
}

export interface ExportDeps {
  /** Dossier des captures (<userData>/captures). */
  capturesRoot: () => string;
  /** Dossier de sortie (Vidéos de l'utilisateur). */
  outputDir: () => string;
  /** Chemin de la scène n de la table des scènes, s'il y en a une. */
  sceneTablePath: (n: number) => string | undefined;
  /** Dossier de la capture en cours d'enregistrement, s'il y en a une (jamais exportée). */
  currentCapture: () => string | null;
  /** Emplacements possibles du ffmpeg embarqué. */
  embeddedFfmpeg: () => string[];
  /** Crée la fenêtre cachée et y charge la page d'export. */
  createWindow: () => BrowserWindow;
  log?: (message: string) => void;
}

export const MAX_FPS = 240;
/** Une image qui n'arrive pas dans ce délai arrête l'export (fenêtre bloquée). */
const FRAME_TIMEOUT_MS = 120_000;

type Listener = (progress: number, message: string) => void;
const listeners = new Set<Listener>();
const endListeners = new Set<(end: ExportEnd) => void>();
let deps: ExportDeps | null = null;
let current: ExportJobRunner | null = null;

/** À appeler une fois au démarrage, avant tout export. */
export function configureExport(d: ExportDeps): void {
  deps = d;
}

function emit(progress: number, message: string): void {
  for (const cb of listeners) cb(progress, message);
}

/** Lance l'export de la dernière capture (ou de `captureDir`). La suite arrive par onExportChange. */
export function startExport(params: ExportParams): ExportResult {
  if (!deps) return { ok: false, message: 'Export indisponible (non configuré)' };
  if (current) return { ok: false, message: 'Un export est déjà en cours' };
  if (params.captureDir && params.captureDir === deps.currentCapture()) return { ok: false, message: 'Capture en cours : attendre la fin de l\'enregistrement' };
  const fps = Math.round(params.fps);
  if (!(fps >= 1 && fps <= MAX_FPS)) return { ok: false, message: `Cadence invalide : ${params.fps} (1 à ${MAX_FPS} i/s)` };
  if (!(params.width >= 16 && params.height >= 16)) return { ok: false, message: `Taille invalide : ${params.width}x${params.height}` };
  const size = exportSize(params.width, params.height);
  const job = new ExportJobRunner(deps, { ...params, ...size, fps });
  current = job;
  void job.run().then((end) => {
    if (current === job) current = null;
    emit(-1, end.message);
    for (const cb of endListeners) cb(end);
  });
  return { ok: true, message: `Export ${size.width}x${size.height} ${fps} i/s : préparation` };
}

/** Arrête l'export en cours : ffmpeg est arrêté et le fichier partiel supprimé. */
export function cancelExport(): ExportResult {
  if (!current) return { ok: false, message: 'Aucun export en cours' };
  current.cancel();
  return { ok: true, message: 'Export annulé' };
}

/** Avancement : -1 aucun export, 0 à 1 en cours. */
export function exportProgress(): number {
  return current ? current.progress : -1;
}

/** Abonnement aux changements d'avancement ou de message ; renvoie la fonction de désabonnement. */
export function onExportChange(cb: Listener): () => void {
  listeners.add(cb);
  return () => listeners.delete(cb);
}

/** Abonnement à la fin des exports (réussi, erreur ou annulé). */
export function onExportEnd(cb: (end: ExportEnd) => void): () => void {
  endListeners.add(cb);
  return () => endListeners.delete(cb);
}

class Cancelled extends Error {}

/** Dernières lignes d'erreur de ffmpeg, pour un message lisible. */
function ffmpegError(stderr: string, code: number | null, signal: NodeJS.Signals | null): string {
  const lines = stderr.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  const last = lines.slice(-2).join(' / ');
  const why = signal ? `arrêté (${signal})` : `code ${code}`;
  return `ffmpeg a échoué (${why})${last ? ` : ${last}` : ''}`;
}

/** Un export : préparation, rendu, encodage, nettoyage. */
class ExportJobRunner {
  progress = 0;
  private cancelled = false;
  private ffmpeg: ChildProcessByStdio<Writable, null, Readable> | null = null;
  private win: BrowserWindow | null = null;
  private partFile: string | null = null;
  private fail: ((e: Error) => void) | null = null;
  private lastEmit = 0;
  private lastPercent = -1;

  private readonly deps: ExportDeps;
  private readonly params: Required<Omit<ExportParams, 'captureDir'>> & { captureDir?: string };

  constructor(d: ExportDeps, params: ExportJobRunner['params']) {
    this.deps = d;
    this.params = params;
  }

  cancel(): void {
    if (this.cancelled) return;
    this.cancelled = true;
    this.fail?.(new Cancelled('Export annulé'));
  }

  private check(): void {
    if (this.cancelled) throw new Cancelled('Export annulé');
  }

  private setProgress(p: number, message: string, force = false): void {
    this.progress = Math.min(1, Math.max(0, p));
    const percent = Math.floor(this.progress * 100);
    const now = Date.now();
    // Au plus 4 envois par seconde : le status part en UDP vers le Master à chaque changement.
    if (!force && percent === this.lastPercent && now - this.lastEmit < 1000) return;
    if (!force && now - this.lastEmit < 250) return;
    this.lastPercent = percent;
    this.lastEmit = now;
    emit(this.progress, message);
  }

  async run(): Promise<ExportEnd> {
    try {
      const file = await this.execute();
      return { ok: true, cancelled: false, message: `Clip exporté : ${file}`, file };
    } catch (e) {
      const cancelled = e instanceof Cancelled;
      const message = cancelled ? 'Export annulé' : `Export impossible : ${(e as Error).message}`;
      if (!cancelled) this.deps.log?.(message);
      return { ok: false, cancelled, message };
    } finally {
      await this.cleanup();
    }
  }

  private async cleanup(): Promise<void> {
    const ff = this.ffmpeg;
    if (ff && ff.pid !== undefined && ff.exitCode === null && ff.signalCode === null) {
      ff.stdin.destroy();
      ff.kill('SIGKILL');
      // Le fichier partiel n'est supprimé qu'une fois ffmpeg arrêté (sous Windows, il reste verrouillé avant).
      await new Promise((r) => {
        const t = setTimeout(r, 5000);
        ff.once('close', () => {
          clearTimeout(t);
          r(undefined);
        });
      });
    }
    this.ffmpeg = null;
    if (this.win && !this.win.isDestroyed()) this.win.destroy();
    this.win = null;
    ipcMain.removeHandler('export:job');
    ipcMain.removeHandler('export:frame');
    ipcMain.removeAllListeners('export:fail');
    ipcMain.removeAllListeners('export:warn');
    if (this.partFile) await rm(this.partFile, { force: true }).catch(() => {});
    this.partFile = null;
  }

  /** Dossier de capture : celui demandé, sinon la plus récente terminée (la capture en cours est exclue). */
  private async captureDir(): Promise<string> {
    if (this.params.captureDir) return this.params.captureDir;
    const current = this.deps.currentCapture();
    const list = await listCaptures(this.deps.capturesRoot());
    const last = list.find((c) => c.dir !== current);
    if (!last) throw new Error(current ? 'aucune capture terminée à exporter (une capture est en cours)' : 'aucune capture à exporter');
    return last.dir;
  }

  private async prepare(dir: string): Promise<{ job: ExportJob; audioPath?: string; name: string; missingScenes: string[] }> {
    const { width, height, fps } = this.params;
    let meta: Partial<CaptureFileMeta> | null;
    try {
      meta = parseCaptureMeta(await readFile(join(dir, 'capture.json'), 'utf8'));
    } catch {
      throw new Error(`capture illisible (${basename(dir)}/capture.json)`);
    }
    if (!meta) throw new Error(`capture.json invalide (${basename(dir)})`);

    let scene: Scene;
    try {
      scene = await readSceneFile(join(dir, meta.sceneFile ?? 'scene.json'));
    } catch {
      if (!meta.scenePath || !existsSync(meta.scenePath)) throw new Error('scène de la capture introuvable (scene.json)');
      scene = await readSceneFile(meta.scenePath);
    }

    // Durée de référence : celle de l'audio (le clip s'arrête avec le son).
    const audioPath = join(dir, 'audio.wav');
    let duration = meta.duration ?? 0;
    let audio = [] as ExportJob['audio'];
    let hasAudio = false;
    if (existsSync(audioPath)) {
      const buf = await readFile(audioPath);
      const wav = parseWav(buf);
      if (wav.dataBytes > 0) {
        hasAudio = true;
        duration = wav.duration;
        const frames = Math.max(1, Math.round(duration * fps));
        const aligned = (buf.byteOffset + wav.dataOffset) % 2 === 0;
        const bytes = buf.subarray(wav.dataOffset, wav.dataOffset + wav.dataBytes);
        const pcm = aligned ? new Int16Array(bytes.buffer, bytes.byteOffset, bytes.length / 2) : new Int16Array(new Uint8Array(bytes).buffer);
        audio = analyzeAudio(pcm, wav.channels, wav.sampleRate, fps, frames);
      }
    }
    if (!(duration > 0)) throw new Error('capture vide (durée nulle)');
    const frames = Math.max(1, Math.round(duration * fps));
    if (!hasAudio) audio = Array.from({ length: frames }, () => SILENCE);

    let events: ExportJob['events'] = [];
    try {
      events = parseCaptureEvents(await readFile(join(dir, 'events.jsonl'), 'utf8'));
    } catch {
      this.deps.log?.('Export : events.jsonl absent, rendu sans évènements Ableton');
    }

    // Scènes chargées par le Master pendant la capture : lues maintenant dans la table des scènes.
    const scenes: Record<string, Scene> = {};
    const missingScenes: string[] = [];
    for (const e of events) {
      if (e.address !== '/projekt/control' || e.args[0] !== 'scene' || typeof e.args[1] !== 'number') continue;
      const key = String(e.args[1]);
      if (key in scenes || missingScenes.includes(key)) continue;
      const path = this.deps.sceneTablePath(e.args[1]);
      if (!path || !existsSync(path)) {
        // Scène chargée pendant la capture mais absente de la table : elle est ignorée au rendu.
        missingScenes.push(key);
        this.deps.log?.(`Export : scène ${key} absente de la table des scènes, ignorée au rendu`);
        continue;
      }
      try {
        scenes[key] = await readSceneFile(path);
      } catch (err) {
        this.deps.log?.(`Export : scène ${key} illisible (${(err as Error).message})`);
      }
    }

    return {
      job: { width, height, fps, frames, scene, scenes, modules: userEffects(), events, audio },
      audioPath: hasAudio ? audioPath : undefined,
      name: exportFileName(meta.sceneName ?? String(meta.scene ?? scene.name), basename(dir)),
      missingScenes,
    };
  }

  private async execute(): Promise<string> {
    const { width, height, fps } = this.params;
    this.setProgress(0, 'Export : préparation', true);
    const dir = await this.captureDir();
    const { job, audioPath, name, missingScenes } = await this.prepare(dir);
    this.check();
    if (missingScenes.length) {
      this.setProgress(0, `Export : scène(s) ${missingScenes.join(', ')} absente(s) de la table, ignorée(s) au rendu`, true);
    }

    const bin = resolveFfmpeg(this.deps.embeddedFfmpeg());
    const encoder = await chooseEncoder(bin.path);
    this.check();
    const outDir = this.deps.outputDir();
    await mkdir(outDir, { recursive: true });
    let output = join(outDir, name);
    for (let i = 2; existsSync(output); i++) output = join(outDir, name.replace(/\.mp4$/, `-${i}.mp4`));
    const part = `${output}.part`;
    this.partFile = part;
    this.deps.log?.(`Export : ${job.frames} images ${width}x${height} à ${fps} i/s, ${encoder}, ffmpeg ${bin.source} (${bin.path}) vers ${output}`);

    const ff = spawn(bin.path, ffmpegArgs({ width, height, fps, encoder, audio: audioPath, output: part, bottomUp: true }), {
      stdio: ['pipe', 'ignore', 'pipe'],
      windowsHide: true,
    });
    this.ffmpeg = ff;
    let stderr = '';
    ff.stderr.setEncoding('utf8');
    ff.stderr.on('data', (s: string) => (stderr = (stderr + s).slice(-8000)));
    // Une écriture après la mort de ffmpeg (EPIPE) : l'erreur est remontée par « close ».
    ff.stdin.on('error', () => {});

    const label = `${width}x${height} ${fps} i/s`;
    await new Promise<void>((resolve, reject) => {
      let next = 0;
      let rendered = false;
      let timer: NodeJS.Timeout | undefined;
      const fail = (e: Error) => {
        clearTimeout(timer);
        reject(e);
      };
      this.fail = fail;
      const arm = () => {
        clearTimeout(timer);
        timer = setTimeout(() => fail(new Error('le rendu ne répond plus')), FRAME_TIMEOUT_MS);
      };

      ff.on('error', (e) => fail(new Error(`lancement de ffmpeg impossible (${e.message})`)));
      ff.on('close', (code, signal) => {
        clearTimeout(timer);
        if (this.cancelled) return;
        if (code === 0 && rendered) resolve();
        else fail(new Error(ffmpegError(stderr, code, signal)));
      });

      const win = this.deps.createWindow();
      this.win = win;
      const ours = (e: IpcMainEvent | IpcMainInvokeEvent) => !win.isDestroyed() && e.sender === win.webContents;
      win.webContents.on('render-process-gone', (_e, d) => fail(new Error(`fenêtre de rendu arrêtée (${d.reason})`)));
      win.webContents.on('did-fail-load', (_e, _code, desc) => fail(new Error(`page d'export introuvable (${desc})`)));
      ipcMain.handle('export:job', (e) => {
        if (!ours(e)) throw new Error('fenêtre inconnue');
        arm();
        return job;
      });
      ipcMain.on('export:fail', (e, message: string) => ours(e) && fail(new Error(`rendu : ${message}`)));
      ipcMain.on('export:warn', (e, message: string) => ours(e) && this.deps.log?.(`Export : ${message}`));
      ipcMain.handle('export:frame', async (e, index: number, pixels: Uint8Array) => {
        if (!ours(e) || this.cancelled) return false;
        if (index !== next) {
          fail(new Error(`image ${index} reçue, ${next} attendue`));
          return false;
        }
        if (!(pixels instanceof Uint8Array) || pixels.byteLength !== width * height * 4) {
          fail(new Error(`image ${index} de taille inattendue (${pixels?.byteLength} octets)`));
          return false;
        }
        arm();
        next++;
        const stdin = ff.stdin;
        if (!stdin.writable) return false;
        // write() renvoie false au-delà du tampon : on attend que ffmpeg ait consommé.
        if (!stdin.write(pixels)) await new Promise<void>((r) => {
          const done = () => {
            stdin.off('drain', done);
            stdin.off('close', done);
            r();
          };
          stdin.on('drain', done);
          stdin.on('close', done);
        });
        if (next === job.frames) {
          rendered = true;
          clearTimeout(timer);
          stdin.end();
          this.setProgress(1, `Export ${label} : encodage final`, true);
        } else {
          this.setProgress(next / job.frames, `Export ${label} : image ${next}/${job.frames} (${Math.floor((100 * next) / job.frames)} %)`);
        }
        return !this.cancelled;
      });
      arm();
    });
    this.check();
    await rename(part, output);
    this.partFile = null;
    return output;
  }
}
