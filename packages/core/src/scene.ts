import { z } from 'zod';

export const SCENE_VERSION = 1;

export const ColorSchema = z
  .string()
  .regex(/^#[0-9a-fA-F]{6}$/, 'Couleur attendue au format #rrggbb');

const Id = z
  .string()
  .regex(/^[a-z0-9][a-z0-9_-]{0,47}$/, 'Identifiant attendu : minuscules, chiffres, - ou _');

/** Point normalisé dans l'espace du projecteur : (0,0) en haut à gauche, (1,1) en bas à droite. */
export const PointSchema = z.tuple([z.number(), z.number()]);

/**
 * Une région est une zone du dessin (eau, ciel, pierres...).
 * Le masque est une image dont le canal rouge vaut `index` sur les pixels de la région.
 */
export const RegionSchema = z.object({
  id: Id,
  name: z.string().min(1),
  index: z.number().int().min(1).max(255),
  color: ColorSchema,
  opacity: z.number().min(0).max(1).default(1),
  enabled: z.boolean().default(true),
  /**
   * Ce que la région projette : sa couleur unie, l'image du dessin, ou un média (image ou vidéo),
   * teintés par sa couleur (blanc = couleurs d'origine).
   */
  source: z.enum(['color', 'image', 'media']).default('color'),
  /** Fichier image ou vidéo projeté dans la région (source « media »), calé sur la boîte de la région. */
  media: z.string().optional(),
  /** Calage du média : remplir en rognant, tout montrer, ou étirer. */
  fit: z.enum(['cover', 'contain', 'stretch']).default('cover'),
  /** Masque propre à la région (PNG, blanc = dans la région). La carte d'index en est déduite. */
  mask: z.string().optional(),
});

export const EffectSchema = z.object({
  id: Id,
  /** Type d'effet : un module enregistré (voir effects.ts). */
  type: z.string().min(1),
  regionIds: z.array(Id).min(1),
  params: z.record(z.string(), z.number()).default({}),
  enabled: z.boolean().default(true),
});

export const MODULATION_SOURCES = [
  'audio.bass',
  'audio.mid',
  'audio.high',
  'audio.energy',
  'audio.onset',
  'lfo.sine',
  'lfo.triangle',
  'lfo.saw',
  'lfo.square',
  'lfo.random',
  'link.macro',
  'link.level',
  'link.note',
  'link.hit',
  'link.beat',
  'link.bar',
  'link.pulse',
  'link.position',
] as const;

/** Relie une source (audio, LFO) à un paramètre d'effet : valeur = base + source * amount. */
export const ModulationSchema = z.object({
  id: Id,
  source: z.enum(MODULATION_SOURCES),
  target: z.object({ effectId: Id, param: z.string() }),
  amount: z.number().default(1),
  /** 0 = brut, proche de 1 = très lissé. */
  smoothing: z.number().min(0).max(0.99).default(0.6),
  /** Fréquence en Hz, utilisée seulement par les LFO. */
  rate: z.number().positive().default(0.1),
  /** Sources link.* : slot Projekt Link (1 à 16, défaut 1). */
  slot: z.number().int().min(1).max(16).optional(),
  /** link.macro : numéro de la macro (1 à 8, défaut 1). */
  index: z.number().int().min(1).max(8).optional(),
  /** link.note et link.hit : note MIDI suivie (-1 = toutes, défaut -1). */
  note: z.number().int().min(-1).max(127).optional(),
  /** link.note : durée de montée en secondes (défaut 0.01). */
  attack: z.number().min(0).optional(),
  /** link.note, link.hit et link.pulse : durée de descente en secondes (défaut 0.3). */
  release: z.number().min(0).optional(),
});

export const PaletteSchema = z.object({
  name: z.string().default('Sans nom'),
  colors: z.array(ColorSchema).default([]),
});

export const CornersSchema = z.tuple([PointSchema, PointSchema, PointSchema, PointSchema]);

/** Position physique du projecteur : rotation dans le sens horaire, miroir pour la rétroprojection. */
export const OrientationSchema = z.object({
  rotate: z.union([z.literal(0), z.literal(90), z.literal(180), z.literal(270)]).default(0),
  flipX: z.boolean().default(false),
});

/**
 * Masque de sortie, tracé sur l'image projetée (indépendant du dessin) :
 * « cut » éteint l'intérieur, « keep » éteint tout ce qui est dehors.
 * Sert à couper la lumière qui déborde sur un cadre, un mur, une moulure.
 */
export const OutputMaskSchema = z.object({
  id: z.string().min(1),
  mode: z.enum(['cut', 'keep']).default('cut'),
  points: z.array(PointSchema).min(3),
});

export const CalibrationSchema = z.object({
  /** Masques noirs, en coordonnées de l'image du projecteur. */
  masks: z.array(OutputMaskSchema).optional(),
  /** Projecteur couché, à l'envers ou en rétroprojection : l'ajustement automatique en tient compte. */
  orientation: OrientationSchema.optional(),
  /**
   * Coins du dessin dans l'image projetée, dans l'ordre : haut-gauche, haut-droit, bas-droit, bas-gauche.
   * Absent : le dessin est ajusté au centre de l'écran en gardant ses proportions.
   */
  corners: CornersSchema.optional(),
  /**
   * Grille de déformation fine : cols x rows points (ligne par ligne, depuis le haut-gauche),
   * en coordonnées du projecteur. Quand elle existe, elle remplace les 4 coins.
   */
  grid: z
    .object({
      cols: z.number().int().min(2).max(16),
      rows: z.number().int().min(2).max(16),
      points: z.array(PointSchema),
    })
    .refine((g) => g.points.length === g.cols * g.rows, 'La grille doit compter cols x rows points')
    .optional(),
});

export const OutputSchema = z.object({
  brightness: z.number().min(0).max(2).default(1),
  contrast: z.number().min(0).max(2).default(1),
  gamma: z.number().min(0.2).max(3).default(1),
  /** Afficher le trait du dessin dans la projection (utile pour caler, inutile une fois calé). */
  showPrint: z.boolean().default(false),
  /** Mire de calage plein écran. */
  testPattern: z.boolean().default(false),
  /** Hors des régions : rien (noir) ou l'image du dessin, projetée telle quelle. */
  background: z.enum(['none', 'image']).default('none'),
});

export const AssetsSchema = z.object({
  /** Chemin absolu du scan ou du fichier source du dessin. */
  print: z.string().optional(),
  /** Chemin absolu du masque de régions (PNG, canal rouge = index de région). */
  mask: z.string().optional(),
  /** Incrémenté quand un fichier change sans changer de chemin, pour forcer son rechargement. */
  revision: z.number().int().min(0).default(0),
});

/** Noms donnés aux slots de Projekt Link (« Kick », « Basse »...), clés "1" à "16". */
export const LinkSchema = z.object({
  slots: z.record(z.string().regex(/^([1-9]|1[0-6])$/, 'Slot attendu : 1 à 16'), z.string()).default({}),
});

export const SceneSchema = z.object({
  version: z.literal(SCENE_VERSION),
  name: z.string().default('Nouvelle scène'),
  assets: AssetsSchema.default({ revision: 0 }),
  palette: PaletteSchema.default({ name: 'Sans nom', colors: [] }),
  regions: z.array(RegionSchema).default([]),
  effects: z.array(EffectSchema).default([]),
  modulations: z.array(ModulationSchema).default([]),
  link: LinkSchema.optional(),
  calibration: CalibrationSchema.default({}),
  output: OutputSchema.default({
    brightness: 1,
    contrast: 1,
    gamma: 1,
    showPrint: false,
    testPattern: false,
    background: 'none',
  }),
});

export type Point = z.infer<typeof PointSchema>;
export type Corners = z.infer<typeof CornersSchema>;
export type Orientation = z.infer<typeof OrientationSchema>;
export type OutputMask = z.infer<typeof OutputMaskSchema>;
export type Region = z.infer<typeof RegionSchema>;
export type Effect = z.infer<typeof EffectSchema>;
export type Modulation = z.infer<typeof ModulationSchema>;
export type ModulationSource = (typeof MODULATION_SOURCES)[number];
export type Palette = z.infer<typeof PaletteSchema>;
export type Calibration = z.infer<typeof CalibrationSchema>;
export type Output = z.infer<typeof OutputSchema>;
export type Scene = z.infer<typeof SceneSchema>;

export function createScene(name = 'Nouvelle scène'): Scene {
  return SceneSchema.parse({ version: SCENE_VERSION, name });
}

/**
 * Coins qui placent un dessin au centre de l'écran sans le déformer
 * (le plus grand possible, avec une petite marge).
 */
export function fitCorners(drawingAspect: number, screenAspect: number, margin = 0.02): Corners {
  const r = drawingAspect / screenAspect;
  const w = (r >= 1 ? 1 : r) * (1 - 2 * margin);
  const h = (r >= 1 ? 1 / r : 1) * (1 - 2 * margin);
  const x0 = (1 - w) / 2, y0 = (1 - h) / 2;
  return [
    [x0, y0],
    [x0 + w, y0],
    [x0 + w, y0 + h],
    [x0, y0 + h],
  ];
}

/**
 * Convertit un point vu sur le mur (0..1, y vers le bas) en point de l'image du projecteur.
 * Un projecteur couché à droite (90°) envoie le haut de son image sur la droite du mur.
 */
export function wallToProjector([x, y]: Point, o?: Orientation): Point {
  const wx = o?.flipX ? 1 - x : x;
  switch (o?.rotate ?? 0) {
    case 90:
      return [y, 1 - wx];
    case 180:
      return [1 - wx, 1 - y];
    case 270:
      return [1 - y, wx];
    default:
      return [wx, y];
  }
}

/** Proportions de l'image projetée telle qu'on la voit sur le mur. */
export function wallAspect(projectorAspect: number, o?: Orientation): number {
  return (o?.rotate ?? 0) % 180 ? 1 / projectorAspect : projectorAspect;
}

/** Dessin ajusté au centre du mur, droit et sans déformation, exprimé dans l'image du projecteur. */
export function autoCorners(drawingAspect: number, projectorAspect: number, o?: Orientation): Corners {
  return fitCorners(drawingAspect, wallAspect(projectorAspect, o)).map((p) => wallToProjector(p, o)) as Corners;
}

export function parseScene(data: unknown): Scene {
  const scene = SceneSchema.parse(data);
  // Les premières versions enregistraient le plein cadre comme calage par défaut, ce qui
  // étirait le dessin. Personne ne cale un papier exactement sur les bords de l'image :
  // ces coins-là sont retirés pour revenir à l'ajustement sans déformation.
  const c = scene.calibration.corners;
  if (c && JSON.stringify(c) === '[[0,0],[1,0],[1,1],[0,1]]') delete scene.calibration.corners;
  return scene;
}
