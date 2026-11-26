#!/usr/bin/env node
/**
 * Serveur MCP de Projekt (stdio). Il ne détient aucun état : chaque outil
 * est traduit en opérations envoyées à l'application, qui reste la seule source de vérité.
 */
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { StdioServerTransport } from '@modelcontextprotocol/sdk/server/stdio.js';
import { z } from 'zod';
import {
  CalibrationSchema,
  EffectSchema,
  MODULATION_SOURCES,
  ModulationSchema,
  OutputSchema,
  PaletteSchema,
  RegionSchema,
  SceneOpSchema,
  patchSchema,
  type Scene,
  type SceneOp,
} from '@projekt/core';
import { BridgeClient } from './bridge.ts';
import { failure, run, summary, text } from './common.ts';
import { registerVisionTools } from './vision-tools.ts';

const bridge = new BridgeClient();
const server = new McpServer({ name: 'projekt', version: '0.1.0' });

const applyOps = (ops: SceneOp[]) => run(async () => summary(await bridge.call('apply_ops', { ops })));

server.registerTool(
  'describe_capabilities',
  {
    description:
      "Décrit ce que Projekt sait faire : effets disponibles (intégrés et ajoutés) avec leurs paramètres, sources de modulation, " +
      'sources de région (couleur, image, média) et méthode de travail recommandée. À appeler en premier.',
    inputSchema: {},
  },
  () =>
    run(async () => {
      const fx = await bridge.call('get_effects', {});
      // Table des scènes du pilotage depuis Ableton : absente si l'application est trop ancienne.
      const link = (await bridge.callAny('capture_status', {}).catch(() => null)) as { table?: Record<string, string> } | null;
      return {
        workflow: [
          "1. Nouveau dessin : import_drawing (crée le projet et détecte les zones fermées). Sinon get_scene.",
          "2. Masquage : view_drawing pour repérer (zoomer avant de donner des coordonnées), puis segment " +
            "('areas' pour les zones fermées, 'sam' ou 'polygon' pour les objets et les zones hachurées), " +
            'edit_candidate pour retoucher, assign_region pour créer la région.',
          '3. Vérifier avec view_drawing { overlay: "regions" }. Les masques sont dans masks/*.png : ' +
            "l'utilisateur peut les retoucher à la main, puis rebuild_mask.",
          "4. set_region : couleur, et source ('color' = couleur unie, 'image' = image du dessin, 'media' = fichier image/vidéo avec fit).",
          '5. set_effect pour animer (plusieurs effets par région s\'empilent dans l\'ordre de la liste, 4 au plus), set_modulation pour la musique ou un LFO.',
          '6. Il manque un effet ? create_effect écrit un module GLSL, compilé et vérifié avant d\'être installé.',
          '7. snapshot pour voir le rendu éclairé, undo si besoin, save_scene pour enregistrer.',
        ],
        coordinates: 'Toutes les coordonnées sont normalisées : x et y de 0 à 1 sur tout le dessin, y vers le bas.',
        effects: Object.fromEntries(
          fx.modules.map((d) => [d.type, { label: d.label, description: d.description, params: d.params, builtin: d.builtin }]),
        ),
        effectModuleErrors: fx.errors,
        effectFolder: fx.folder,
        modulationSources: MODULATION_SOURCES,
        linkSources: {
          'link.macro': "Valeur (0..1) d'une des 8 macros du plugin Projekt Link d'Ableton ; champs slot (1-16) et index (1-8).",
          'link.level': 'Niveau RMS (0..1) de la piste Ableton du slot ; champ slot.',
          'link.note':
            "Enveloppe d'une note jouée dans Ableton : monte en attack s, tient tant que la note est tenue, redescend en release s, multipliée par la vélocité ; champs slot, note (-1 = toutes), attack, release.",
          'link.hit': "Vaut la vélocité à chaque note on puis décroît en release s, même si la note est tenue ; champs slot, note (-1 = toutes), release.",
          'link.beat': "Phase dans le temps du transport d'Ableton (0 → 1 à chaque noire).",
          'link.bar': "Phase dans la mesure du transport d'Ableton (0 → 1 à chaque mesure).",
          'link.pulse': "Vaut 1 à chaque temps du transport d'Ableton puis décroît en release s ; champ release.",
          'link.position': "Position absolue du transport d'Ableton, en temps (noires) depuis le début, extrapolée entre deux messages. Valeur brute (pas entre 0 et 1) : la cibler sur un paramètre de grande plage avec amount 1 et smoothing 0, pour caler un effet exactement sur le morceau.",
        },
        sceneTable: {
          description:
            "Table des scènes de Projekt (numéro 1 à 16 vers fichier de scène) : le paramètre Scène du plugin Projekt Link Master d'Ableton charge la scène du numéro choisi. " +
            "Modifiable dans la console (section Ableton). Un numéro absent ne fait rien. Voir capture_status et list_captures pour la capture.",
          entries: link?.table ?? {},
        },
        notes: [
          "La projection ajoute de la lumière : elle ne peut pas assombrir le papier. Une couleur sombre projette peu de lumière.",
          "Lettrage animé : une région sur les lettres, source 'image' ou couleur, effet 'reveal' (écriture) ou 'sweep' (balayage).",
        ],
      };
    }),
);

server.registerTool(
  'capture_status',
  {
    description:
      "État du pilotage depuis Ableton : capture (0 désarmée, 1 armée, 2 enregistre), durée en cours, dernier message, avancement de l'export (-1 aucun), " +
      'Master détecté, table des scènes (numéro vers fichier).',
    inputSchema: {},
  },
  () => run(() => bridge.callAny('capture_status', {})),
);

server.registerTool(
  'list_captures',
  {
    description: 'Liste les captures enregistrées depuis Ableton (id, date, durée en secondes, audio présent, dossier), de la plus récente à la plus ancienne.',
    inputSchema: {},
  },
  () => run(() => bridge.callAny('list_captures', {})),
);

server.registerTool(
  'create_effect',
  {
    description:
      "Crée ou remplace un effet perso (module GLSL). Le shader est compilé dans l'application avant installation ; " +
      "en cas d'erreur, le journal du compilateur est renvoyé. Paramètres lus dans l'ordre : p[0]..p[6]. " +
      "uv : corps de `vec2 f(vec2 uv, vec2 ruv, float p[7])` qui renvoie les coordonnées où lire l'image. " +
      "color : corps de `vec3 f(vec3 c, vec2 uv, vec2 ruv, float p[7])` qui renvoie la couleur. " +
      "uv : dessin 0..1 (y vers le haut) ; ruv : boîte de la région 0..1 (y vers le bas). " +
      'Disponibles : uTime, uDrawingSize, gFlat (région en couleur unie), image(uv), lum(rgb), hash(vec2), noise(vec2), fbm(vec2), hueRotate(rgb, angle). ' +
      'glsl : code global placé avant les corps (fonctions, constantes), noms préfixés par le type de l\'effet.',
    inputSchema: {
      type: z.string().describe('Nom technique, lettres et chiffres (ex. "aurore")'),
      label: z.string(),
      description: z.string().optional(),
      params: z.record(z.string(), z.object({ default: z.number(), min: z.number(), max: z.number(), description: z.string().optional() })),
      uv: z.string().optional(),
      color: z.string().optional(),
      glsl: z.string().optional().describe('Code GLSL global (fonctions utilitaires), noms préfixés par le type'),
    },
  },
  (module) => run(() => bridge.call('save_effect_module', { module })),
);

server.registerTool(
  'remove_effect_module',
  { description: 'Supprime un effet perso (module ajouté). Les effets de la scène qui l\'utilisent sont ignorés au rendu.', inputSchema: { type: z.string() } },
  ({ type }) => run(() => bridge.call('remove_effect_module', { type })),
);

server.registerTool(
  'get_scene',
  { description: 'Renvoie la scène courante : fichiers, palette, régions, effets, modulations, réglages de sortie.', inputSchema: {} },
  () => run(async () => summary(await bridge.call('get_scene', {}))),
);

server.registerTool(
  'snapshot',
  {
    description: "Capture l'aperçu actuel (dessin éclairé simulé) en image PNG.",
    inputSchema: { width: z.number().int().min(128).max(2048).optional() },
  },
  async ({ width }) => {
    try {
      const img = await bridge.call('snapshot', { width });
      return { content: [{ type: 'image', data: img.data, mimeType: img.mimeType }] };
    } catch (e) {
      return failure(e);
    }
  },
);

server.registerTool(
  'capture_app',
  {
    description: "Capture une fenêtre entière de l'application (console avec son interface, ou sortie projecteur).",
    inputSchema: { window: z.enum(['console', 'projector']).default('console') },
  },
  async ({ window }) => {
    try {
      const img = await bridge.call('capture_window', { window });
      return { content: [{ type: 'image', data: img.data, mimeType: img.mimeType }] };
    } catch (e) {
      return failure(e);
    }
  },
);

server.registerTool(
  'set_assets',
  {
    description: 'Définit le fichier du dessin (print) et/ou le masque de régions (PNG, canal rouge = index de région). Chemins absolus.',
    inputSchema: { print: z.string().optional(), mask: z.string().optional() },
  },
  ({ print, mask }) => applyOps([{ op: 'set_assets', assets: { print, mask } }]),
);

server.registerTool(
  'set_palette',
  { description: 'Remplace la palette de la scène.', inputSchema: PaletteSchema.shape },
  (palette) => applyOps([{ op: 'set_palette', palette }]),
);

server.registerTool(
  'set_region',
  {
    description: "Crée ou remplace une région (zone du dessin). L'index doit correspondre à la valeur du canal rouge dans le masque.",
    inputSchema: RegionSchema.shape,
  },
  (region) =>
    run(async () => {
      // Le masque d'une région se gère avec assign_region : on conserve celui qui existe.
      const scene = await bridge.call('get_scene', {});
      const mask = region.mask ?? scene.regions.find((r) => r.id === region.id)?.mask;
      return summary(await bridge.call('apply_ops', { ops: [{ op: 'upsert_region', region: { ...region, mask } }] }));
    }),
);

server.registerTool(
  'set_effect',
  {
    description: "Crée ou remplace un effet animé sur une ou plusieurs régions. Voir describe_capabilities pour les types et paramètres.",
    inputSchema: EffectSchema.shape,
  },
  (effect) => applyOps([{ op: 'upsert_effect', effect }]),
);

server.registerTool(
  'remove_effect',
  { description: 'Supprime un effet et ses modulations.', inputSchema: { id: z.string() } },
  ({ id }) => applyOps([{ op: 'remove_effect', id }]),
);

server.registerTool(
  'set_modulation',
  {
    description:
      "Lie un paramètre d'effet à une source (audio.bass, lfo.sine, link.note...). Valeur effective = valeur de base + source(0..1) * amount, bornée. " +
      "Sources link.* (Ableton) : slot (1-16), index (macro 1-8), note (-1 = toutes), attack et release (secondes).",
    inputSchema: ModulationSchema.shape,
  },
  (modulation) => applyOps([{ op: 'upsert_modulation', modulation }]),
);

server.registerTool(
  'remove_modulation',
  { description: 'Supprime une modulation.', inputSchema: { id: z.string() } },
  ({ id }) => applyOps([{ op: 'remove_modulation', id }]),
);

server.registerTool(
  'set_output',
  {
    description: 'Règle la sortie projecteur : luminosité, contraste, gamma, affichage du trait, mire de calage.',
    inputSchema: patchSchema(OutputSchema).shape,
  },
  (output) => applyOps([{ op: 'set_output', output }]),
);

server.registerTool(
  'set_calibration',
  {
    description: 'Positionne les 4 coins du dessin dans l\'image projetée (coordonnées 0..1, ordre : haut-gauche, haut-droit, bas-droit, bas-gauche). Sans corners : dessin ajusté au centre, sans déformation.',
    inputSchema: CalibrationSchema.shape,
  },
  (calibration) => applyOps([{ op: 'set_calibration', calibration }]),
);

server.registerTool(
  'apply_ops',
  {
    description: 'Applique plusieurs opérations en un seul lot atomique (tout ou rien), annulable en une fois.',
    inputSchema: { ops: z.array(SceneOpSchema).min(1) },
  },
  ({ ops }) => applyOps(ops),
);

server.registerTool('undo', { description: 'Annule le dernier lot de modifications.', inputSchema: {} }, () =>
  run(() => bridge.call('undo', {}).then((r) => ({ done: r.done }))),
);

server.registerTool('redo', { description: 'Rétablit le dernier lot annulé.', inputSchema: {} }, () =>
  run(() => bridge.call('redo', {}).then((r) => ({ done: r.done }))),
);

server.registerTool(
  'save_scene',
  {
    description: 'Enregistre la scène en JSON. Sans chemin, réutilise le dernier chemin connu.',
    inputSchema: { path: z.string().optional() },
  },
  ({ path }) => run(() => bridge.call('save_scene', { path })),
);

server.registerTool(
  'load_scene',
  { description: 'Charge une scène JSON.', inputSchema: { path: z.string() } },
  ({ path }) => run(async () => summary(await bridge.call('load_scene', { path }))),
);

registerVisionTools(server, bridge);

await server.connect(new StdioServerTransport());
