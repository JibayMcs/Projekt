/**
 * Lecture d'audio.wav et analyse hors ligne pour l'export du clip : une image audio (AudioFrame)
 * par image vidéo, calculée comme le fait AudioAnalyzer en direct (mêmes bandes, même normalisation
 * adaptative, même détection d'attaque), mais sur le fichier et à l'instant exact de chaque image.
 */
import { SILENCE, type AudioFrame } from '@projekt/core';

export interface WavInfo {
  sampleRate: number;
  channels: number;
  bitsPerSample: number;
  /** Position des données PCM dans le fichier. */
  dataOffset: number;
  /** Taille des données PCM (bornée à la taille réelle du fichier). */
  dataBytes: number;
  /** Durée en secondes. */
  duration: number;
}

/**
 * Lit l'en-tête d'un WAV PCM (chunks parcourus, pas de taille supposée). Lève une erreur lisible sinon.
 * `fileSize` : taille réelle du fichier, si `buf` n'en contient que le début. Une taille de données
 * déclarée à 0 (ou plus grande que le fichier, cas d'une capture interrompue) se rabat sur la taille réelle.
 */
export function parseWav(buf: Uint8Array, fileSize = buf.length): WavInfo {
  const view = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  const tag = (at: number) => String.fromCharCode(buf[at]!, buf[at + 1]!, buf[at + 2]!, buf[at + 3]!);
  if (buf.length < 12 || tag(0) !== 'RIFF' || tag(8) !== 'WAVE') throw new Error('audio.wav : pas un fichier WAV');
  let fmt: { channels: number; sampleRate: number; bits: number; format: number } | null = null;
  let at = 12;
  while (at + 8 <= buf.length) {
    const id = tag(at);
    const size = view.getUint32(at + 4, true);
    const body = at + 8;
    if (id === 'fmt ' && body + 16 <= buf.length) {
      fmt = {
        format: view.getUint16(body, true),
        channels: view.getUint16(body + 2, true),
        sampleRate: view.getUint32(body + 4, true),
        bits: view.getUint16(body + 14, true),
      };
    } else if (id === 'data') {
      if (!fmt) throw new Error('audio.wav : chunk fmt manquant');
      if (fmt.format !== 1 || fmt.bits !== 16) throw new Error('audio.wav : seul le PCM 16 bits est pris en charge');
      if (!(fmt.channels >= 1) || !(fmt.sampleRate > 0)) throw new Error('audio.wav : en-tête invalide');
      const frameBytes = fmt.channels * 2;
      const remaining = Math.max(0, fileSize - body);
      const declared = size === 0 || size > remaining ? remaining : size;
      const dataBytes = declared - (declared % frameBytes);
      return {
        sampleRate: fmt.sampleRate,
        channels: fmt.channels,
        bitsPerSample: 16,
        dataOffset: body,
        dataBytes,
        duration: dataBytes / frameBytes / fmt.sampleRate,
      };
    }
    at = body + size + (size % 2);
  }
  throw new Error('audio.wav : chunk data manquant');
}

const BANDS = {
  bass: [20, 160],
  mid: [160, 2000],
  high: [2000, 12000],
} as const;
const FFT_SIZE = 2048;
/** Mêmes réglages qu'AudioAnalyzer (AnalyserNode : lissage 0.5, fenêtre de Blackman). */
const SMOOTHING = 0.5;
const PEAK_DECAY = 0.995;
const ONSET_THRESHOLD = 1.6;

/** FFT complexe en place (radix 2), `re` et `im` de taille puissance de 2. */
function fft(re: Float64Array, im: Float64Array): void {
  const n = re.length;
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    for (; j & bit; bit >>= 1) j ^= bit;
    j ^= bit;
    if (i < j) {
      [re[i], re[j]] = [re[j]!, re[i]!];
      [im[i], im[j]] = [im[j]!, im[i]!];
    }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const ang = (-2 * Math.PI) / len;
    const wr = Math.cos(ang), wi = Math.sin(ang);
    for (let i = 0; i < n; i += len) {
      let cr = 1, ci = 0;
      for (let k = 0; k < len / 2; k++) {
        const a = i + k, b = a + len / 2;
        const tr = re[b]! * cr - im[b]! * ci;
        const ti = re[b]! * ci + im[b]! * cr;
        re[b] = re[a]! - tr;
        im[b] = im[a]! - ti;
        re[a] = re[a]! + tr;
        im[a] = im[a]! + ti;
        const ncr = cr * wr - ci * wi;
        ci = cr * wi + ci * wr;
        cr = ncr;
      }
    }
  }
}

/**
 * Une image audio par image vidéo : l'image i analyse les FFT_SIZE échantillons (mono) qui finissent
 * à t = i / fps. `pcm` : int16 entrelacé, comme dans audio.wav.
 */
export function analyzeAudio(pcm: Int16Array, channels: number, sampleRate: number, fps: number, frames: number): AudioFrame[] {
  const out: AudioFrame[] = [];
  const total = Math.floor(pcm.length / channels);
  if (total === 0) return Array.from({ length: frames }, () => SILENCE);
  const bins = FFT_SIZE / 2;
  const window = new Float64Array(FFT_SIZE);
  for (let i = 0; i < FFT_SIZE; i++) {
    const x = i / FFT_SIZE;
    window[i] = 0.42 - 0.5 * Math.cos(2 * Math.PI * x) + 0.08 * Math.cos(4 * Math.PI * x);
  }
  const re = new Float64Array(FFT_SIZE), im = new Float64Array(FFT_SIZE);
  const smooth = new Float64Array(bins), prev = new Float64Array(bins);
  const peaks = { bass: 1e-3, mid: 1e-3, high: 1e-3, energy: 1e-3, flux: 1e-3 };
  let onset = 0;
  let fluxAvg = 0;
  const binHz = sampleRate / FFT_SIZE;
  const band = ([lo, hi]: readonly [number, number]) => {
    const i0 = Math.max(1, Math.floor(lo / binHz));
    const i1 = Math.min(bins - 1, Math.ceil(hi / binHz));
    let sum = 0;
    for (let i = i0; i <= i1; i++) sum += smooth[i]!;
    return sum / (i1 - i0 + 1);
  };

  for (let f = 0; f < frames; f++) {
    const end = Math.round((f / fps) * sampleRate);
    const start = end - FFT_SIZE;
    for (let i = 0; i < FFT_SIZE; i++) {
      const s = start + i;
      let v = 0;
      if (s >= 0 && s < total) {
        for (let c = 0; c < channels; c++) v += pcm[s * channels + c]!;
        v /= channels * 32768;
      }
      re[i] = v * window[i]!;
      im[i] = 0;
    }
    fft(re, im);
    let energy = 0, flux = 0;
    for (let i = 0; i < bins; i++) {
      const mag = Math.hypot(re[i]!, im[i]!) / FFT_SIZE;
      const m = (smooth[i] = SMOOTHING * smooth[i]! + (1 - SMOOTHING) * mag);
      energy += m;
      flux += Math.max(0, m - prev[i]!);
      prev[i] = m;
    }
    const raw = { bass: band(BANDS.bass), mid: band(BANDS.mid), high: band(BANDS.high), energy, flux };
    const norm = {} as Record<keyof typeof raw, number>;
    for (const k of Object.keys(raw) as (keyof typeof raw)[]) {
      peaks[k] = Math.max(raw[k], peaks[k] * PEAK_DECAY, 1e-6);
      norm[k] = Math.min(1, raw[k] / peaks[k]);
    }
    fluxAvg = fluxAvg * 0.95 + raw.flux * 0.05;
    onset = raw.flux > fluxAvg * ONSET_THRESHOLD && norm.flux > 0.3 ? 1 : onset * 0.85;
    out.push({ bass: norm.bass, mid: norm.mid, high: norm.high, energy: norm.energy, onset });
  }
  return out;
}
