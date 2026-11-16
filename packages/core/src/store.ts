import { applyOps, type SceneOp } from './ops.ts';
import { createScene, parseScene, type Scene } from './scene.ts';

type Listener = (scene: Scene) => void;

const HISTORY_LIMIT = 200;
const COALESCE_MS = 1000;

/**
 * Détient la scène courante. Les lots d'opérations sont atomiques :
 * si une seule échoue, rien n'est appliqué. Chaque lot est annulable.
 */
export class SceneStore {
  private scene: Scene;
  private past: Scene[] = [];
  private future: Scene[] = [];
  private listeners = new Set<Listener>();
  private lastKey: string | undefined;
  private lastTime = 0;

  constructor(initial: Scene = createScene()) {
    this.scene = initial;
  }

  get(): Scene {
    return this.scene;
  }

  /**
   * `coalesceKey` regroupe les modifications continues (glisser un curseur, déplacer un coin)
   * en une seule entrée d'historique tant qu'elles se suivent de près.
   */
  apply(ops: SceneOp[], opts: { coalesceKey?: string } = {}): Scene {
    const next = applyOps(this.scene, ops);
    const now = Date.now();
    const coalesce =
      opts.coalesceKey !== undefined &&
      opts.coalesceKey === this.lastKey &&
      now - this.lastTime < COALESCE_MS &&
      this.past.length > 0;
    if (!coalesce) {
      this.past.push(this.scene);
      if (this.past.length > HISTORY_LIMIT) this.past.shift();
    }
    this.lastKey = opts.coalesceKey;
    this.lastTime = now;
    this.future = [];
    this.set(next);
    return next;
  }

  /** Remplace la scène entière (chargement de fichier). Vide l'historique. */
  load(data: unknown): Scene {
    const scene = parseScene(data);
    this.past = [];
    this.future = [];
    this.set(scene);
    return scene;
  }

  undo(): boolean {
    this.lastKey = undefined;
    const prev = this.past.pop();
    if (!prev) return false;
    this.future.push(this.scene);
    this.set(prev);
    return true;
  }

  redo(): boolean {
    const next = this.future.pop();
    if (!next) return false;
    this.past.push(this.scene);
    this.set(next);
    return true;
  }

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private set(scene: Scene): void {
    this.scene = scene;
    for (const l of this.listeners) l(scene);
  }
}
