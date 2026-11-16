import {
  boundingBox,
  boxMask,
  close,
  componentMask,
  countMask,
  dilate,
  erode,
  expandBox,
  fillHoles,
  intersect,
  open,
  polygonMask,
  subtract,
  union,
  type Box,
  type Mask,
} from './bitmap.ts';
import { closedAreas, loadDrawing, type ClosedAreas, type Drawing } from './lineart.ts';
import { SamSegmenter } from './sam.ts';
import { snapToLines, type SnapOptions } from './snap.ts';

/** Coordonnées normalisées : (0,0) en haut à gauche du dessin, (1,1) en bas à droite. */
export type NPoint = [number, number];
export interface NBox {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export interface Candidate {
  id: string;
  mask: Mask;
  /** Comment le masque a été obtenu, pour le rapport. */
  source: string;
  area: number;
  box: Box | null;
  score?: number;
}

export interface AreaInfo {
  id: string;
  label: number;
  /** Part de l'image, en %. */
  areaPct: number;
  box: NBox;
  center: NPoint;
}

export type EditOp = 'grow' | 'shrink' | 'smooth' | 'fill_holes' | 'union' | 'subtract' | 'intersect';

const MAX_CANDIDATES = 40;

/**
 * État de travail du masquage pour un dessin : image, encre, zones fermées
 * et masques candidats en attente d'être affectés à une région.
 */
export class VisionSession {
  drawing: Drawing | null = null;
  private areasCache = new Map<number, ClosedAreas>();
  private lastAreas = new Map<string, { gap: number; label: number }>();
  readonly candidates = new Map<string, Candidate>();
  private seq = 0;
  readonly sam = new SamSegmenter();

  async open(path: string): Promise<Drawing> {
    if (this.drawing?.path !== path) {
      this.drawing = await loadDrawing(path);
      this.areasCache.clear();
      this.lastAreas.clear();
      this.candidates.clear();
    }
    return this.drawing;
  }

  require(): Drawing {
    if (!this.drawing) throw new Error('Aucun dessin chargé : utilise import_drawing');
    return this.drawing;
  }

  areas(gap = 1): ClosedAreas {
    let a = this.areasCache.get(gap);
    if (!a) {
      a = closedAreas(this.require().ink, gap);
      this.areasCache.set(gap, a);
    }
    return a;
  }

  toPx(p: NPoint): { x: number; y: number } {
    const d = this.require();
    return {
      x: Math.min(d.width - 1, Math.max(0, Math.round(p[0] * d.width))),
      y: Math.min(d.height - 1, Math.max(0, Math.round(p[1] * d.height))),
    };
  }

  toPxBox(b: NBox): Box {
    const d = this.require();
    const x0 = Math.min(b.x0, b.x1), x1 = Math.max(b.x0, b.x1);
    const y0 = Math.min(b.y0, b.y1), y1 = Math.max(b.y0, b.y1);
    return {
      x0: Math.max(0, Math.floor(x0 * d.width)),
      y0: Math.max(0, Math.floor(y0 * d.height)),
      x1: Math.min(d.width, Math.ceil(x1 * d.width)),
      y1: Math.min(d.height, Math.ceil(y1 * d.height)),
    };
  }

  toNBox(b: Box): NBox {
    const d = this.require();
    const r = (v: number) => Math.round(v * 1000) / 1000;
    return { x0: r(b.x0 / d.width), y0: r(b.y0 / d.height), x1: r(b.x1 / d.width), y1: r(b.y1 / d.height) };
  }

  addCandidate(mask: Mask, source: string, score?: number): Candidate {
    const id = `c${++this.seq}`;
    const c: Candidate = { id, mask, source, area: countMask(mask), box: boundingBox(mask), score };
    this.candidates.set(id, c);
    if (this.candidates.size > MAX_CANDIDATES) this.candidates.delete(this.candidates.keys().next().value!);
    return c;
  }

  candidate(id: string): Candidate {
    const c = this.candidates.get(id);
    if (!c) throw new Error(`Candidat inconnu : "${id}" (les plus anciens sont oubliés au-delà de ${MAX_CANDIDATES})`);
    return c;
  }

  snap(rough: Mask, gap = 1, opts?: SnapOptions): Mask {
    const a = this.areas(gap);
    return snapToLines(rough, a.labels, a.blocked, opts);
  }

  /** Liste les zones fermées (ce qu'un pot de peinture remplirait), les plus grandes d'abord. */
  findAreas(opts: { box?: NBox; minAreaPct?: number; gap?: number; limit?: number } = {}): AreaInfo[] {
    const d = this.require();
    const gap = opts.gap ?? 2;
    const a = this.areas(gap);
    const total = d.width * d.height;
    const minArea = ((opts.minAreaPct ?? 0.05) / 100) * total;
    const limit = opts.limit ?? 40;
    const box = opts.box && this.toPxBox(opts.box);

    const found = a.labels.stats
      .slice(1)
      .filter((s) => s.area >= minArea && (!box || (s.cx >= box.x0 && s.cx < box.x1 && s.cy >= box.y0 && s.cy < box.y1)))
      .sort((p, q) => q.area - p.area)
      .slice(0, limit);

    this.lastAreas.clear();
    return found.map((s, i) => {
      const id = `A${i + 1}`;
      this.lastAreas.set(id, { gap, label: s.label });
      const r = (v: number) => Math.round(v * 1000) / 1000;
      return {
        id,
        label: s.label,
        areaPct: Math.round((s.area / total) * 10000) / 100,
        box: this.toNBox(s.box),
        center: [r(s.cx / d.width), r(s.cy / d.height)],
      };
    });
  }

  areaMask(ids: string[]): { mask: Mask; gap: number } {
    const entries = ids.map((id) => {
      const e = this.lastAreas.get(id);
      if (!e) throw new Error(`Zone inconnue : "${id}" (relance find_areas)`);
      return e;
    });
    const gap = entries[0]!.gap;
    // Les zones sont amputées des brèches bouchées : on les rend jusqu'au trait.
    const raw = componentMask(this.areas(gap).labels, entries.map((e) => e.label));
    return { mask: raw, gap };
  }

  /** Remplissage façon pot de peinture depuis un ou plusieurs points. */
  fillAt(points: NPoint[], gap = 1): Mask {
    const a = this.areas(gap);
    const d = this.require();
    const ids = new Set<number>();
    for (const p of points) {
      const { x, y } = this.toPx(p);
      let l = a.labels.labels[y * d.width + x]!;
      // Point tombé sur un trait : on prend la zone la plus proche dans un petit rayon.
      for (let r = 1; !l && r <= 12; r++)
        for (const [dx, dy] of [[r, 0], [-r, 0], [0, r], [0, -r]] as const) {
          const xx = x + dx, yy = y + dy;
          if (!l && xx >= 0 && yy >= 0 && xx < d.width && yy < d.height) l = a.labels.labels[yy * d.width + xx]!;
        }
      if (l) ids.add(l);
    }
    return componentMask(a.labels, ids);
  }

  polygon(points: NPoint[]): Mask {
    const d = this.require();
    return polygonMask(d.width, d.height, points.map(([x, y]) => [x * d.width, y * d.height]));
  }

  box(b: NBox): Mask {
    const d = this.require();
    return boxMask(d.width, d.height, this.toPxBox(b));
  }

  async samSegment(
    box: NBox | undefined,
    points: { at: NPoint; positive: boolean }[],
  ): Promise<{ masks: Mask[]; scores: number[] }> {
    const d = this.require();
    const pxBox = box && this.toPxBox(box);
    const res = await this.sam.segment(d, {
      box: pxBox,
      points: points.map((p) => ({ ...this.toPx(p.at), positive: p.positive })),
    });
    if (!pxBox) return res;
    // SAM déborde volontiers sur le papier blanc voisin : on borne à la boîte (+3 %).
    const clip = boxMask(d.width, d.height, expandBox(pxBox, Math.max(d.width, d.height) * 0.03, d.width, d.height));
    return { masks: res.masks.map((m) => intersect(m, clip)), scores: res.scores };
  }

  edit(m: Mask, op: EditOp, radius = 3, other?: Mask): Mask {
    switch (op) {
      case 'grow':
        return dilate(m, radius);
      case 'shrink':
        return erode(m, radius);
      case 'smooth':
        return open(close(m, radius), radius);
      case 'fill_holes':
        return fillHoles(m);
      case 'union':
      case 'subtract':
      case 'intersect':
        if (!other) throw new Error(`L'opération ${op} demande un second masque`);
        return op === 'union' ? union(m, other) : op === 'subtract' ? subtract(m, other) : intersect(m, other);
    }
  }
}
