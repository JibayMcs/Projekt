/**
 * Interface d'export du clip MP4 (docs/projekt-link.md, « Export hors ligne »).
 * Bouchon : la tâche suivante remplace ces fonctions par l'export réel. Les appelants
 * (commandes du Master, console) n'ont pas à changer.
 */

export interface ExportParams {
  width: number;
  height: number;
  fps: number;
  /** Dossier de la capture à rendre ; défaut : la dernière capture. */
  captureDir?: string;
}

export interface ExportResult {
  ok: boolean;
  /** Message lisible, repris dans le status envoyé au Master. */
  message: string;
}

export const EXPORT_UNAVAILABLE = 'Export pas encore disponible';

type Listener = (progress: number, message: string) => void;
const listeners = new Set<Listener>();

/** Lance l'export de la dernière capture (ou de `captureDir`). */
export function startExport(_params: ExportParams): ExportResult {
  return { ok: false, message: EXPORT_UNAVAILABLE };
}

/** Arrête l'export en cours. */
export function cancelExport(): ExportResult {
  return { ok: false, message: EXPORT_UNAVAILABLE };
}

/** Avancement : -1 aucun export, 0 à 1 en cours. */
export function exportProgress(): number {
  return -1;
}

/** Abonnement aux changements d'avancement ou de message ; renvoie la fonction de désabonnement. */
export function onExportChange(cb: Listener): () => void {
  listeners.add(cb);
  return () => listeners.delete(cb);
}
