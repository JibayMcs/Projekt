import { AudioAnalyzer } from '@projekt/audio';
import { allEffects, setUserEffects, SILENCE, userEffects, type Scene, type SceneOp } from '@projekt/core';
import { ProjektRenderer } from '@projekt/render';
import { api } from '../shared/api.ts';
import { CalibrationEditor } from './calibration.ts';
import { LayerEditor } from './layers.ts';
import { h } from './dom.ts';
import { LinkHub } from './link.ts';
import { renderPanel, type PanelContext } from './panel.ts';

const $ = <T extends Element>(sel: string) => document.querySelector<T>(sel)!;

// Les effets ajoutés par l'utilisateur doivent être connus avant de construire les shaders.
setUserEffects((await api.getEffectModules()).modules);

// --- Aperçu -----------------------------------------------------------------

const canvas = $<HTMLCanvasElement>('#preview');
const wrap = $<HTMLElement>('#preview-wrap');
const renderer = new ProjektRenderer(canvas, { mode: 'preview', resolveAsset: api.assetUrl });
let aspect = 16 / 10;

function fitPreview(): void {
  const { clientWidth: w, clientHeight: h } = wrap;
  const width = Math.min(w, h * aspect);
  const height = width / aspect;
  canvas.style.width = `${width}px`;
  canvas.style.height = `${height}px`;
  renderer.resize(Math.round(width), Math.round(height));
}
renderer.onDrawingSize((w, h) => {
  aspect = w / h;
  fitPreview();
});
new ResizeObserver(fitPreview).observe(wrap);

// Vérification d'un module candidat : on compile avec lui, puis on revient à l'état courant.
api.onEffectCheck(({ modules }) => {
  const current = userEffects();
  setUserEffects(modules);
  try {
    return renderer.checkModules(allEffects());
  } finally {
    setUserEffects(current);
  }
});

api.onSnapshotRequest(({ width }) => {
  const full = renderer.snapshot();
  if (!width || width >= canvas.width) return full;
  // Réduction pour limiter la taille de l'image envoyée à l'IA.
  // Le tampon WebGL est encore valide : on est dans la même tâche que le rendu.
  const c = document.createElement('canvas');
  c.width = width;
  c.height = Math.round((width * canvas.height) / canvas.width);
  c.getContext('2d')!.drawImage(canvas, 0, 0, c.width, c.height);
  return c.toDataURL('image/png');
});

// --- Audio ------------------------------------------------------------------

const analyzer = new AudioAnalyzer();
const audioEl = new Audio();
audioEl.loop = true;
const meterNames = ['bass', 'mid', 'high', 'onset'] as const;
const meterBars = Object.fromEntries(meterNames.map((n) => [n, h('div')])) as unknown as Record<(typeof meterNames)[number], HTMLElement>;
const meters = h(
  'div',
  {},
  ...meterNames.map((n) =>
    h('div', { class: 'row' }, h('label', {}, { bass: 'Basses', mid: 'Médiums', high: 'Aigus', onset: 'Attaques' }[n]), h('div', { class: 'meter' }, meterBars[n])),
  ),
);

const audio: PanelContext['audio'] = {
  meters,
  useMicrophone: () => void analyzer.useMicrophone().catch((e) => console.error('Micro indisponible', e)),
  useFile: async () => {
    const path = await api.pickFile('audio');
    if (!path) return;
    audioEl.src = api.assetUrl(path);
    await analyzer.useElement(audioEl);
  },
  stop: () => {
    analyzer.stop();
    audioEl.pause();
  },
};

// --- Scène et panneau -------------------------------------------------------

let scene: Scene = await api.getScene();
const panel = $<HTMLElement>('#panel');

const apply = (ops: SceneOp[], coalesceKey?: string) => {
  api.apply(ops, coalesceKey).catch((e: Error) => console.error(e.message));
};
const link = new LinkHub();
const ctx: PanelContext = { apply, audio, link };

// Reconstruire le panneau pendant qu'on manipule un curseur casserait le geste :
// on attend la fin de l'interaction.
let interacting = false;
let dirty = false;
panel.addEventListener('pointerdown', () => (interacting = true));
window.addEventListener('pointerup', () => {
  interacting = false;
  if (dirty) refreshPanel();
});
function refreshPanel(): void {
  const focused = document.activeElement;
  if (interacting || (focused instanceof HTMLInputElement && focused.type === 'text' && panel.contains(focused))) {
    dirty = true;
    return;
  }
  dirty = false;
  renderPanel(panel, scene, ctx);
}

const calibration = new CalibrationEditor($('#calib-area'), apply);
const calibrationTab = $<HTMLElement>('#calibration');
const layersTab = $<HTMLElement>('#layers');
const layers = new LayerEditor(layersTab, {
  apply,
  onPatch: (x, y, w, hh, data) => {
    renderer.patchIndexMap(x, y, w, hh, data);
    calibration.renderer.patchIndexMap(x, y, w, hh, data);
  },
  onReplace: (m) => {
    renderer.setIndexMap(m);
    calibration.renderer.setIndexMap(m);
  },
});
const toggleOutput = (key: 'testPattern' | 'showPrint', v: boolean) => apply([{ op: 'set_output', output: { [key]: v } }]);
function renderCalibToolbar(): void {
  $('#calib-toolbar').replaceChildren(calibration.toolbar(scene, toggleOutput, renderCalibToolbar));
}

function onScene(next: Scene): void {
  scene = next;
  $('#scene-name').textContent = scene.name;
  renderer.setScene(scene);
  calibration.setScene(scene);
  layers.setScene(scene);
  renderCalibToolbar();
  refreshPanel();
}
onScene(scene);
api.onScene(onScene);
api.onLink((state) => {
  renderer.setLink(state);
  link.setState(state);
});
api.onBlack((v) => renderer.setBlack(v));
void api.getBlack().then((v) => renderer.setBlack(v));
api.onEffectModules((modules) => {
  setUserEffects(modules);
  refreshPanel();
});

// --- En-tête, onglets, raccourcis -------------------------------------------

const actions: Record<string, () => unknown> = {
  new: () => api.newScene(),
  open: () => api.open(),
  save: () => api.save(false),
  'save-as': () => api.save(true),
  // Dans l'onglet Calques, annuler porte sur la peinture.
  undo: () => (layersTab.hidden ? api.undo() : layers.undo()),
  redo: () => (layersTab.hidden ? api.redo() : layers.redo()),
};
document.querySelectorAll<HTMLButtonElement>('header [data-action]').forEach((b) => {
  b.addEventListener('click', () => void actions[b.dataset.action!]?.());
});

document.querySelectorAll<HTMLButtonElement>('[data-tab]').forEach((b) => {
  b.addEventListener('click', () => {
    document.querySelectorAll('[data-tab]').forEach((x) => x.classList.toggle('active', x === b));
    wrap.hidden = b.dataset.tab !== 'preview';
    calibrationTab.hidden = b.dataset.tab !== 'calibration';
    layersTab.hidden = b.dataset.tab !== 'layers';
    layers.setActive(!layersTab.hidden);
    if (!wrap.hidden) fitPreview();
  });
});

window.addEventListener('keydown', (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.target instanceof HTMLInputElement) return;
  const k = e.key.toLowerCase();
  if (k === 'z') void (e.shiftKey ? api.redo() : api.undo());
  else if (k === 's') void api.save(e.shiftKey);
  else return;
  e.preventDefault();
});

// --- Boucle -----------------------------------------------------------------

let wasActive = false;
const loop = () => {
  const frame = analyzer.active ? analyzer.read() : SILENCE;
  if (analyzer.active || wasActive) api.sendAudio(frame);
  wasActive = analyzer.active;
  renderer.setAudio(frame);
  calibration.renderer.setAudio(frame);
  for (const n of meterNames) meterBars[n].style.width = `${frame[n] * 100}%`;
  link.tick();
  if (!wrap.hidden) renderer.render();
  if (!calibrationTab.hidden) calibration.render();
  requestAnimationFrame(loop);
};
loop();
