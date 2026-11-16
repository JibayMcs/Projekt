/**
 * Masques binaires et opérations morphologiques sur tableaux typés.
 * Un masque vaut 1 sur les pixels sélectionnés, 0 ailleurs.
 */

export interface Mask {
  width: number;
  height: number;
  data: Uint8Array;
}

export interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export function createMask(width: number, height: number): Mask {
  return { width, height, data: new Uint8Array(width * height) };
}

export function cloneMask(m: Mask): Mask {
  return { width: m.width, height: m.height, data: m.data.slice() };
}

export function countMask(m: Mask): number {
  let n = 0;
  for (let i = 0; i < m.data.length; i++) n += m.data[i]!;
  return n;
}

export function boundingBox(m: Mask): Box | null {
  const { width: w, height: h, data } = m;
  let x0 = w, y0 = h, x1 = -1, y1 = -1;
  for (let y = 0; y < h; y++) {
    const row = y * w;
    for (let x = 0; x < w; x++) {
      if (!data[row + x]) continue;
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (y < y0) y0 = y;
      if (y > y1) y1 = y;
    }
  }
  return x1 < 0 ? null : { x0, y0, x1: x1 + 1, y1: y1 + 1 };
}

/** Table de sommes cumulées (w+1)x(h+1) pour compter les pixels d'une fenêtre en O(1). */
export function integral(m: Mask | { width: number; height: number; data: ArrayLike<number> }): Float64Array {
  const { width: w, height: h, data } = m;
  const s = new Float64Array((w + 1) * (h + 1));
  for (let y = 0; y < h; y++) {
    let row = 0;
    for (let x = 0; x < w; x++) {
      row += data[y * w + x]!;
      s[(y + 1) * (w + 1) + x + 1] = s[y * (w + 1) + x + 1]! + row;
    }
  }
  return s;
}

function windowSum(s: Float64Array, w: number, h: number, x: number, y: number, r: number): [number, number] {
  const xa = Math.max(0, x - r), ya = Math.max(0, y - r);
  const xb = Math.min(w, x + r + 1), yb = Math.min(h, y + r + 1);
  const W = w + 1;
  const sum = s[yb * W + xb]! - s[ya * W + xb]! - s[yb * W + xa]! + s[ya * W + xa]!;
  return [sum, (xb - xa) * (yb - ya)];
}

/** Dilatation par un carré de rayon r. */
export function dilate(m: Mask, r: number): Mask {
  if (r <= 0) return cloneMask(m);
  const s = integral(m);
  const out = createMask(m.width, m.height);
  for (let y = 0; y < m.height; y++)
    for (let x = 0; x < m.width; x++) out.data[y * m.width + x] = windowSum(s, m.width, m.height, x, y, r)[0] > 0 ? 1 : 0;
  return out;
}

/** Érosion par un carré de rayon r. */
export function erode(m: Mask, r: number): Mask {
  return invert(dilate(invert(m), r));
}

export function close(m: Mask, r: number): Mask {
  return erode(dilate(m, r), r);
}

export function open(m: Mask, r: number): Mask {
  return dilate(erode(m, r), r);
}

/** Moyenne locale (fenêtre carrée de rayon r) d'un masque, entre 0 et 1. */
export function density(m: Mask, r: number): Float32Array {
  const s = integral(m);
  const out = new Float32Array(m.width * m.height);
  for (let y = 0; y < m.height; y++)
    for (let x = 0; x < m.width; x++) {
      const [sum, n] = windowSum(s, m.width, m.height, x, y, r);
      out[y * m.width + x] = sum / n;
    }
  return out;
}

export function invert(m: Mask): Mask {
  const out = createMask(m.width, m.height);
  for (let i = 0; i < m.data.length; i++) out.data[i] = m.data[i] ? 0 : 1;
  return out;
}

export function union(a: Mask, b: Mask): Mask {
  const out = createMask(a.width, a.height);
  for (let i = 0; i < a.data.length; i++) out.data[i] = a.data[i]! | b.data[i]!;
  return out;
}

export function intersect(a: Mask, b: Mask): Mask {
  const out = createMask(a.width, a.height);
  for (let i = 0; i < a.data.length; i++) out.data[i] = a.data[i]! & b.data[i]!;
  return out;
}

export function subtract(a: Mask, b: Mask): Mask {
  const out = createMask(a.width, a.height);
  for (let i = 0; i < a.data.length; i++) out.data[i] = a.data[i]! & (b.data[i]! ^ 1);
  return out;
}

/** Remplissage par diffusion (4-connexité) depuis un point, dans les pixels à 1 de `allowed`. */
export function floodFill(allowed: Mask, x: number, y: number): Mask {
  const { width: w, height: h } = allowed;
  const out = createMask(w, h);
  const start = y * w + x;
  if (x < 0 || y < 0 || x >= w || y >= h || !allowed.data[start]) return out;
  const stack = new Int32Array(w * h);
  let top = 0;
  stack[top++] = start;
  out.data[start] = 1;
  while (top > 0) {
    const i = stack[--top]!;
    const px = i % w;
    const neighbors = [px > 0 ? i - 1 : -1, px < w - 1 ? i + 1 : -1, i - w, i + w];
    for (const n of neighbors) {
      if (n < 0 || n >= w * h || out.data[n] || !allowed.data[n]) continue;
      out.data[n] = 1;
      stack[top++] = n;
    }
  }
  return out;
}

/** Bouche les trous : tout ce qui n'est pas atteignable depuis le bord sans traverser le masque. */
export function fillHoles(m: Mask, maxHoleArea = Infinity): Mask {
  const { width: w, height: h } = m;
  const bg = invert(m);
  const labels = labelComponents(bg);
  const touchesBorder = new Uint8Array(labels.count + 1);
  for (let x = 0; x < w; x++) {
    touchesBorder[labels.labels[x]!] = 1;
    touchesBorder[labels.labels[(h - 1) * w + x]!] = 1;
  }
  for (let y = 0; y < h; y++) {
    touchesBorder[labels.labels[y * w]!] = 1;
    touchesBorder[labels.labels[y * w + w - 1]!] = 1;
  }
  const out = cloneMask(m);
  for (let i = 0; i < out.data.length; i++) {
    const l = labels.labels[i]!;
    if (l && !touchesBorder[l] && labels.stats[l]!.area <= maxHoleArea) out.data[i] = 1;
  }
  return out;
}

export interface ComponentStats {
  label: number;
  area: number;
  box: Box;
  cx: number;
  cy: number;
}

export interface Labels {
  width: number;
  height: number;
  labels: Int32Array;
  count: number;
  /** Indexé par label (l'entrée 0 est vide). */
  stats: ComponentStats[];
}

/** Étiquetage des composantes connexes (4-connexité) des pixels à 1. */
export function labelComponents(m: Mask): Labels {
  const { width: w, height: h, data } = m;
  const labels = new Int32Array(w * h);
  const stats: ComponentStats[] = [{ label: 0, area: 0, box: { x0: 0, y0: 0, x1: 0, y1: 0 }, cx: 0, cy: 0 }];
  const stack = new Int32Array(w * h);
  let count = 0;
  for (let start = 0; start < w * h; start++) {
    if (!data[start] || labels[start]) continue;
    const label = ++count;
    let top = 0, area = 0, sx = 0, sy = 0;
    let x0 = w, y0 = h, x1 = 0, y1 = 0;
    stack[top++] = start;
    labels[start] = label;
    while (top > 0) {
      const i = stack[--top]!;
      const x = i % w, y = (i - x) / w;
      area++; sx += x; sy += y;
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (y < y0) y0 = y;
      if (y > y1) y1 = y;
      if (x > 0 && data[i - 1] && !labels[i - 1]) { labels[i - 1] = label; stack[top++] = i - 1; }
      if (x < w - 1 && data[i + 1] && !labels[i + 1]) { labels[i + 1] = label; stack[top++] = i + 1; }
      if (y > 0 && data[i - w] && !labels[i - w]) { labels[i - w] = label; stack[top++] = i - w; }
      if (y < h - 1 && data[i + w] && !labels[i + w]) { labels[i + w] = label; stack[top++] = i + w; }
    }
    stats.push({ label, area, box: { x0, y0, x1: x1 + 1, y1: y1 + 1 }, cx: sx / area, cy: sy / area });
  }
  return { width: w, height: h, labels, count, stats };
}

export function componentMask(labels: Labels, ids: Iterable<number>): Mask {
  const keep = new Uint8Array(labels.count + 1);
  for (const id of ids) keep[id] = 1;
  const out = createMask(labels.width, labels.height);
  for (let i = 0; i < out.data.length; i++) out.data[i] = keep[labels.labels[i]!]!;
  return out;
}

/** Rasterise un polygone (coordonnées pixels) par la règle pair-impair. */
export function polygonMask(width: number, height: number, points: [number, number][]): Mask {
  const out = createMask(width, height);
  const n = points.length;
  for (let y = 0; y < height; y++) {
    const cy = y + 0.5;
    const xs: number[] = [];
    for (let i = 0; i < n; i++) {
      const [ax, ay] = points[i]!;
      const [bx, by] = points[(i + 1) % n]!;
      if ((ay <= cy && by > cy) || (by <= cy && ay > cy)) xs.push(ax + ((cy - ay) / (by - ay)) * (bx - ax));
    }
    xs.sort((a, b) => a - b);
    for (let k = 0; k + 1 < xs.length; k += 2) {
      const from = Math.max(0, Math.ceil(xs[k]! - 0.5));
      const to = Math.min(width - 1, Math.floor(xs[k + 1]! - 0.5));
      out.data.fill(1, y * width + from, y * width + to + 1);
    }
  }
  return out;
}

export function boxMask(width: number, height: number, b: Box): Mask {
  const out = createMask(width, height);
  for (let y = Math.max(0, b.y0); y < Math.min(height, b.y1); y++)
    out.data.fill(1, y * width + Math.max(0, b.x0), y * width + Math.min(width, b.x1));
  return out;
}

export function expandBox(b: Box, margin: number, width: number, height: number): Box {
  return {
    x0: Math.max(0, Math.floor(b.x0 - margin)),
    y0: Math.max(0, Math.floor(b.y0 - margin)),
    x1: Math.min(width, Math.ceil(b.x1 + margin)),
    y1: Math.min(height, Math.ceil(b.y1 + margin)),
  };
}

/** Extrait la portion `b` d'un masque (ou de tout tableau de même géométrie). */
export function crop(m: Mask, b: Box): Mask {
  const w = b.x1 - b.x0, h = b.y1 - b.y0;
  const out = createMask(w, h);
  for (let y = 0; y < h; y++) out.data.set(m.data.subarray((b.y0 + y) * m.width + b.x0, (b.y0 + y) * m.width + b.x1), y * w);
  return out;
}

/** Recopie `part` (issu de `crop(…, b)`) dans un masque pleine taille. */
export function paste(width: number, height: number, part: Mask, b: Box): Mask {
  const out = createMask(width, height);
  for (let y = 0; y < part.height; y++)
    out.data.set(part.data.subarray(y * part.width, (y + 1) * part.width), (b.y0 + y) * width + b.x0);
  return out;
}
