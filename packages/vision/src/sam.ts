import { homedir } from 'node:os';
import { join } from 'node:path';
import { createMask, expandBox, type Box, type Mask } from './bitmap.ts';
import type { Drawing } from './lineart.ts';

/**
 * Segmentation par SAM (Segment Anything), exécutée localement via transformers.js.
 * Sur un dessin au trait, SAM donne une silhouette approximative : le résultat doit
 * ensuite être recalé sur le trait (voir snap.ts).
 *
 * Le dessin est trop dense pour être traité d'un bloc à 1024 px : on travaille sur un
 * recadrage autour de la boîte demandée, à bien meilleure résolution.
 */

export const DEFAULT_SAM_MODEL = process.env.PROJEKT_SAM_MODEL ?? 'Xenova/sam-vit-base';

export interface SamPrompt {
  box?: Box;
  /** Points en pixels ; `positive: false` exclut la zone sous le point. */
  points?: { x: number; y: number; positive: boolean }[];
}

export interface SamResult {
  masks: Mask[];
  scores: number[];
}

type Transformers = typeof import('@huggingface/transformers');

interface Loaded {
  tf: Transformers;
  // Types volontairement lâches : l'API de transformers.js est dynamique.
  model: any;
  processor: any;
}

export class SamSegmenter {
  private loaded: Promise<Loaded> | null = null;
  private readonly cache = new Map<string, any>();
  private readonly modelId: string;

  constructor(modelId = DEFAULT_SAM_MODEL) {
    this.modelId = modelId;
  }

  private load(): Promise<Loaded> {
    this.loaded ??= (async () => {
      let tf: Transformers;
      try {
        tf = await import('@huggingface/transformers');
      } catch {
        throw new Error('SAM indisponible : le paquet @huggingface/transformers n\'est pas installé');
      }
      tf.env.cacheDir = process.env.PROJEKT_MODELS_DIR ?? join(homedir(), '.cache', 'projekt', 'models');
      const model = await tf.SamModel.from_pretrained(this.modelId, { dtype: 'fp32' });
      const processor = await tf.AutoProcessor.from_pretrained(this.modelId);
      return { tf, model, processor };
    })();
    this.loaded.catch(() => (this.loaded = null));
    return this.loaded;
  }

  async segment(d: Drawing, prompt: SamPrompt): Promise<SamResult> {
    const { tf, model, processor } = await this.load();
    const area = cropFor(d, prompt);
    const cw = area.x1 - area.x0, ch = area.y1 - area.y0;

    const rgb = new Uint8ClampedArray(cw * ch * 3);
    for (let y = 0; y < ch; y++)
      rgb.set(d.rgb.subarray(((area.y0 + y) * d.width + area.x0) * 3, ((area.y0 + y) * d.width + area.x1) * 3), y * cw * 3);
    const image = new tf.RawImage(rgb, cw, ch, 3);

    // Convention des exports ONNX de SAM : une boîte = deux points étiquetés 2 et 3.
    const pts: number[][] = [];
    const labels: number[] = [];
    if (prompt.box) {
      pts.push([prompt.box.x0 - area.x0, prompt.box.y0 - area.y0], [prompt.box.x1 - area.x0, prompt.box.y1 - area.y0]);
      labels.push(2, 3);
    }
    for (const p of prompt.points ?? []) {
      pts.push([p.x - area.x0, p.y - area.y0]);
      labels.push(p.positive ? 1 : 0);
    }
    if (!pts.length) throw new Error('SAM a besoin d\'une boîte ou d\'au moins un point');

    const inputs = await processor(image, { input_points: [[pts]], input_labels: [[labels]] });
    const key = `${d.path}:${area.x0},${area.y0},${area.x1},${area.y1}`;
    let embeddings = this.cache.get(key);
    if (!embeddings) {
      embeddings = await model.get_image_embeddings(inputs);
      this.cache.set(key, embeddings);
      if (this.cache.size > 6) this.cache.delete(this.cache.keys().next().value!);
    }
    const out = await model({ ...embeddings, input_points: inputs.input_points, input_labels: inputs.input_labels });
    const [masks] = await processor.post_process_masks(out.pred_masks, inputs.original_sizes, inputs.reshaped_input_sizes);
    const [, n, mh, mw] = masks.dims as number[];
    const scores = Array.from(out.iou_scores.data as Float32Array);

    const result: Mask[] = [];
    for (let k = 0; k < n!; k++) {
      const m = createMask(d.width, d.height);
      const src = masks.data as Uint8Array;
      for (let y = 0; y < mh!; y++)
        for (let x = 0; x < mw!; x++) m.data[(area.y0 + y) * d.width + area.x0 + x] = src[k * mw! * mh! + y * mw! + x] ? 1 : 0;
      result.push(m);
    }
    return { masks: result, scores };
  }
}

/** Zone de travail : la boîte élargie de 15 %, ou un carré autour des points. */
function cropFor(d: Drawing, prompt: SamPrompt): Box {
  if (prompt.box) {
    const b = prompt.box;
    const margin = Math.max(b.x1 - b.x0, b.y1 - b.y0) * 0.15;
    return expandBox(b, margin, d.width, d.height);
  }
  const pts = prompt.points ?? [];
  const cx = pts.reduce((s, p) => s + p.x, 0) / pts.length;
  const cy = pts.reduce((s, p) => s + p.y, 0) / pts.length;
  const half = Math.max(512, Math.max(d.width, d.height) * 0.18);
  return expandBox({ x0: cx, y0: cy, x1: cx, y1: cy }, half, d.width, d.height);
}
