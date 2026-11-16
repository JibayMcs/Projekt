import { z } from 'zod';
import { getEffect } from './effects.ts';
import {
  AssetsSchema,
  CalibrationSchema,
  EffectSchema,
  ModulationSchema,
  OutputSchema,
  PaletteSchema,
  RegionSchema,
  SceneSchema,
  type Scene,
} from './scene.ts';

/**
 * Équivalent de `schema.partial()` sans les valeurs par défaut : avec Zod 4,
 * `.partial()` les réapplique et un patch `{ gamma }` remettrait la luminosité à 1.
 */
export function patchSchema<T extends z.ZodRawShape>(schema: z.ZodObject<T>): ReturnType<z.ZodObject<T>['partial']> {
  const shape = Object.fromEntries(
    Object.entries(schema.shape).map(([k, s]) => [k, ((s instanceof z.ZodDefault ? s.unwrap() : s) as z.ZodType).optional()]),
  );
  return z.object(shape) as unknown as ReturnType<z.ZodObject<T>['partial']>;
}

/**
 * Toute modification de scène passe par une opération.
 * L'interface, le serveur MCP et l'annulation partagent ainsi le même chemin.
 */
export const SceneOpSchema = z.discriminatedUnion('op', [
  z.object({ op: z.literal('rename'), name: z.string().min(1) }),
  z.object({ op: z.literal('set_assets'), assets: patchSchema(AssetsSchema) }),
  z.object({ op: z.literal('clear_assets'), keys: z.array(z.enum(['print', 'mask'])).min(1) }),
  z.object({ op: z.literal('set_palette'), palette: PaletteSchema }),
  z.object({ op: z.literal('upsert_region'), region: RegionSchema }),
  z.object({
    op: z.literal('update_region'),
    id: z.string(),
    patch: patchSchema(RegionSchema.omit({ id: true })),
  }),
  z.object({ op: z.literal('remove_region'), id: z.string() }),
  z.object({ op: z.literal('upsert_effect'), effect: EffectSchema }),
  z.object({
    op: z.literal('update_effect'),
    id: z.string(),
    patch: patchSchema(EffectSchema.omit({ id: true })),
  }),
  z.object({ op: z.literal('remove_effect'), id: z.string() }),
  /** Déplace un effet dans la liste : l'ordre est celui de la pile d'effets d'une région. */
  z.object({ op: z.literal('move_effect'), id: z.string(), delta: z.number().int() }),
  z.object({ op: z.literal('upsert_modulation'), modulation: ModulationSchema }),
  z.object({ op: z.literal('remove_modulation'), id: z.string() }),
  z.object({ op: z.literal('set_calibration'), calibration: CalibrationSchema }),
  z.object({ op: z.literal('set_output'), output: patchSchema(OutputSchema) }),
  /** Nomme un seul slot Projekt Link (nom vide = retire le nom), sans toucher aux autres slots. */
  z.object({ op: z.literal('set_link_slot'), slot: z.number().int().min(1).max(16), name: z.string() }),
]);

/** Forme acceptée en entrée : les champs qui ont une valeur par défaut peuvent être omis. */
export type SceneOp = z.input<typeof SceneOpSchema>;

export class SceneOpError extends Error {}

function upsert<T extends { id: string }>(list: T[], item: T): T[] {
  const i = list.findIndex((x) => x.id === item.id);
  if (i === -1) return [...list, item];
  const next = [...list];
  next[i] = item;
  return next;
}

function requireId<T extends { id: string }>(list: T[], id: string, kind: string): T {
  const found = list.find((x) => x.id === id);
  if (!found) throw new SceneOpError(`${kind} inconnu(e) : "${id}"`);
  return found;
}

export function applyOp(scene: Scene, rawOp: SceneOp): Scene {
  const op = SceneOpSchema.parse(rawOp);
  const s: Scene = structuredClone(scene);

  switch (op.op) {
    case 'rename':
      s.name = op.name;
      break;
    case 'set_assets':
      s.assets = { ...s.assets, ...op.assets };
      break;
    case 'clear_assets':
      for (const k of op.keys) delete s.assets[k];
      s.assets.revision++;
      break;
    case 'set_palette':
      s.palette = op.palette;
      break;
    case 'upsert_region': {
      const clash = s.regions.find((r) => r.index === op.region.index && r.id !== op.region.id);
      if (clash) throw new SceneOpError(`L'index ${op.region.index} est déjà utilisé par "${clash.id}"`);
      s.regions = upsert(s.regions, op.region);
      break;
    }
    case 'update_region': {
      const r = requireId(s.regions, op.id, 'Région');
      s.regions = upsert(s.regions, RegionSchema.parse({ ...r, ...op.patch }));
      break;
    }
    case 'remove_region':
      requireId(s.regions, op.id, 'Région');
      s.regions = s.regions.filter((r) => r.id !== op.id);
      s.effects = s.effects
        .map((e) => ({ ...e, regionIds: e.regionIds.filter((id) => id !== op.id) }))
        .filter((e) => e.regionIds.length > 0);
      s.modulations = s.modulations.filter((m) => s.effects.some((e) => e.id === m.target.effectId));
      break;
    case 'upsert_effect':
      if (!getEffect(op.effect.type)) throw new SceneOpError(`Effet inconnu : "${op.effect.type}"`);
      s.effects = upsert(s.effects, op.effect);
      break;
    case 'update_effect': {
      const e = requireId(s.effects, op.id, 'Effet');
      // Changer de type repart des réglages par défaut du nouveau type : les anciens
      // paramètres (vitesse d'un scintillement, échelle d'une ondulation...) n'ont plus de sens.
      const type = op.patch.type ?? e.type;
      const merged = type !== e.type ? { ...op.patch.params } : { ...e.params, ...op.patch.params };
      const def = getEffect(type);
      if (!def) throw new SceneOpError(`Effet inconnu : "${type}"`);
      const params = Object.fromEntries(Object.entries(merged).filter(([k]) => k in def.params));
      s.effects = upsert(s.effects, EffectSchema.parse({ ...e, ...op.patch, type, params }));
      break;
    }
    case 'remove_effect':
      requireId(s.effects, op.id, 'Effet');
      s.effects = s.effects.filter((e) => e.id !== op.id);
      s.modulations = s.modulations.filter((m) => m.target.effectId !== op.id);
      break;
    case 'move_effect': {
      const i = s.effects.findIndex((e) => e.id === op.id);
      if (i === -1) throw new SceneOpError(`Effet inconnu : "${op.id}"`);
      const j = Math.max(0, Math.min(s.effects.length - 1, i + op.delta));
      const [e] = s.effects.splice(i, 1);
      s.effects.splice(j, 0, e!);
      break;
    }
    case 'upsert_modulation':
      s.modulations = upsert(s.modulations, op.modulation);
      break;
    case 'remove_modulation':
      requireId(s.modulations, op.id, 'Modulation');
      s.modulations = s.modulations.filter((m) => m.id !== op.id);
      break;
    case 'set_calibration':
      s.calibration = op.calibration;
      break;
    case 'set_output':
      s.output = { ...s.output, ...op.output };
      break;
    case 'set_link_slot': {
      const slots = { ...(s.link?.slots ?? {}) };
      const key = String(op.slot);
      if (op.name) slots[key] = op.name;
      else delete slots[key];
      s.link = { ...s.link, slots };
      break;
    }
  }

  validateReferences(s);
  return SceneSchema.parse(s);
}

/** Vérifie que les effets et modulations pointent vers des éléments existants. */
function validateReferences(s: Scene): void {
  const regionIds = new Set(s.regions.map((r) => r.id));
  for (const e of s.effects) {
    for (const id of e.regionIds) {
      if (!regionIds.has(id)) throw new SceneOpError(`L'effet "${e.id}" vise une région inconnue : "${id}"`);
    }
    // Un module retiré ne doit pas bloquer la scène : l'effet est simplement ignoré au rendu.
    const def = getEffect(e.type);
    if (!def) continue;
    for (const p of Object.keys(e.params)) {
      if (!(p in def.params)) {
        throw new SceneOpError(`Paramètre "${p}" inconnu pour un effet ${e.type}`);
      }
    }
  }
  for (const m of s.modulations) {
    const e = s.effects.find((x) => x.id === m.target.effectId);
    if (!e) throw new SceneOpError(`La modulation "${m.id}" vise un effet inconnu : "${m.target.effectId}"`);
    const def = getEffect(e.type);
    if (def && !(m.target.param in def.params)) {
      throw new SceneOpError(`La modulation "${m.id}" vise un paramètre inconnu : "${m.target.param}"`);
    }
  }
}

export function applyOps(scene: Scene, ops: SceneOp[]): Scene {
  return ops.reduce(applyOp, scene);
}
