import { autoCorners, type Calibration, type Corners, type Point } from '@projekt/core';
import { project, squareToQuad } from './homography.ts';

/** Fonction qui place un point du dessin (0..1, y vers le bas) dans l'image projetée. */
export type WarpFn = (u: number, v: number) => Point;

export function quadWarp(corners: Corners): WarpFn {
  const h = squareToQuad(corners);
  return (u, v) => project(h, [u, v]);
}

/** Interpolation bilinéaire entre les points de la grille. */
export function gridWarp(grid: NonNullable<Calibration['grid']>): WarpFn {
  const { cols, rows, points } = grid;
  return (u, v) => {
    const fx = Math.min(cols - 1.000001, Math.max(0, u * (cols - 1)));
    const fy = Math.min(rows - 1.000001, Math.max(0, v * (rows - 1)));
    const i = Math.floor(fx), j = Math.floor(fy);
    const tx = fx - i, ty = fy - j;
    const p = (a: number, b: number) => points[b * cols + a]!;
    const [a, b, c, d] = [p(i, j), p(i + 1, j), p(i, j + 1), p(i + 1, j + 1)];
    return [
      (a[0] * (1 - tx) + b[0] * tx) * (1 - ty) + (c[0] * (1 - tx) + d[0] * tx) * ty,
      (a[1] * (1 - tx) + b[1] * tx) * (1 - ty) + (c[1] * (1 - tx) + d[1] * tx) * ty,
    ];
  };
}

/** Déformation effective : grille, sinon 4 coins, sinon dessin ajusté au centre selon l'orientation. */
export function calibrationWarp(cal: Calibration, drawingAspect: number, screenAspect: number): WarpFn {
  if (cal.grid) return gridWarp(cal.grid);
  return quadWarp(cal.corners ?? autoCorners(drawingAspect, screenAspect, cal.orientation));
}

/** Crée une grille cols x rows qui reproduit exactement une déformation existante. */
export function gridFromWarp(warp: WarpFn, cols: number, rows: number): NonNullable<Calibration['grid']> {
  const points: Point[] = [];
  for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) points.push(warp(i / (cols - 1), j / (rows - 1)));
  return { cols, rows, points };
}
