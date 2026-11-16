/**
 * Effets sous forme de modules : chaque effet décrit ses paramètres (bornés, documentés)
 * et son code GLSL. Le moteur assemble le shader à partir des modules enregistrés ;
 * l'interface, le serveur MCP et la validation lisent les mêmes définitions.
 *
 * Un module peut agir à deux étapes :
 * - `uv` : déplace les coordonnées où l'on lit l'image (ondulation, vent, pixelisation...) ;
 * - `color` : transforme la couleur projetée (respiration, balayage, pluie...).
 * Plusieurs effets s'empilent sur une même région, dans l'ordre de la scène.
 */
import { z } from 'zod';
import { BUILTIN_EFFECTS } from './builtin-effects.ts';

/** Nombre maximal de paramètres par effet (ils remplissent un tableau `float p[7]` en GLSL). */
export const MAX_EFFECT_PARAMS = 7;
/** Nombre maximal d'effets empilés sur une même région. */
export const MAX_EFFECT_STACK = 4;

export const EffectParamSchema = z.object({
  default: z.number(),
  min: z.number(),
  max: z.number(),
  description: z.string().default(''),
});

export const EffectModuleSchema = z
  .object({
    type: z.string().regex(/^[a-zA-Z][a-zA-Z0-9]{0,31}$/, 'Nom de type : lettres et chiffres, sans espace'),
    label: z.string().min(1),
    description: z.string().default(''),
    /** Paramètres, dans l'ordre où le GLSL les lit : p[0], p[1]... */
    params: z
      .record(z.string(), EffectParamSchema)
      .refine((p) => Object.keys(p).length <= MAX_EFFECT_PARAMS, `${MAX_EFFECT_PARAMS} paramètres au plus`),
    /**
     * Corps GLSL de `vec2 f(vec2 uv, vec2 ruv, float p[7])` : renvoie les nouvelles coordonnées.
     * uv : position dans le dessin (0..1, y vers le haut) ; ruv : position dans la boîte de la région (0..1, y vers le bas).
     */
    uv: z.string().optional(),
    /**
     * Corps GLSL de `vec3 f(vec3 c, vec2 uv, vec2 ruv, float p[7])` : renvoie la couleur.
     * Disponibles : uTime, uDrawingSize, gFlat (région en couleur unie), image(uv), lum(rgb),
     * hash, noise, fbm, hueRotate.
     */
    color: z.string().optional(),
    /**
     * Code GLSL global, placé avant les corps `uv` et `color` : fonctions et constantes utilitaires
     * (scène 3D en lancer de rayons, par exemple). Préfixer les noms par le type de l'effet pour
     * éviter les conflits entre modules.
     */
    glsl: z.string().optional(),
  })
  .refine((m) => m.uv || m.color, 'Un module doit fournir du code `uv` ou `color`');

export type EffectModule = z.infer<typeof EffectModuleSchema>;
export type EffectParamDef = z.infer<typeof EffectParamSchema>;
export interface EffectDef extends EffectModule {
  /** Identifiant passé au shader (0 est réservé à « aucun effet »). */
  shaderId: number;
  /** Module livré avec l'application, ou ajouté par l'utilisateur. */
  builtin: boolean;
}

const registry = new Map<string, EffectDef>();
let version = 0;

function renumber(): void {
  let id = 1;
  for (const def of registry.values()) def.shaderId = id++;
  version++;
}

for (const m of BUILTIN_EFFECTS) registry.set(m.type, { ...EffectModuleSchema.parse(m), shaderId: 0, builtin: true });
renumber();

/**
 * Remplace les modules utilisateur. Les modules intégrés ne peuvent pas être écrasés.
 * Les identifiants shader sont renumérotés : tous les processus doivent enregistrer la même liste.
 */
export function setUserEffects(modules: unknown[]): { loaded: string[]; errors: string[] } {
  for (const [type, def] of registry) if (!def.builtin) registry.delete(type);
  const loaded: string[] = [];
  const errors: string[] = [];
  for (const raw of modules) {
    const r = EffectModuleSchema.safeParse(raw);
    if (!r.success) {
      errors.push(`${(raw as { type?: string })?.type ?? '?'} : ${r.error.issues.map((i) => i.message).join(', ')}`);
      continue;
    }
    if (registry.get(r.data.type)?.builtin) {
      errors.push(`${r.data.type} : nom déjà pris par un effet intégré`);
      continue;
    }
    registry.set(r.data.type, { ...r.data, shaderId: 0, builtin: false });
    loaded.push(r.data.type);
  }
  renumber();
  return { loaded, errors };
}

export function userEffects(): EffectModule[] {
  return [...registry.values()].filter((d) => !d.builtin).map(({ shaderId: _s, builtin: _b, ...m }) => m);
}

/** Change à chaque modification du registre (pour reconstruire le shader). */
export function effectsVersion(): number {
  return version;
}

export function effectTypes(): string[] {
  return [...registry.keys()];
}

export function allEffects(): EffectDef[] {
  return [...registry.values()];
}

export function getEffect(type: string): EffectDef | undefined {
  return registry.get(type);
}

export function effectParams(type: string, params: Record<string, number> = {}): Record<string, number> {
  const def = registry.get(type);
  const out: Record<string, number> = {};
  if (!def) return out;
  for (const [name, p] of Object.entries(def.params)) {
    const v = params[name] ?? p.default;
    out[name] = Math.min(p.max, Math.max(p.min, v));
  }
  return out;
}
