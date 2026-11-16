import { crop, dilate, expandBox, floodFill, invert, paste, type Mask } from './bitmap.ts';

/**
 * Pot de peinture qui s'arrête sur des bords (trait du dessin, contours Canny...).
 * Les brèches plus petites que `gap` sont bouchées pour ne pas fuir, puis la zone
 * est ré-élargie jusqu'au bord, qu'elle recouvre : la lumière projetée couvre ainsi
 * aussi le trait qui la délimite.
 */
export function fillBetweenEdges(edges: Mask, x: number, y: number, gap = 2): Mask | null {
  const blocked = dilate(edges, gap);
  const free = invert(blocked);
  const w = edges.width;
  let sx = x, sy = y;
  // Clic sur un trait : on cherche le papier libre le plus proche.
  if (!free.data[sy * w + sx]) {
    let found = false;
    for (let r = 1; r <= 3 * gap + 6 && !found; r++)
      for (let dy = -r; dy <= r && !found; dy++)
        for (let dx = -r; dx <= r && !found; dx++) {
          const xx = x + dx, yy = y + dy;
          if (xx >= 0 && yy >= 0 && xx < w && yy < edges.height && free.data[yy * w + xx]) {
            sx = xx; sy = yy; found = true;
          }
        }
    if (!found) return null;
  }
  const region = floodFill(free, sx, sy);
  let x0 = w, y0 = edges.height, x1 = 0, y1 = 0;
  for (let i = 0; i < region.data.length; i++)
    if (region.data[i]) {
      const px = i % w, py = (i - px) / w;
      if (px < x0) x0 = px;
      if (px > x1) x1 = px;
      if (py < y0) y0 = py;
      if (py > y1) y1 = py;
    }
  const box = expandBox({ x0, y0, x1: x1 + 1, y1: y1 + 1 }, gap + 2, w, edges.height);
  return paste(w, edges.height, dilate(crop(region, box), gap + 1), box);
}
