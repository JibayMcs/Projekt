/**
 * Fenêtre cachée de l'export du clip : rend la capture image par image et envoie les pixels au
 * processus principal (qui les passe à ffmpeg). Voir main/export.ts.
 */
import { CaptureReplayer, setUserEffects, SILENCE, type Scene } from '@projekt/core';
import { ProjektRenderer } from '@projekt/render';
import type { ExportApi } from '../../preload/export.ts';

const api = (window as unknown as { projektExport: ExportApi }).projektExport;
const ASSET_TIMEOUT_MS = 20_000;

/**
 * Le moteur charge dessin, masque et images en tâche de fond, sans promesse de fin : on surveille
 * ses textures pour ne rendre la première image (ou celle qui suit un changement de scène) qu'une
 * fois tout chargé. Lecture seule de champs internes, sans rien modifier au moteur.
 */
interface RendererInternals {
  compositeMat: { uniforms: Record<string, { value: unknown }> };
  media: Map<string, { texture: { image?: unknown }; video?: HTMLVideoElement }>;
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function waitFor(ready: () => boolean, what: string): Promise<void> {
  const until = performance.now() + ASSET_TIMEOUT_MS;
  while (!ready()) {
    if (performance.now() > until) {
      api.warn(`${what} pas chargé après ${ASSET_TIMEOUT_MS / 1000} s, rendu sans`);
      return;
    }
    await sleep(20);
  }
}

const assetKey = (path: string | undefined, rev: number) => (path ? `${path}?v=${rev}` : undefined);

async function run(): Promise<void> {
  const job = await api.job();
  setUserEffects(job.modules);
  const canvas = document.querySelector<HTMLCanvasElement>('#out')!;
  const renderer = new ProjektRenderer(canvas, { mode: 'projector', resolveAsset: api.assetUrl });
  const gl = renderer.gl.getContext();
  const maxSize = Math.min(renderer.gl.capabilities.maxTextureSize, gl.getParameter(gl.MAX_RENDERBUFFER_SIZE) as number);
  if (job.width > maxSize || job.height > maxSize) throw new Error(`taille ${job.width}x${job.height} au-delà de la limite de la carte graphique (${maxSize})`);
  const internals = renderer as unknown as RendererInternals;
  const u = internals.compositeMat.uniforms;

  let shown: Scene | null = null;
  const warnedVideo = new Set<string>();
  const showScene = async (scene: Scene) => {
    const rev = scene.assets.revision;
    const printChanged = assetKey(scene.assets.print, rev) !== (shown && assetKey(shown.assets.print, shown.assets.revision));
    const maskChanged = assetKey(scene.assets.mask, rev) !== (shown && assetKey(shown.assets.mask, shown.assets.revision));
    const prevPrint = u.uPrint!.value;
    const prevMask = u.uMask!.value;
    renderer.setScene(scene);
    shown = scene;
    if (scene.assets.print && printChanged) await waitFor(() => u.uPrint!.value !== prevPrint && u.uHasPrint!.value === true, 'Dessin');
    if (scene.assets.mask && maskChanged) await waitFor(() => u.uMask!.value !== prevMask && u.uHasMask!.value === true, 'Masque');
    // Un premier rendu lance le chargement des médias des régions (et compile le shader).
    renderer.renderFrame(16, 16, false);
    await waitFor(() => [...internals.media.values()].every((m) => m.video || m.texture.image !== undefined), 'Image de région');
    for (const r of scene.regions)
      if (r.enabled && r.source === 'media' && r.media && /\.(mp4|webm|mov|m4v|ogv)$/i.test(r.media) && !warnedVideo.has(r.media)) {
        warnedVideo.add(r.media);
        api.warn(`la vidéo ${r.media} est lue en temps réel : elle n'est pas calée sur le clip`);
      }
  };

  const replayer = new CaptureReplayer(job.events);
  const events = job.events;
  let control = 0;
  renderer.setBlack(0);
  await showScene(job.scene);

  let pending: Promise<boolean> | null = null;
  for (let i = 0; i < job.frames; i++) {
    const t = i / job.fps;
    // Commandes du Master rejouées à leur instant : changement de scène et fondu au noir.
    while (control < events.length && events[control]!.t <= t) {
      const e = events[control++]!;
      if (e.address !== '/projekt/control') continue;
      const [action, value] = e.args;
      if (action === 'black' && typeof value === 'number') renderer.setBlack(value);
      else if (action === 'scene' && typeof value === 'number') {
        const next = job.scenes[String(value)];
        if (next) await showScene(next);
      }
    }
    renderer.setLink(replayer.stateAt(t));
    renderer.setAudio(job.audio[i] ?? SILENCE);
    renderer.setManualClock(t);
    // Lignes dans l'ordre d'OpenGL (de bas en haut) : ffmpeg les retourne, sans copie ici.
    const pixels = renderer.renderFrame(job.width, job.height, false);
    // Une seule image d'avance : on attend que la précédente soit acceptée par ffmpeg.
    if (pending && !(await pending)) return;
    pending = api.frame(i, pixels);
  }
  await pending;
}

run().catch((e: unknown) => api.fail(e instanceof Error ? e.message : String(e)));
