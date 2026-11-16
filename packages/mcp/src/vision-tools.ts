/**
 * Outils de préparation et de masquage d'un dessin.
 *
 * Méthode : la sélection brute vient de SAM, d'un polygone, d'un remplissage ou de
 * zones fermées détectées automatiquement ; elle est ensuite recalée sur le trait du
 * dessin. Les résultats sont des « candidats » qu'on examine, retouche, puis affecte
 * à une région. Chaque région garde son propre masque PNG, retouchable à la main.
 */
import { existsSync } from 'node:fs';
import { mkdir, stat, writeFile } from 'node:fs/promises';
import { basename, dirname, extname, join, resolve } from 'node:path';
import type { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import sharp from 'sharp';
import { z } from 'zod';
import { applyOps, createScene, type Region, type Scene, type SceneOp } from '@projekt/core';
import {
  boundingBox,
  composeIndexMap,
  countMask,
  createMask,
  distinctColor,
  expandBox,
  loadMask,
  regionMaskPath,
  renderView,
  saveMask,
  subtract,
  union,
  VisionSession,
  type Box,
  type Candidate,
  type Drawing,
  type EditOp,
  type Mask,
  type NBox,
  type NPoint,
  type Overlay,
} from '@projekt/vision';
import type { BridgeClient } from './bridge.ts';
import { image, run, summary, text } from './common.ts';

const SCENE_FILE = 'scene.projekt.json';

const NBoxSchema = z
  .object({ x0: z.number(), y0: z.number(), x1: z.number(), y1: z.number() })
  .describe('Boîte en coordonnées normalisées (0..1 sur tout le dessin, y vers le bas), lisibles sur la grille des vues');
const NPointSchema = z.tuple([z.number(), z.number()]).describe('Point [x, y] normalisé');

function toHex([r, g, b]: [number, number, number]): string {
  return `#${[r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('')}`;
}

function fromHex(hex: string): [number, number, number] {
  const v = parseInt(hex.slice(1), 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}

function slug(s: string): string {
  return (
    s
      .normalize('NFD')
      .replace(/[\u0300-\u036f]/g, '')
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 40) || 'region'
  );
}

class Workspace {
  readonly session = new VisionSession();
  private maskCache = new Map<string, { mtime: number; mask: Mask }>();
  private readonly bridge: BridgeClient;

  constructor(bridge: BridgeClient) {
    this.bridge = bridge;
  }

  /** Scène courante de l'application, dessin chargé et dossier du projet. */
  async ensure(): Promise<{ scene: Scene; d: Drawing; dir: string }> {
    const scene = await this.bridge.call('get_scene', {});
    const print = scene.assets.print;
    if (!print) throw new Error('La scène n\'a pas de dessin : commence par import_drawing');
    const d = await this.session.open(print);
    return { scene, d, dir: dirname(print) };
  }

  async regionMask(region: Region, d: Drawing): Promise<Mask | null> {
    if (!region.mask || !existsSync(region.mask)) return null;
    const mtime = (await stat(region.mask)).mtimeMs;
    const hit = this.maskCache.get(region.mask);
    if (hit && hit.mtime === mtime) return hit.mask;
    const mask = await loadMask(region.mask, d.width, d.height);
    this.maskCache.set(region.mask, { mtime, mask });
    return mask;
  }

  /** Recompose la carte d'index lue par le moteur à partir des masques des régions. */
  async recompose(regions: Region[], d: Drawing, dir: string): Promise<string> {
    const layers: { index: number; mask: Mask }[] = [];
    for (const r of regions) {
      const mask = await this.regionMask(r, d);
      if (mask) layers.push({ index: r.index, mask });
    }
    const path = join(dir, 'mask.png');
    await composeIndexMap(path, d.width, d.height, layers);
    return path;
  }

  /** Applique des opérations + la carte d'index recomposée, puis enregistre la scène. */
  async commit(scene: Scene, ops: SceneOp[], d: Drawing, dir: string): Promise<Scene> {
    const next = applyOps(scene, ops);
    const maskPath = await this.recompose(next.regions, d, dir);
    const result = await this.bridge.call('apply_ops', {
      ops: [...ops, { op: 'set_assets', assets: { mask: maskPath, revision: scene.assets.revision + 1 } }],
    });
    await this.bridge.call('save_scene', { path: join(dir, SCENE_FILE) });
    return result;
  }

  async regionOverlays(scene: Scene, d: Drawing): Promise<Overlay[]> {
    const out: Overlay[] = [];
    for (const r of scene.regions) {
      const mask = await this.regionMask(r, d);
      if (mask) out.push({ mask, color: fromHex(r.color), fill: 0.45, label: r.name });
    }
    return out;
  }

  /** Masque désigné par un identifiant de candidat (« c3 ») ou de région (« region:ciel »). */
  async resolveMask(ref: string, scene: Scene, d: Drawing): Promise<Mask> {
    if (ref.startsWith('region:')) {
      const r = scene.regions.find((x) => x.id === ref.slice(7));
      const m = r && (await this.regionMask(r, d));
      if (!m) throw new Error(`Région sans masque : "${ref.slice(7)}"`);
      return m;
    }
    return this.session.candidate(ref).mask;
  }
}

/** Vue centrée sur un masque, avec une marge, pour juger un candidat. */
async function candidateView(d: Drawing, overlays: Overlay[], focus: Box | null, maxSide = 1000): Promise<Buffer> {
  let box: Box | undefined;
  if (focus) {
    const side = Math.max(focus.x1 - focus.x0, focus.y1 - focus.y0);
    box = expandBox(focus, Math.max(side * 0.15, Math.max(d.width, d.height) * 0.04), d.width, d.height);
  }
  return renderView(d, { box, overlays, maxSide });
}

function describe(c: Candidate, d: Drawing, ws: Workspace) {
  return {
    id: c.id,
    source: c.source,
    areaPct: Math.round((c.area / (d.width * d.height)) * 10000) / 100,
    box: c.box && ws.session.toNBox(c.box),
    ...(c.score !== undefined ? { samScore: Math.round(c.score * 100) / 100 } : {}),
  };
}

export function registerVisionTools(server: McpServer, bridge: BridgeClient): void {
  const ws = new Workspace(bridge);

  server.registerTool(
    'import_drawing',
    {
      description:
        "Importe un dessin (PNG, JPEG, WebP, TIFF...) et crée un projet : copie normalisée du dessin, scène neuve chargée dans l'application. " +
        'Analyse aussitôt le trait et renvoie une vue des zones fermées numérotées (A1, A2...) avec une grille de coordonnées.',
      inputSchema: {
        source: z.string().describe('Chemin absolu du fichier image'),
        dir: z.string().optional().describe('Dossier du projet (défaut : à côté de la source, suffixe -projekt)'),
        name: z.string().optional(),
        overwrite: z.boolean().optional().describe('Écraser un projet existant dans ce dossier'),
      },
    },
    ({ source, dir, name, overwrite }) =>
      run(async () => {
        const src = resolve(source);
        if (!existsSync(src)) throw new Error(`Fichier introuvable : ${src}`);
        const base = basename(src, extname(src));
        const projectDir = resolve(dir ?? join(dirname(src), `${base}-projekt`));
        const scenePath = join(projectDir, SCENE_FILE);
        if (existsSync(scenePath) && !overwrite)
          throw new Error(`Un projet existe déjà dans ${projectDir}. Ouvre-le avec load_scene, ou passe overwrite: true.`);

        await mkdir(projectDir, { recursive: true });
        const print = join(projectDir, 'print.png');
        await sharp(src).flatten({ background: '#ffffff' }).toColourspace('srgb').png().toFile(print);

        const scene = createScene(name ?? base);
        scene.assets.print = 'print.png';
        await writeFile(scenePath, JSON.stringify(scene, null, 2));
        await bridge.call('load_scene', { path: scenePath });

        const d = await ws.session.open(print);
        const areas = ws.session.findAreas({ minAreaPct: 0.15, limit: 40 });
        const overlays = areas.map((a, i) => ({ mask: ws.session.areaMask([a.id]).mask, color: distinctColor(i), label: a.id }));
        const view = await renderView(d, { overlays, maxSide: 1400 });
        const inkPct = Math.round((countMask(d.ink) / (d.width * d.height)) * 1000) / 10;

        return {
          content: [
            text({
              project: projectDir,
              size: `${d.width}x${d.height}`,
              inkCoverage: `${inkPct} %`,
              areas,
              next: [
                'Repère les grandes zones (ciel, eau, bâtiments, cadres...) sur la vue.',
                "Les zones fermées utiles s'affectent directement : segment { method: 'areas', areas: [...] }.",
                "Les zones hachurées (eau, murs) et les objets : segment { method: 'sam', box, points } ou 'polygon'.",
                'Vérifie chaque candidat, retouche avec edit_candidate, puis assign_region.',
              ],
            }).content[0]!,
            image(view),
          ],
        };
      }),
  );

  server.registerTool(
    'view_drawing',
    {
      description:
        "Affiche le dessin (ou une partie zoomée) avec une grille de coordonnées normalisées. Peut superposer les régions existantes ou des candidats. " +
        'Zoomer avant de donner des coordonnées précises.',
      inputSchema: {
        box: NBoxSchema.optional(),
        overlay: z.enum(['none', 'regions', 'candidates']).optional(),
        candidates: z.array(z.string()).optional().describe('Candidats à superposer (avec overlay: candidates)'),
        base: z.enum(['drawing', 'ink']).optional().describe("'ink' montre le trait tel que l'analyse le voit"),
        maxSide: z.number().int().min(400).max(2000).optional(),
      },
    },
    ({ box, overlay, candidates, base, maxSide }) =>
      run(async () => {
        const { scene, d } = await ws.ensure();
        let overlays: Overlay[] = [];
        if (overlay === 'regions') overlays = await ws.regionOverlays(scene, d);
        if (overlay === 'candidates')
          overlays = (candidates ?? []).map((id, i) => ({ mask: ws.session.candidate(id).mask, color: distinctColor(i), label: id }));
        const view = await renderView(d, { box: box && ws.session.toPxBox(box), overlays, base, maxSide: maxSide ?? 1400 });
        return { content: [image(view)] };
      }),
  );

  server.registerTool(
    'find_areas',
    {
      description:
        "Détecte les zones fermées du dessin (ce qu'un pot de peinture remplirait) et les numérote A1, A2... " +
        "Idéal pour le ciel, les cadres, les voiles, les lettres. Les zones hachurées éclatent en petits morceaux : utiliser SAM ou un polygone.",
      inputSchema: {
        box: NBoxSchema.optional().describe('Limiter aux zones dont le centre est dans cette boîte'),
        minAreaPct: z.number().min(0).max(100).optional().describe('Aire minimale en % du dessin (défaut 0.05)'),
        gap: z.number().int().min(0).max(8).optional().describe('Brèches du trait bouchées, en px (défaut 2)'),
        limit: z.number().int().min(1).max(80).optional(),
      },
    },
    ({ box, minAreaPct, gap, limit }) =>
      run(async () => {
        const { d } = await ws.ensure();
        const areas = ws.session.findAreas({ box, minAreaPct, gap, limit });
        const overlays = areas.map((a, i) => ({ mask: ws.session.areaMask([a.id]).mask, color: distinctColor(i), label: a.id }));
        const view = await renderView(d, { box: box && ws.session.toPxBox(box), overlays, maxSide: 1400 });
        return { content: [text({ areas }).content[0]!, image(view)] };
      }),
  );

  server.registerTool(
    'segment',
    {
      description:
        'Crée un masque candidat. Méthodes : ' +
        "'areas' (union de zones de find_areas), 'fill' (pot de peinture depuis des points), " +
        "'sam' (segmentation par IA depuis une boîte et/ou des points, 3 variantes), 'polygon' (contour approximatif), 'box' (rectangle exact). " +
        "Par défaut le résultat est recalé sur le trait du dessin (snap), sauf pour 'box'. Renvoie une vue zoomée du candidat.",
      inputSchema: {
        method: z.enum(['areas', 'fill', 'sam', 'polygon', 'box']),
        areas: z.array(z.string()).optional().describe("Identifiants A1, A2... (méthode 'areas')"),
        box: NBoxSchema.optional().describe("Boîte englobante (méthodes 'sam' et 'box')"),
        points: z
          .array(z.object({ at: NPointSchema, positive: z.boolean().default(true) }))
          .optional()
          .describe("Points d'appui ('sam' : positive=false exclut ; 'fill' : points de départ)"),
        polygon: z.array(NPointSchema).min(3).optional().describe("Sommets du contour ('polygon')"),
        snap: z.boolean().optional().describe('Recaler sur le trait (défaut : oui, sauf box)'),
        minCoverage: z.number().min(0.05).max(0.95).optional().describe('Seuil de vote du recalage (défaut 0.5)'),
        leash: z.number().min(0).max(0.2).optional().describe('Débordement max du recalage, part du grand côté (défaut 0.02)'),
      },
    },
    (args) =>
      run(async () => {
        const { d } = await ws.ensure();
        const s = ws.session;
        const snapOpts = { minCoverage: args.minCoverage, leash: args.leash };
        const doSnap = args.snap ?? args.method !== 'box';
        const roughs: { mask: Mask; source: string; score?: number }[] = [];

        switch (args.method) {
          case 'areas': {
            if (!args.areas?.length) throw new Error("La méthode 'areas' demande la liste des zones");
            roughs.push({ mask: s.areaMask(args.areas).mask, source: `zones ${args.areas.join('+')}` });
            break;
          }
          case 'fill': {
            if (!args.points?.length) throw new Error("La méthode 'fill' demande au moins un point");
            roughs.push({ mask: s.fillAt(args.points.map((p) => p.at)), source: 'remplissage' });
            break;
          }
          case 'polygon':
            if (!args.polygon) throw new Error("La méthode 'polygon' demande un polygone");
            roughs.push({ mask: s.polygon(args.polygon as NPoint[]), source: 'polygone' });
            break;
          case 'box':
            if (!args.box) throw new Error("La méthode 'box' demande une boîte");
            roughs.push({ mask: s.box(args.box), source: 'rectangle' });
            break;
          case 'sam': {
            if (!args.box && !args.points?.length) throw new Error("La méthode 'sam' demande une boîte ou des points");
            const res = await s.samSegment(args.box as NBox | undefined, (args.points ?? []).map((p) => ({ at: p.at as NPoint, positive: p.positive })));
            res.masks.forEach((m, k) => roughs.push({ mask: m, source: `sam variante ${k + 1}`, score: res.scores[k] }));
            roughs.sort((a, b) => (b.score ?? 0) - (a.score ?? 0));
            break;
          }
        }

        const created = roughs.map((r) => {
          const m = doSnap ? s.snap(r.mask, 1, snapOpts) : r.mask;
          return { c: s.addCandidate(m, doSnap ? `${r.source}, recalé` : r.source, r.score), rough: r.mask };
        });
        const best = created[0]!;
        if (!best.c.area) throw new Error('Masque vide : vérifie les coordonnées (vue zoomée avec view_drawing)');

        const overlays: Overlay[] = [{ mask: best.c.mask, color: [235, 0, 130], fill: 0.4, label: best.c.id }];
        if (doSnap) overlays.unshift({ mask: best.rough, color: [0, 150, 255], fill: 0.08 });
        const view = await candidateView(d, overlays, best.c.box ?? boundingBox(best.rough));
        return {
          content: [
            text({
              candidates: created.map((x) => describe(x.c, d, ws)),
              shown: `${best.c.id} en rose${doSnap ? ', sélection brute en bleu' : ''}`,
              hint:
                created.length > 1
                  ? `Autres variantes : view_drawing { overlay: 'candidates', candidates: [${created.slice(1).map((x) => `"${x.c.id}"`).join(', ')}] }`
                  : undefined,
            }).content[0]!,
            image(view),
          ],
        };
      }),
  );

  server.registerTool(
    'edit_candidate',
    {
      description:
        "Retouche un candidat et crée un nouveau candidat : grow/shrink (rayon px), smooth, fill_holes, " +
        "ou union/subtract/intersect avec un autre candidat (« c4 ») ou une région existante (« region:ciel »).",
      inputSchema: {
        id: z.string(),
        op: z.enum(['grow', 'shrink', 'smooth', 'fill_holes', 'union', 'subtract', 'intersect']),
        radius: z.number().int().min(1).max(60).optional(),
        with: z.string().optional(),
      },
    },
    ({ id, op, radius, with: other }) =>
      run(async () => {
        const { scene, d } = await ws.ensure();
        const base = ws.session.candidate(id);
        const otherMask = other ? await ws.resolveMask(other, scene, d) : undefined;
        const m = ws.session.edit(base.mask, op as EditOp, radius ?? 3, otherMask);
        const c = ws.session.addCandidate(m, `${id} ${op}${other ? ` ${other}` : ''}${radius ? ` r=${radius}` : ''}`);
        const view = await candidateView(d, [{ mask: c.mask, color: [235, 0, 130], fill: 0.4, label: c.id }], c.box);
        return { content: [text(describe(c, d, ws)).content[0]!, image(view)] };
      }),
  );

  server.registerTool(
    'assign_region',
    {
      description:
        "Affecte un ou plusieurs candidats (réunis) à une région, créée si besoin. mode : replace (défaut), add, subtract. " +
        "Écrit masks/<id>.png (retouchable à la main), recompose la carte d'index, met à jour l'application et enregistre la scène. " +
        "Les régions sont empilées dans l'ordre de création : la plus récente l'emporte où elles se chevauchent.",
      inputSchema: {
        candidates: z.array(z.string()).min(1),
        region: z.string().describe('Identifiant (créé à partir du nom si absent) ou région existante'),
        name: z.string().optional(),
        color: z.string().regex(/^#[0-9a-fA-F]{6}$/).optional(),
        mode: z.enum(['replace', 'add', 'subtract']).optional(),
      },
    },
    ({ candidates, region, name, color, mode }) =>
      run(async () => {
        const { scene, d, dir } = await ws.ensure();
        const id = slug(region);
        let mask = candidates.map((c) => ws.session.candidate(c).mask).reduce((a, b) => union(a, b));
        const existing = scene.regions.find((r) => r.id === id);
        const previous = existing ? await ws.regionMask(existing, d) : null;
        if (mode === 'add' && previous) mask = union(previous, mask);
        if (mode === 'subtract') mask = previous ? subtract(previous, mask) : createMask(d.width, d.height);

        const file = regionMaskPath(dir, id);
        await saveMask(file, mask);

        const used = new Set(scene.regions.map((r) => r.index));
        let index = existing?.index ?? 1;
        while (!existing && used.has(index)) index++;
        const next: Region = {
          id,
          name: name ?? existing?.name ?? region,
          index,
          color: color ?? existing?.color ?? toHex(distinctColor(scene.regions.length + 3)),
          opacity: existing?.opacity ?? 1,
          enabled: existing?.enabled ?? true,
          source: existing?.source ?? 'color',
          fit: existing?.fit ?? 'cover',
          media: existing?.media,
          mask: file,
        };
        const updated = await ws.commit(scene, [{ op: 'upsert_region', region: next }], d, dir);
        const view = await renderView(d, { overlays: await ws.regionOverlays(updated, d), maxSide: 1200 });
        return {
          content: [
            text({
              region: { id, name: next.name, index, color: next.color, areaPct: Math.round((countMask(mask) / (d.width * d.height)) * 10000) / 100 },
              maskFile: file,
              regions: updated.regions.length,
            }).content[0]!,
            image(view),
          ],
        };
      }),
  );

  server.registerTool(
    'remove_region',
    {
      description: "Supprime une région (et ses effets orphelins), puis recompose la carte d'index. Le fichier de masque est conservé sur disque.",
      inputSchema: { id: z.string() },
    },
    ({ id }) =>
      run(async () => {
        const scene = await bridge.call('get_scene', {});
        if (!scene.assets.print) return summary(await bridge.call('apply_ops', { ops: [{ op: 'remove_region', id }] }));
        const { d, dir } = await ws.ensure();
        return summary(await ws.commit(scene, [{ op: 'remove_region', id }], d, dir));
      }),
  );

  server.registerTool(
    'rebuild_mask',
    {
      description:
        "Relit les masques des régions sur disque (après une retouche à la main dans Krita, GIMP...) et recompose la carte d'index de l'application.",
      inputSchema: {},
    },
    () =>
      run(async () => {
        const { scene, d, dir } = await ws.ensure();
        const updated = await ws.commit(scene, [], d, dir);
        const view = await renderView(d, { overlays: await ws.regionOverlays(updated, d), maxSide: 1200 });
        return { content: [text(`${updated.regions.filter((r) => r.mask).length} masques recomposés`).content[0]!, image(view)] };
      }),
  );
}
