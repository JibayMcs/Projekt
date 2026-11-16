import type { SceneOp } from './ops.ts';
import type { EffectModule } from './effects.ts';
import type { Scene } from './scene.ts';

/** Port local du pont entre le serveur MCP et l'application. */
export const BRIDGE_DEFAULT_PORT = 47800;

/** Requêtes que le serveur MCP (ou tout autre client) peut envoyer à l'application. */
export interface BridgeMethods {
  get_scene: { params: Record<string, never>; result: Scene };
  apply_ops: { params: { ops: SceneOp[] }; result: Scene };
  undo: { params: Record<string, never>; result: { done: boolean; scene: Scene } };
  redo: { params: Record<string, never>; result: { done: boolean; scene: Scene } };
  save_scene: { params: { path?: string }; result: { path: string } };
  load_scene: { params: { path: string }; result: Scene };
  /** Capture PNG (base64) de l'aperçu, pour que l'IA voie le résultat. */
  snapshot: { params: { width?: number }; result: { mimeType: 'image/png'; data: string } };
  /** Capture d'une fenêtre entière de l'application, interface comprise. */
  capture_window: { params: { window: 'console' | 'projector' }; result: { mimeType: 'image/png'; data: string } };
  /** Modules d'effets : intégrés et ajoutés (avec leur GLSL), et erreurs de chargement des fichiers. */
  get_effects: { params: Record<string, never>; result: { modules: (EffectModule & { builtin: boolean })[]; errors: string[]; folder: string } };
  /** Ajoute ou remplace un module d'effet utilisateur (vérifié par compilation avant d'être enregistré). */
  save_effect_module: { params: { module: unknown }; result: { type: string; file: string } };
  remove_effect_module: { params: { type: string }; result: { removed: boolean } };
  /** Développement uniquement (PROJEKT_DEBUG=1) : exécute du JavaScript dans la console. */
  debug_eval: { params: { code: string }; result: unknown };
}

export type BridgeMethod = keyof BridgeMethods;

export interface BridgeRequest<M extends BridgeMethod = BridgeMethod> {
  id: number;
  method: M;
  params: BridgeMethods[M]['params'];
}

export type BridgeResponse =
  | { id: number; result: unknown }
  | { id: number; error: { message: string } };
