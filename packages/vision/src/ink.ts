import { createMask, dilate, integral, invert, labelComponents, type Labels, type Mask } from './bitmap.ts';

export interface InkOptions {
  /** Rayon de la fenêtre de seuillage adaptatif, en pixels. */
  radius?: number;
  /** Écart minimal sous la moyenne locale pour compter comme encre (0..255). */
  offset?: number;
  /** Tout pixel plus sombre que ce niveau est de l'encre, quel que soit son voisinage. */
  darkLevel?: number;
  /** Les taches d'encre plus petites (px) sont du grain de papier et sont ignorées. */
  minSpeck?: number;
}

/** Niveaux de gris depuis une image RVB ou RVBA entrelacée. */
export function toGray(px: ArrayLike<number>, width: number, height: number, channels: 3 | 4): Uint8Array {
  const gray = new Uint8Array(width * height);
  for (let i = 0; i < gray.length; i++)
    gray[i] = (px[i * channels]! * 77 + px[i * channels + 1]! * 150 + px[i * channels + 2]! * 29) >> 8;
  return gray;
}

/**
 * Seuillage adaptatif : un pixel est de l'encre s'il est nettement plus sombre que
 * son voisinage. Ça résiste au papier inégal et aux lavis gris (eau, ombres).
 */
export function extractInk(gray: Uint8Array, width: number, height: number, opts: InkOptions = {}): Mask {
  const radius = opts.radius ?? Math.max(8, Math.round(Math.max(width, height) / 250));
  const offset = opts.offset ?? 18;
  const dark = opts.darkLevel ?? 90;
  const minSpeck = opts.minSpeck ?? 6;
  const s = integral({ width, height, data: gray });
  const W = width + 1;
  const ink = createMask(width, height);
  for (let y = 0; y < height; y++) {
    const ya = Math.max(0, y - radius), yb = Math.min(height, y + radius + 1);
    for (let x = 0; x < width; x++) {
      const xa = Math.max(0, x - radius), xb = Math.min(width, x + radius + 1);
      const mean = (s[yb * W + xb]! - s[ya * W + xb]! - s[yb * W + xa]! + s[ya * W + xa]!) / ((xb - xa) * (yb - ya));
      const v = gray[y * width + x]!;
      ink.data[y * width + x] = v < dark || v < mean - offset ? 1 : 0;
    }
  }
  if (minSpeck > 0) {
    const specks = labelComponents(ink);
    for (let i = 0; i < ink.data.length; i++) {
      const l = specks.labels[i]!;
      if (l && specks.stats[l]!.area < minSpeck) ink.data[i] = 0;
    }
  }
  return ink;
}

export interface ClosedAreas {
  /** Largeur des brèches du trait (px) bouchées avant de chercher les zones. */
  gap: number;
  labels: Labels;
  /** Pixels hors zones : encre et brèches bouchées. */
  blocked: Mask;
}

/** Zones fermées du papier : ce qu'un pot de peinture remplirait. */
export function closedAreas(ink: Mask, gap: number): ClosedAreas {
  const blocked = dilate(ink, gap);
  return { gap, labels: labelComponents(invert(blocked)), blocked };
}
