import type { Scene } from '@projekt/core';

export type Content = { type: 'text'; text: string } | { type: 'image'; data: string; mimeType: string };
export type ToolResult = { content: Content[]; isError?: boolean };

export const text = (value: unknown): ToolResult => ({
  content: [{ type: 'text', text: typeof value === 'string' ? value : JSON.stringify(value, null, 2) }],
});

export const image = (buf: Buffer, mimeType = 'image/jpeg'): Content => ({ type: 'image', data: buf.toString('base64'), mimeType });

export function failure(e: unknown): ToolResult {
  return { ...text(e instanceof Error ? e.message : String(e)), isError: true };
}

/** Exécute un outil et convertit les erreurs en résultat lisible par l'IA. */
export async function run(fn: () => Promise<unknown>): Promise<ToolResult> {
  try {
    const r = await fn();
    return r && typeof r === 'object' && 'content' in r ? (r as ToolResult) : text(r);
  } catch (e) {
    return failure(e);
  }
}

export function summary(scene: Scene) {
  return {
    name: scene.name,
    assets: scene.assets,
    palette: scene.palette,
    regions: scene.regions.map(({ id, name, index, color, opacity, enabled, mask }) => ({
      id,
      name,
      index,
      color,
      opacity,
      enabled,
      hasMask: Boolean(mask),
    })),
    effects: scene.effects,
    modulations: scene.modulations,
    output: scene.output,
  };
}
