import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { dirname } from 'node:path';
import { LINK_SLOTS } from '@projekt/core';

/** Numéro de scène (« 1 » à « 16 ») vers chemin d'un fichier de scène. */
export type ScenesTable = Record<string, string>;

export const SCENE_NUMBERS = LINK_SLOTS;

export function validSceneNumber(n: unknown): n is number {
  return typeof n === 'number' && Number.isInteger(n) && n >= 1 && n <= SCENE_NUMBERS;
}

/** Lit la table ; un fichier absent ou illisible donne une table vide, les entrées invalides sont écartées. */
export async function readScenesTable(file: string): Promise<ScenesTable> {
  try {
    const raw = JSON.parse(await readFile(file, 'utf8')) as unknown;
    const table: ScenesTable = {};
    if (raw && typeof raw === 'object')
      for (const [k, v] of Object.entries(raw)) if (validSceneNumber(Number(k)) && typeof v === 'string' && v) table[String(Number(k))] = v;
    return table;
  } catch {
    return {};
  }
}

export async function writeScenesTable(file: string, table: ScenesTable): Promise<void> {
  await mkdir(dirname(file), { recursive: true });
  await writeFile(file, JSON.stringify(table, null, 2));
}
