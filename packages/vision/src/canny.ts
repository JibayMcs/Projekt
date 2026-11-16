import { createMask, type Mask } from './bitmap.ts';

export interface CannyOptions {
  /** Écart-type du flou gaussien préalable (px). */
  sigma?: number;
  /** Seuil haut, en quantile des gradients non nuls (0..1). */
  highQuantile?: number;
  /** Seuil bas, en part du seuil haut. */
  lowRatio?: number;
}

function gaussianBlur(src: Uint8Array, w: number, h: number, sigma: number): Float32Array {
  const r = Math.max(1, Math.ceil(sigma * 2.5));
  const k = new Float32Array(2 * r + 1);
  let sum = 0;
  for (let i = -r; i <= r; i++) sum += k[i + r] = Math.exp(-(i * i) / (2 * sigma * sigma));
  for (let i = 0; i < k.length; i++) k[i]! /= sum;

  const tmp = new Float32Array(w * h);
  const out = new Float32Array(w * h);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      let v = 0;
      for (let i = -r; i <= r; i++) v += src[y * w + Math.min(w - 1, Math.max(0, x + i))]! * k[i + r]!;
      tmp[y * w + x] = v;
    }
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      let v = 0;
      for (let i = -r; i <= r; i++) v += tmp[Math.min(h - 1, Math.max(0, y + i)) * w + x]! * k[i + r]!;
      out[y * w + x] = v;
    }
  return out;
}

/**
 * Détecteur de contours de Canny : flou, gradient de Sobel, amincissement
 * (suppression des non-maxima) puis seuillage par hystérésis.
 * Utile quand le trait n'est pas net : photo du print, lavis, papier coloré.
 */
export function canny(gray: Uint8Array, width: number, height: number, opts: CannyOptions = {}): Mask {
  const w = width, h = height;
  const g = gaussianBlur(gray, w, h, opts.sigma ?? 1.4);
  const mag = new Float32Array(w * h);
  const dir = new Uint8Array(w * h);
  for (let y = 1; y < h - 1; y++)
    for (let x = 1; x < w - 1; x++) {
      const i = y * w + x;
      const gx = -g[i - w - 1]! - 2 * g[i - 1]! - g[i + w - 1]! + g[i - w + 1]! + 2 * g[i + 1]! + g[i + w + 1]!;
      const gy = -g[i - w - 1]! - 2 * g[i - w]! - g[i - w + 1]! + g[i + w - 1]! + 2 * g[i + w]! + g[i + w + 1]!;
      mag[i] = Math.hypot(gx, gy);
      // Direction du gradient ramenée à 0°, 45°, 90° ou 135°.
      const a = ((Math.atan2(gy, gx) * 180) / Math.PI + 180) % 180;
      dir[i] = a < 22.5 || a >= 157.5 ? 0 : a < 67.5 ? 1 : a < 112.5 ? 2 : 3;
    }

  const thin = new Float32Array(w * h);
  const offsets = [[1, 0], [1, 1], [0, 1], [-1, 1]] as const;
  for (let y = 1; y < h - 1; y++)
    for (let x = 1; x < w - 1; x++) {
      const i = y * w + x;
      const m = mag[i]!;
      if (!m) continue;
      const [dx, dy] = offsets[dir[i]!]!;
      if (m >= mag[i + dy * w + dx]! && m >= mag[i - dy * w - dx]!) thin[i] = m;
    }

  // Seuils automatiques à partir de la distribution des gradients.
  const values: number[] = [];
  for (let i = 0; i < thin.length; i += 7) if (thin[i]! > 0) values.push(thin[i]!);
  values.sort((a, b) => a - b);
  const high = values[Math.floor(values.length * (opts.highQuantile ?? 0.8))] ?? 1;
  const low = high * (opts.lowRatio ?? 0.4);

  const out = createMask(w, h);
  const stack = new Int32Array(w * h);
  let top = 0;
  for (let i = 0; i < thin.length; i++)
    if (thin[i]! >= high && !out.data[i]) {
      out.data[i] = 1;
      stack[top++] = i;
      while (top > 0) {
        const j = stack[--top]!;
        const x = j % w;
        for (let dy = -1; dy <= 1; dy++)
          for (let dx = -1; dx <= 1; dx++) {
            if ((x === 0 && dx < 0) || (x === w - 1 && dx > 0)) continue;
            const n = j + dy * w + dx;
            if (n < 0 || n >= w * h || out.data[n] || thin[n]! < low) continue;
            out.data[n] = 1;
            stack[top++] = n;
          }
      }
    }
  return out;
}
