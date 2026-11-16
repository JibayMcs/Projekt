import sharp from 'sharp';
import type { Box, Mask } from './bitmap.ts';
import type { Drawing } from './lineart.ts';

export interface Overlay {
  mask: Mask;
  color: [number, number, number];
  /** Opacité du remplissage (le contour est toujours opaque). */
  fill?: number;
  label?: string;
}

export interface ViewOptions {
  /** Zone affichée, en pixels du dessin. Par défaut : tout le dessin. */
  box?: Box;
  overlays?: Overlay[];
  /** Grille graduée en coordonnées normalisées (0..1 sur tout le dessin). */
  grid?: boolean;
  maxSide?: number;
  /** Fond : le dessin, ou seulement l'encre extraite. */
  base?: 'drawing' | 'ink';
  /** JPEG par défaut : bien plus léger pour un dessin aussi dense. */
  format?: 'jpeg' | 'png';
}

const GRID_STEPS = [0.005, 0.01, 0.02, 0.025, 0.05, 0.1];

function escapeXml(s: string): string {
  return s.replace(/[<>&"]/g, (c) => ({ '<': '&lt;', '>': '&gt;', '&': '&amp;', '"': '&quot;' })[c]!);
}

/**
 * Rend une vue PNG du dessin, avec masques colorés et grille de coordonnées.
 * Les coordonnées affichées sont celles qu'attendent les outils (x, y entre 0 et 1).
 */
export async function renderView(d: Drawing, opts: ViewOptions = {}): Promise<Buffer> {
  const b = opts.box ?? { x0: 0, y0: 0, x1: d.width, y1: d.height };
  const bw = b.x1 - b.x0, bh = b.y1 - b.y0;
  const scale = Math.min(1, (opts.maxSide ?? 1400) / Math.max(bw, bh));
  const ow = Math.max(1, Math.round(bw * scale)), oh = Math.max(1, Math.round(bh * scale));

  // Fond, recadré puis réduit.
  const src = new Uint8Array(bw * bh * 3);
  for (let y = 0; y < bh; y++) {
    if (opts.base === 'ink') {
      for (let x = 0; x < bw; x++) {
        const v = d.ink.data[(b.y0 + y) * d.width + b.x0 + x] ? 0 : 255;
        src.fill(v, (y * bw + x) * 3, (y * bw + x) * 3 + 3);
      }
    } else {
      src.set(d.rgb.subarray(((b.y0 + y) * d.width + b.x0) * 3, ((b.y0 + y) * d.width + b.x1) * 3), y * bw * 3);
    }
  }
  const base = await sharp(src, { raw: { width: bw, height: bh, channels: 3 } }).resize(ow, oh, { fit: 'fill' }).raw().toBuffer();

  // Masques : échantillonnage au plus proche, remplissage translucide + contour.
  const out = Buffer.from(base);
  const sx = (x: number) => Math.min(d.width - 1, b.x0 + Math.floor((x + 0.5) / scale));
  const sy = (y: number) => Math.min(d.height - 1, b.y0 + Math.floor((y + 0.5) / scale));
  const labels: string[] = [];
  for (const o of opts.overlays ?? []) {
    const fill = o.fill ?? 0.45;
    const inside = (x: number, y: number) => x >= 0 && y >= 0 && x < ow && y < oh && o.mask.data[sy(y) * d.width + sx(x)] === 1;
    let lx = 0, ly = 0, n = 0;
    for (let y = 0; y < oh; y++)
      for (let x = 0; x < ow; x++) {
        if (!inside(x, y)) continue;
        const edge = !inside(x - 1, y) || !inside(x + 1, y) || !inside(x, y - 1) || !inside(x, y + 1);
        const a = edge ? 1 : fill;
        const i = (y * ow + x) * 3;
        for (let c = 0; c < 3; c++) out[i + c] = Math.round(out[i + c]! * (1 - a) + o.color[c]! * a);
        lx += x; ly += y; n++;
      }
    if (o.label && n) {
      const [r, g, bl] = o.color;
      labels.push(
        `<text x="${lx / n}" y="${ly / n}" font-size="${Math.max(13, ow / 70)}" text-anchor="middle" dominant-baseline="middle" ` +
          `fill="rgb(${r},${g},${bl})" stroke="white" stroke-width="4" paint-order="stroke" font-family="sans-serif" font-weight="bold">${escapeXml(o.label)}</text>`,
      );
    }
  }

  const svg: string[] = [];
  if (opts.grid !== false) {
    // Pas de grille choisi pour avoir une dizaine de lignes dans la vue.
    const span = Math.max(bw / d.width, bh / d.height);
    const step = GRID_STEPS.find((s) => span / s <= 12) ?? 0.1;
    const decimals = step < 0.01 ? 3 : step < 0.1 ? 2 : 1;
    const font = Math.max(11, Math.min(ow, oh) / 60);
    for (let v = Math.ceil(b.x0 / d.width / step) * step; v <= b.x1 / d.width + 1e-9; v += step) {
      const x = (v * d.width - b.x0) * scale;
      svg.push(`<line x1="${x}" y1="0" x2="${x}" y2="${oh}" stroke="rgba(0,120,255,0.55)" stroke-width="1"/>`);
      svg.push(`<text x="${x + 2}" y="${font + 2}" font-size="${font}" fill="rgb(0,90,220)" stroke="white" stroke-width="3" paint-order="stroke" font-family="sans-serif">${v.toFixed(decimals)}</text>`);
    }
    for (let v = Math.ceil(b.y0 / d.height / step) * step; v <= b.y1 / d.height + 1e-9; v += step) {
      const y = (v * d.height - b.y0) * scale;
      svg.push(`<line x1="0" y1="${y}" x2="${ow}" y2="${y}" stroke="rgba(0,120,255,0.55)" stroke-width="1"/>`);
      svg.push(`<text x="3" y="${y - 3}" font-size="${font}" fill="rgb(0,90,220)" stroke="white" stroke-width="3" paint-order="stroke" font-family="sans-serif">${v.toFixed(decimals)}</text>`);
    }
  }
  svg.push(...labels);

  let img = sharp(out, { raw: { width: ow, height: oh, channels: 3 } });
  if (svg.length) {
    const layer = `<svg xmlns="http://www.w3.org/2000/svg" width="${ow}" height="${oh}">${svg.join('')}</svg>`;
    img = img.composite([{ input: Buffer.from(layer), top: 0, left: 0 }]);
  }
  return opts.format === 'png' ? img.png().toBuffer() : img.jpeg({ quality: 85 }).toBuffer();
}

/** Palette distincte et lisible pour colorer des zones numérotées. */
export function distinctColor(i: number): [number, number, number] {
  const h = (i * 137.508) % 360;
  const s = 0.75, l = 0.5;
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    return Math.round(255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return [f(0), f(8), f(4)];
}
