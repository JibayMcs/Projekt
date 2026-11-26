import { readFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import type { Scene } from '@projekt/core';

/**
 * Dans le fichier, les ressources situées à côté de la scène sont en chemins relatifs,
 * pour qu'un dossier de scène puisse être partagé. En mémoire, tout est absolu.
 */
export function mapAssets(scene: Scene, fn: (p: string) => string): Scene {
  const { print, mask } = scene.assets;
  return {
    ...scene,
    assets: { ...scene.assets, print: print && fn(print), mask: mask && fn(mask) },
    regions: scene.regions.map((r) => ({ ...r, mask: r.mask && fn(r.mask) })),
  };
}

/** Lit un fichier de scène et rend ses ressources absolues (relatives au dossier du fichier). */
export async function readSceneFile(path: string): Promise<Scene> {
  const dir = dirname(resolve(path));
  const data = JSON.parse(await readFile(path, 'utf8')) as Scene;
  return mapAssets(data, (p) => resolve(dir, p));
}
