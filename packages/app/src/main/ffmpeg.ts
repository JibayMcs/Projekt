/**
 * ffmpeg pour l'export du clip : choix du binaire, de l'encodeur et construction de la ligne de commande.
 * Sans Electron : testable sous node.
 */
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { delimiter, join } from 'node:path';

export type VideoEncoder = 'h264_nvenc' | 'libx264';

export interface FfmpegBinary {
  path: string;
  /** D'où vient le binaire, pour les messages. */
  source: 'PROJEKT_FFMPEG' | 'embarqué' | 'PATH';
}

const exeName = (platform: NodeJS.Platform) => (platform === 'win32' ? 'ffmpeg.exe' : 'ffmpeg');

/** Cherche un exécutable dans le PATH (avec PATHEXT sous Windows). */
export function findInPath(name: string, env: NodeJS.ProcessEnv = process.env, platform: NodeJS.Platform = process.platform): string | null {
  const dirs = (env.PATH ?? env.Path ?? '').split(platform === 'win32' ? ';' : delimiter).filter(Boolean);
  for (const dir of dirs) {
    const p = join(dir, name);
    if (existsSync(p)) return p;
  }
  return null;
}

/**
 * Binaire ffmpeg, dans l'ordre : variable PROJEKT_FFMPEG, binaire embarqué (le premier de
 * `embedded` qui existe), ffmpeg du PATH. Lève une erreur lisible si aucun n'est trouvé.
 */
export function resolveFfmpeg(embedded: string[], env: NodeJS.ProcessEnv = process.env, platform: NodeJS.Platform = process.platform): FfmpegBinary {
  const forced = env.PROJEKT_FFMPEG?.trim();
  if (forced) {
    if (!existsSync(forced)) throw new Error(`PROJEKT_FFMPEG désigne un fichier introuvable : ${forced}`);
    return { path: forced, source: 'PROJEKT_FFMPEG' };
  }
  const bundled = embedded.find((p) => existsSync(p));
  if (bundled) return { path: bundled, source: 'embarqué' };
  const inPath = findInPath(exeName(platform), env, platform);
  if (inPath) return { path: inPath, source: 'PATH' };
  throw new Error('ffmpeg introuvable : ni PROJEKT_FFMPEG, ni binaire embarqué, ni ffmpeg dans le PATH');
}

/** Emplacements du binaire embarqué : dans le paquet (resources/ffmpeg), puis le cache de développement. */
export function embeddedCandidates(opts: { resourcesPath?: string; appPath: string; platform?: NodeJS.Platform; arch?: string }): string[] {
  const platform = opts.platform ?? process.platform;
  const exe = exeName(platform);
  const out: string[] = [];
  if (opts.resourcesPath) out.push(join(opts.resourcesPath, 'ffmpeg', exe));
  // npm run dev / e2e : packages/app/vendor/ffmpeg/<plateforme>-<arch> (scripts/fetch-ffmpeg.sh).
  out.push(join(opts.appPath, 'vendor', 'ffmpeg', `${platform}-${opts.arch ?? process.arch}`, exe));
  return out;
}

/** Lance un ffmpeg court et renvoie son code de sortie (null si délai dépassé ou lancement impossible). */
function run(bin: string, args: string[], timeoutMs: number): Promise<number | null> {
  return new Promise((resolve) => {
    let done = false;
    const finish = (code: number | null) => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      resolve(code);
    };
    const p = spawn(bin, args, { stdio: 'ignore', windowsHide: true });
    const timer = setTimeout(() => {
      p.kill('SIGKILL');
      finish(null);
    }, timeoutMs);
    p.on('error', () => finish(null));
    p.on('close', (code) => finish(code));
  });
}

const nvencCache = new Map<string, Promise<boolean>>();

/** Test rapide : ffmpeg encode-t-il une image en h264_nvenc (carte et pilote NVIDIA présents) ? Mis en cache. */
export function nvencAvailable(bin: string): Promise<boolean> {
  let p = nvencCache.get(bin);
  if (!p) {
    p = run(bin, ['-hide_banner', '-loglevel', 'error', '-f', 'lavfi', '-i', 'color=c=black:s=256x256:d=0.1', '-frames:v', '1', '-c:v', 'h264_nvenc', '-f', 'null', '-'], 15000).then(
      (code) => code === 0,
    );
    nvencCache.set(bin, p);
  }
  return p;
}

/** Encodeur : PROJEKT_EXPORT_ENCODER s'il est donné, sinon NVENC si le test passe, sinon libx264. */
export async function chooseEncoder(bin: string, env: NodeJS.ProcessEnv = process.env): Promise<VideoEncoder> {
  const forced = env.PROJEKT_EXPORT_ENCODER?.trim();
  if (forced === 'libx264' || forced === 'h264_nvenc') return forced;
  return (await nvencAvailable(bin)) ? 'h264_nvenc' : 'libx264';
}

export interface FfmpegArgsOptions {
  width: number;
  height: number;
  fps: number;
  encoder: VideoEncoder;
  /** audio.wav ; absent : clip sans son. */
  audio?: string;
  output: string;
  /** true si les lignes arrivent de bas en haut (ordre d'OpenGL) : ffmpeg les retourne. */
  bottomUp: boolean;
}

/**
 * Ligne de commande : images RGBA brutes sur l'entrée standard, audio.wav en seconde entrée,
 * H.264 yuv420p (BT.709), AAC 320 kb/s, +faststart. La sortie est en MP4 quel que soit son nom
 * (fichier temporaire « .part »).
 */
export function ffmpegArgs(o: FfmpegArgsOptions): string[] {
  const video =
    o.encoder === 'h264_nvenc'
      ? ['-c:v', 'h264_nvenc', '-preset', 'p5', '-tune', 'hq', '-rc', 'vbr', '-cq', '18', '-b:v', '0', '-profile:v', 'high']
      : ['-c:v', 'libx264', '-preset', 'medium', '-crf', '16', '-profile:v', 'high'];
  const filters = [...(o.bottomUp ? ['vflip'] : []), 'scale=out_color_matrix=bt709:out_range=tv', 'format=yuv420p'];
  return [
    '-hide_banner',
    '-loglevel', 'error',
    '-nostdin',
    '-y',
    '-f', 'rawvideo',
    '-pix_fmt', 'rgba',
    '-s', `${o.width}x${o.height}`,
    '-framerate', String(o.fps),
    '-i', 'pipe:0',
    ...(o.audio ? ['-i', o.audio] : []),
    '-map', '0:v:0',
    ...(o.audio ? ['-map', '1:a:0'] : []),
    '-vf', filters.join(','),
    ...video,
    '-pix_fmt', 'yuv420p',
    '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-color_range', 'tv',
    '-r', String(o.fps),
    ...(o.audio ? ['-c:a', 'aac', '-b:a', '320k'] : []),
    '-movflags', '+faststart',
    '-f', 'mp4',
    o.output,
  ];
}

/** Morceau de nom de fichier sûr partout (Windows compris) : lettres, chiffres, tirets. */
export function safeFilePart(s: string, fallback = 'clip'): string {
  const out = s
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[^A-Za-z0-9_-]+/g, '-')
    .replace(/-+/g, '-')
    .replace(/^-|-$/g, '')
    .slice(0, 60);
  return out || fallback;
}

/** Nom du clip : Projekt-<scène>-<date>.mp4 (date de la capture, « 2026-11-26_14-30-05 »). */
export function exportFileName(scene: string, date: string): string {
  return `Projekt-${safeFilePart(scene, 'scene')}-${safeFilePart(date, 'capture')}.mp4`;
}

/** Taille d'export valide pour yuv420p : entiers pairs, entre 16 et 8192. */
export function exportSize(width: number, height: number): { width: number; height: number } {
  const even = (v: number) => Math.min(8192, Math.max(16, Math.round(v / 2) * 2));
  return { width: even(width), height: even(height) };
}

/** Lit « 1920x1080@30 » (ou « 1920x1080 », 60 i/s par défaut) ; null si vide ou mal formé. */
export function parseExportSpec(spec: string | undefined): { width: number; height: number; fps: number } | null {
  const m = spec?.trim().match(/^(\d+)x(\d+)(?:@(\d+))?$/);
  if (!m) return null;
  return { width: Number(m[1]), height: Number(m[2]), fps: m[3] ? Number(m[3]) : 60 };
}
