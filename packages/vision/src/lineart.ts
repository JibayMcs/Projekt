import sharp from 'sharp';
import type { Mask } from './bitmap.ts';
import { extractInk, toGray, type InkOptions } from './ink.ts';

export * from './ink.ts';

export interface Drawing {
  path: string;
  width: number;
  height: number;
  /** Image RVB entrelacée, 3 octets par pixel. */
  rgb: Uint8Array;
  /** Niveaux de gris 0 (encre) à 255 (papier). */
  gray: Uint8Array;
  /** Pixels d'encre : le trait du dessin, hachures comprises. */
  ink: Mask;
}

/** Charge un dessin au trait et extrait son encre. */
export async function loadDrawing(path: string, opts: InkOptions = {}): Promise<Drawing> {
  const img = sharp(path).flatten({ background: '#ffffff' }).toColourspace('srgb');
  const { data, info } = await img.removeAlpha().raw().toBuffer({ resolveWithObject: true });
  const rgb = new Uint8Array(data.buffer, data.byteOffset, data.length);
  const gray = toGray(rgb, info.width, info.height, 3);
  return { path, width: info.width, height: info.height, rgb, gray, ink: extractInk(gray, info.width, info.height, opts) };
}

