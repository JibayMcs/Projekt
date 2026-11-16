import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import sharp from 'sharp';
import { createMask, type Mask } from './bitmap.ts';

/**
 * Chaque région a son propre masque (PNG en niveaux de gris, blanc = dans la région),
 * retouchable dans n'importe quel logiciel de dessin. La carte d'index lue par le
 * moteur en est déduite : les régions sont empilées dans l'ordre de la scène,
 * la dernière l'emporte là où elles se chevauchent.
 */

export function regionMaskPath(projectDir: string, regionId: string): string {
  return join(projectDir, 'masks', `${regionId}.png`);
}

export async function saveMask(path: string, m: Mask): Promise<void> {
  await mkdir(join(path, '..'), { recursive: true });
  const px = Buffer.alloc(m.data.length);
  for (let i = 0; i < px.length; i++) px[i] = m.data[i] ? 255 : 0;
  await sharp(px, { raw: { width: m.width, height: m.height, channels: 1 } }).png({ compressionLevel: 6 }).toFile(path);
}

/** Charge un masque ; il est redimensionné si le fichier a été retouché à une autre taille. */
export async function loadMask(path: string, width: number, height: number): Promise<Mask> {
  const { data } = await sharp(path)
    .flatten({ background: '#000000' })
    .grayscale()
    .resize(width, height, { fit: 'fill', kernel: 'nearest' })
    .raw()
    .toBuffer({ resolveWithObject: true });
  const m = createMask(width, height);
  for (let i = 0; i < m.data.length; i++) m.data[i] = data[i]! >= 128 ? 1 : 0;
  return m;
}

export async function composeIndexMap(
  path: string,
  width: number,
  height: number,
  layers: { index: number; mask: Mask }[],
): Promise<void> {
  const px = Buffer.alloc(width * height);
  for (const { index, mask } of layers)
    for (let i = 0; i < px.length; i++) if (mask.data[i]) px[i] = index;
  await sharp(px, { raw: { width, height, channels: 1 } }).png({ compressionLevel: 6 }).toFile(path);
}
