import {
  boundingBox,
  close,
  createMask,
  crop,
  dilate,
  expandBox,
  fillHoles,
  paste,
  type Labels,
  type Mask,
} from './bitmap.ts';

export interface SnapOptions {
  /** Part minimale d'une zone fermée couverte par la sélection brute pour être retenue. */
  minCoverage?: number;
  /** Distance (px) jusqu'à laquelle le trait voisin d'une zone retenue est inclus. */
  inkReach?: number;
  /** Rayon de fermeture final, qui absorbe les traits fins à l'intérieur de la sélection. */
  closeRadius?: number;
  /** Aire maximale (part de l'image) des trous rebouchés. */
  maxHole?: number;
  /**
   * Distance maximale (part du grand côté de l'image) entre le résultat et la sélection brute.
   * Une brèche dans le trait relie parfois deux zones éloignées : sans cette laisse,
   * retenir l'une ferait fuir le masque dans l'autre.
   */
  leash?: number;
}

/**
 * Recale une sélection approximative (SAM, polygone, boîte...) sur le dessin.
 *
 * Le dessin découpe le papier en zones fermées. Chaque zone est retenue entière
 * si la sélection brute la couvre majoritairement, rejetée sinon : les bords du
 * masque suivent alors exactement les traits de l'artiste. Dans les hachures, les
 * zones sont minuscules et le vote suit simplement la sélection brute.
 *
 * `labels` : zones fermées du papier (composantes du non-encre, après fermeture des petites brèches).
 * `blocked` : pixels qui n'appartiennent à aucune zone (encre + brèches bouchées).
 */
export function snapToLines(rough: Mask, labels: Labels, blocked: Mask, opts: SnapOptions = {}): Mask {
  const minCoverage = opts.minCoverage ?? 0.5;
  const inkReach = opts.inkReach ?? 3;
  const closeRadius = opts.closeRadius ?? 2;
  const { width: w, height: h } = rough;

  const bb = boundingBox(rough);
  if (!bb) return createMask(w, h);

  // Tout le travail se fait dans un recadrage autour de la sélection, élargi de la laisse.
  const leash = Math.round((opts.leash ?? 0.02) * Math.max(w, h));
  const box = expandBox(bb, leash + inkReach + closeRadius + 2, w, h);
  const cw = box.x1 - box.x0, ch = box.y1 - box.y0;
  const roughC = crop(rough, box);
  const allowed = dilate(roughC, leash);

  // Vote : part de chaque zone (limitée à la portée de la laisse) couverte par la sélection brute.
  const votes = new Float64Array(labels.count + 1);
  const reachable = new Float64Array(labels.count + 1);
  const local = new Int32Array(cw * ch);
  for (let y = 0; y < ch; y++)
    for (let x = 0; x < cw; x++) {
      const i = y * cw + x;
      const l = labels.labels[(box.y0 + y) * w + box.x0 + x]!;
      local[i] = l;
      if (!allowed.data[i]) continue;
      reachable[l]!++;
      if (roughC.data[i]) votes[l]!++;
    }
  const kept = createMask(cw, ch);
  for (let i = 0; i < kept.data.length; i++) {
    const l = local[i]!;
    kept.data[i] = l && allowed.data[i] && votes[l]! >= minCoverage * reachable[l]! ? 1 : 0;
  }

  // Le trait est inclus s'il est dans la sélection brute et touche une zone retenue.
  const near = dilate(kept, inkReach);
  const blockedC = crop(blocked, box);
  const core = createMask(cw, ch);
  for (let i = 0; i < core.data.length; i++)
    core.data[i] = kept.data[i]! | (blockedC.data[i]! & near.data[i]! & roughC.data[i]!);

  const maxHole = (opts.maxHole ?? 0.0004) * w * h;
  const result = fillHoles(close(core, closeRadius), maxHole);
  return paste(w, h, result, box);
}
