import { createWriteStream, type WriteStream } from 'node:fs';
import { mkdir, open, readFile, readdir, rm, writeFile, type FileHandle } from 'node:fs/promises';
import { join } from 'node:path';
import { parseWav } from './audio-offline.ts';
import { formatCaptureEvent, parseCaptureMeta, type CaptureEvent, type CaptureMeta, type LinkMessage, type Scene } from '@projekt/core';

export const CAPTURE_VERSION = 1;
export const WAV_HEADER_BYTES = 44;

/** capture.json : les champs du cœur plus ce que Projekt sait en plus. */
export interface CaptureFileMeta extends CaptureMeta {
  /** Date de début (ISO 8601). */
  startedAt: string;
  /** Nom de la scène en cours au début. */
  sceneName?: string;
  /** Numéro de la table des scènes si elle a été chargée par une commande du Master. */
  sceneNumber?: number;
  /** Chemin du fichier de scène d'origine, s'il est enregistré. */
  scenePath?: string;
  /** Copie de la scène, dans le dossier de la capture. */
  sceneFile?: string;
  /** true si le Master a envoyé de l'audio (audio.wav existe). */
  hasAudio: boolean;
}

export interface CaptureStart {
  /** Dossier à créer pour la capture. */
  dir: string;
  /** Date de début. */
  startedAt: Date;
  /** Instant de départ, en millisecondes (horloge de `handle`). */
  nowMs: number;
  bpm: number;
  beats: number;
  scene: Scene;
  scenePath?: string;
  sceneNumber?: number;
  /** Évènements de l'état déjà connu au départ (hello, macros), datés 0. */
  initial?: { address: string; args: (number | string)[] }[];
}

function wavHeader(dataBytes: number, sampleRate: number, channels: number): Buffer {
  const h = Buffer.alloc(WAV_HEADER_BYTES);
  h.write('RIFF', 0);
  h.writeUInt32LE(36 + dataBytes, 4);
  h.write('WAVE', 8);
  h.write('fmt ', 12);
  h.writeUInt32LE(16, 16);
  h.writeUInt16LE(1, 20); // PCM
  h.writeUInt16LE(channels, 22);
  h.writeUInt32LE(sampleRate, 24);
  h.writeUInt32LE(sampleRate * channels * 2, 28);
  h.writeUInt16LE(channels * 2, 32);
  h.writeUInt16LE(16, 34);
  h.write('data', 36);
  h.writeUInt32LE(dataBytes, 40);
  return h;
}

const toNumber = (v: unknown): number | null => (typeof v === 'number' ? v : typeof v === 'bigint' ? Number(v) : null);

/**
 * Écrit une capture en flux : l'audio est posé à sa place dans audio.wav (écriture positionnée, les trous restent
 * silencieux), les évènements sont ajoutés ligne par ligne à events.jsonl. Rien d'important n'est gardé en mémoire.
 *
 * Horloge : avec de l'audio, `t = (samplePos - départ) / sampleRate` ; un évènement entre deux blocs reçoit le temps
 * du dernier bloc plus le temps écoulé depuis sa réception. Sans audio (ou avant le premier bloc), `t` suit le
 * transport : position en temps extrapolée depuis le dernier message de transport, convertie avec le tempo de départ.
 */
export class CaptureWriter {
  private audioFile: FileHandle | null = null;
  private audioQueue: Promise<void> = Promise.resolve();
  private audioFailed: Error | null = null;
  private readonly events: WriteStream;
  private sampleRate = 0;
  private channels = 0;
  private startSample = 0;
  private startBeats: number;
  private dataEnd = 0; // octets de données audio écrits au plus loin
  private lastBlockT = 0;
  private lastBlockMs = 0;
  private haveAudio = false;
  private lastT = 0;
  private transport: { playing: boolean; bpm: number; beats: number; at: number };
  private finished: Promise<CaptureFileMeta> | null = null;

  private readonly start: CaptureStart;

  private constructor(start: CaptureStart, events: WriteStream) {
    this.start = start;
    this.events = events;
    this.startBeats = start.beats;
    this.transport = { playing: true, bpm: start.bpm, beats: start.beats, at: start.nowMs };
  }

  static async create(start: CaptureStart): Promise<CaptureWriter> {
    await mkdir(start.dir, { recursive: true });
    await writeFile(join(start.dir, 'scene.json'), JSON.stringify(start.scene, null, 2));
    const w = new CaptureWriter(start, createWriteStream(join(start.dir, 'events.jsonl')));
    w.events.on('error', () => {}); // une erreur disque est remontée par finish
    for (const e of start.initial ?? []) w.writeEvent(0, e.address, e.args);
    await writeFile(join(start.dir, 'capture.json'), JSON.stringify(w.meta(0), null, 2)); // provisoire : lisible si Projekt plante
    return w;
  }

  get dir(): string {
    return this.start.dir;
  }

  /** Durée écrite jusqu'ici, en secondes. */
  get duration(): number {
    return Math.max(this.lastT, this.haveAudio ? this.dataEnd / (this.channels * 2) / this.sampleRate : 0);
  }

  private meta(duration: number): CaptureFileMeta {
    const { scene, scenePath, sceneNumber } = this.start;
    return {
      version: CAPTURE_VERSION,
      startSample: this.startSample,
      startBeats: this.startBeats,
      sampleRate: this.haveAudio ? this.sampleRate : 48000,
      channels: this.haveAudio ? this.channels : 2,
      bpm: this.start.bpm,
      duration,
      scene: sceneNumber ?? scene.name,
      startedAt: this.start.startedAt.toISOString(),
      sceneName: scene.name,
      ...(sceneNumber !== undefined ? { sceneNumber } : {}),
      ...(scenePath ? { scenePath } : {}),
      sceneFile: 'scene.json',
      hasAudio: this.haveAudio,
    };
  }

  /** Temps de capture d'un évènement reçu à `nowMs`. */
  private clock(nowMs: number): number {
    if (this.haveAudio) return Math.max(this.lastBlockT, this.lastBlockT + (nowMs - this.lastBlockMs) / 1000);
    const tr = this.transport;
    const beats = tr.beats + (tr.playing ? ((nowMs - tr.at) / 1000) * (tr.bpm / 60) : 0);
    return Math.max(0, ((beats - this.startBeats) * 60) / (this.start.bpm || 120));
  }

  private writeEvent(t: number, address: string, args: (number | string)[]): void {
    const e: CaptureEvent = { t: Math.round(t * 1e6) / 1e6, address, args };
    this.lastT = Math.max(this.lastT, e.t);
    this.events.write(formatCaptureEvent(e) + '\n');
  }

  /** Enregistre un message reçu (audio ou évènement) à l'instant `nowMs`. */
  handle(m: LinkMessage, nowMs: number): void {
    if (this.finished) return;
    if (m.address === '/projekt/audio') {
      this.writeAudio(m, nowMs);
      return;
    }
    if (m.address === '/projekt/transport') {
      const [playing, bpm, beats] = m.args;
      if (typeof bpm === 'number' && typeof beats === 'number' && typeof playing === 'number')
        this.transport = { playing: playing !== 0, bpm: bpm > 0 ? bpm : this.transport.bpm, beats, at: nowMs };
    }
    // Pas de blobs ni d'entiers hors plage dans events.jsonl (cf. CaptureEvent).
    const args = m.args.flatMap((a) => (typeof a === 'number' || typeof a === 'string' ? [a] : typeof a === 'bigint' ? [Number(a)] : []));
    this.writeEvent(this.clock(nowMs), m.address, args);
  }

  private writeAudio(m: LinkMessage, nowMs: number): void {
    const [pos, beats, rate, ch, pcm] = m.args;
    const samplePos = toNumber(pos);
    if (samplePos === null || typeof rate !== 'number' || typeof ch !== 'number' || !(pcm instanceof Uint8Array)) return;
    if (!(rate > 0) || !(ch >= 1) || !Number.isInteger(ch)) return;
    if (!this.haveAudio) {
      this.haveAudio = true;
      this.sampleRate = rate;
      this.channels = ch;
      this.startSample = samplePos;
      if (typeof beats === 'number') this.startBeats = beats;
      this.audioFile = null;
      const path = join(this.start.dir, 'audio.wav');
      this.audioQueue = this.audioQueue
        .then(async () => {
          this.audioFile = await open(path, 'w+');
          await this.audioFile.write(wavHeader(0, rate, ch), 0, WAV_HEADER_BYTES, 0);
        })
        .catch((e: Error) => void (this.audioFailed = e));
    }
    if (rate !== this.sampleRate || ch !== this.channels) return;
    const frameBytes = this.channels * 2;
    const frames = Math.floor(pcm.length / frameBytes);
    const offset = samplePos - this.startSample;
    if (frames === 0 || offset < 0) return;
    const bytes = Buffer.from(pcm.buffer, pcm.byteOffset, frames * frameBytes);
    const at = WAV_HEADER_BYTES + offset * frameBytes;
    this.dataEnd = Math.max(this.dataEnd, offset * frameBytes + bytes.length);
    this.lastBlockT = (offset + frames) / this.sampleRate;
    this.lastBlockMs = nowMs;
    // Copie : le tampon vient du réseau, l'écriture est différée.
    const copy = Buffer.from(bytes);
    this.audioQueue = this.audioQueue
      .then(async () => {
        if (this.audioFile && !this.audioFailed) await this.audioFile.write(copy, 0, copy.length, at);
      })
      .catch((e: Error) => void (this.audioFailed = e));
  }

  /** Termine : vide les écritures, corrige l'en-tête WAV, écrit capture.json. */
  finish(): Promise<CaptureFileMeta> {
    this.finished ??= this.doFinish();
    return this.finished;
  }

  private async doFinish(): Promise<CaptureFileMeta> {
    await this.audioQueue;
    const duration = Math.round(this.duration * 1000) / 1000;
    if (this.audioFile) {
      try {
        const header = wavHeader(this.dataEnd, this.sampleRate, this.channels);
        await this.audioFile.write(header, 0, WAV_HEADER_BYTES, 0);
        // Le dernier bloc écrit peut laisser le fichier plus court que prévu : jamais plus long non plus.
        await this.audioFile.truncate(WAV_HEADER_BYTES + this.dataEnd);
      } finally {
        await this.audioFile.close();
      }
    }
    await new Promise<void>((resolve) => this.events.end(resolve));
    const meta = this.meta(duration);
    await writeFile(join(this.start.dir, 'capture.json'), JSON.stringify(meta, null, 2));
    if (this.audioFailed) throw this.audioFailed;
    return meta;
  }
}

/** Nom de dossier de capture « 2026-11-26_14-30-05 » (heure locale, sans caractère interdit sous Windows). */
export function captureDirName(d: Date): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}_${p(d.getHours())}-${p(d.getMinutes())}-${p(d.getSeconds())}`;
}

export interface CaptureInfo {
  /** Nom du dossier. */
  id: string;
  /** Début (ISO 8601). */
  date: string;
  /** Durée en secondes. */
  duration: number;
  hasAudio: boolean;
  dir: string;
}

/** Durée d'un audio.wav d'après son en-tête, rabattue sur la taille réelle du fichier (0 si illisible). */
async function wavDuration(path: string): Promise<number> {
  let fh: FileHandle | null = null;
  try {
    fh = await open(path, 'r');
    const { size } = await fh.stat();
    const head = Buffer.alloc(Math.min(size, 65536));
    const { bytesRead } = await fh.read(head, 0, head.length, 0);
    return parseWav(head.subarray(0, bytesRead), size).duration;
  } catch {
    return 0;
  } finally {
    await fh?.close();
  }
}

/** Liste les captures d'un dossier, de la plus récente à la plus ancienne. Les dossiers illisibles sont ignorés. */
export async function listCaptures(root: string): Promise<CaptureInfo[]> {
  let names: string[];
  try {
    names = await readdir(root);
  } catch {
    return [];
  }
  const out: CaptureInfo[] = [];
  for (const id of names) {
    try {
      const raw = await readFile(join(root, id, 'capture.json'), 'utf8');
      const meta = parseCaptureMeta(raw) as Partial<CaptureFileMeta> | null;
      if (!meta) continue;
      // Capture interrompue (capture.json provisoire, durée à 0) : la durée vient de l'audio.
      const duration = meta.duration && meta.duration > 0 ? meta.duration : await wavDuration(join(root, id, 'audio.wav'));
      out.push({ id, date: meta.startedAt ?? '', duration, hasAudio: meta.hasAudio ?? false, dir: join(root, id) });
    } catch {
      /* pas une capture */
    }
  }
  return out.sort((a, b) => (a.id < b.id ? 1 : -1));
}

/** Supprime une capture par son nom de dossier (jamais un chemin : pas de séparateur ni de « .. »). */
export async function deleteCapture(root: string, id: string): Promise<boolean> {
  if (!id || id === '.' || id === '..' || /[\\/]/.test(id)) throw new Error('Identifiant de capture invalide');
  const dir = join(root, id);
  try {
    await readFile(join(dir, 'capture.json'));
  } catch {
    return false;
  }
  await rm(dir, { recursive: true, force: true });
  return true;
}
