import { app, BrowserWindow, dialog, ipcMain, Menu, net, protocol, screen } from 'electron';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { basename, dirname, extname, isAbsolute, join, relative, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { allEffects, createScene, SceneStore, type AudioFrame, type EffectModule, type Scene, type SceneOp } from '@projekt/core';
import { startBridge } from './bridge.ts';
import { startLinkReceiver, type LinkReceiver } from './link.ts';
import { EffectLibrary } from './effects.ts';
import { encodeGrayPng } from './png.ts';
import { CaptureManager } from './capture-manager.ts';
import { deleteCapture, listCaptures, type CaptureInfo } from './capture-writer.ts';
import { cancelExport, configureExport, exportProgress, onExportChange, onExportEnd, startExport, type ExportParams } from './export.ts';
import { DEFAULT_EXPORT } from './master.ts';
import { embeddedCandidates, parseExportSpec } from './ffmpeg.ts';
import { mapAssets, readSceneFile } from './scene-file.ts';
import { MasterController } from './master.ts';
import { readScenesTable, SCENE_NUMBERS, validSceneNumber, writeScenesTable, type ScenesTable } from './scenes-table.ts';

const ASSET_SCHEME = 'projekt-asset';
const AUTOSAVE_MS = 800;

protocol.registerSchemesAsPrivileged([
  // stream : nécessaire pour lire des vidéos depuis ce protocole.
  { scheme: ASSET_SCHEME, privileges: { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true, stream: true } },
]);

// Nom stable : le dossier de données devient ~/.config/Projekt (et non @projekt/app).
app.setName('Projekt');
// Instance séparée (tests, plusieurs projets en parallèle) : PROJEKT_USER_DATA=/autre/dossier.
if (process.env.PROJEKT_USER_DATA) app.setPath('userData', process.env.PROJEKT_USER_DATA);

const store = new SceneStore();
let scenePath: string | undefined;
let consoleWin: BrowserWindow | null = null;
let projectorWin: BrowserWindow | null = null;
let linkReceiver: LinkReceiver | null = null;
/** Fondu au noir de séance (commande du Master), non enregistré dans la scène. */
let blackValue = 0;
/** Dernier écran choisi pour la sortie projecteur. */
let projectorDisplayId: number | undefined;
let scenesTable: ScenesTable = {};
let captures: CaptureInfo[] = [];
/** Numéro de la table des scènes de la scène en cours (si elle a été chargée par numéro). */
let sceneNumber: number | undefined;

const autosavePath = () => join(app.getPath('userData'), 'current-scene.json');
const scenesTablePath = () => join(app.getPath('userData'), 'scenes-table.json');
const capturesRoot = () => join(app.getPath('userData'), 'captures');
/** PROJEKT_HIDE_WINDOWS=1 : fenêtres cachées (contrôle de bout en bout, aucun affichage). */
const hideWindows = process.env.PROJEKT_HIDE_WINDOWS === '1';

type Page = 'console' | 'projector' | 'export';

function rendererUrl(page: Page): { url?: string; file?: string } {
  const dev = process.env.ELECTRON_RENDERER_URL;
  return dev ? { url: `${dev}/${page}/index.html` } : { file: join(import.meta.dirname, `../renderer/${page}/index.html`) };
}

function load(win: BrowserWindow, page: Page): void {
  const target = rendererUrl(page);
  if (target.url) void win.loadURL(target.url);
  else void win.loadFile(target.file!);
}

/** Pas de barre de menus ; F12 ouvre les outils de développement. */
function devtoolsShortcut(win: BrowserWindow): void {
  // PROJEKT_DEBUG=1 : les messages des fenêtres arrivent dans le terminal.
  if (process.env.PROJEKT_DEBUG === '1')
    win.webContents.on('console-message', (e) => console.log(`[${win.getTitle()}] ${e.level}: ${e.message}`));
  win.webContents.on('before-input-event', (_e, input) => {
    if (input.type === 'keyDown' && input.key === 'F12') win.webContents.toggleDevTools();
  });
}

function webPreferences(extra: Electron.WebPreferences = {}): Electron.WebPreferences {
  return { preload: join(import.meta.dirname, '../preload/index.cjs'), sandbox: true, contextIsolation: true, ...extra };
}

/** Écran du projecteur : le premier écran qui n'est pas l'écran principal. */
function projectorDisplay(): Electron.Display | undefined {
  const primary = screen.getPrimaryDisplay();
  return screen.getAllDisplays().find((d) => d.id !== primary.id);
}

function createConsole(): void {
  consoleWin = new BrowserWindow({
    width: 1440,
    height: 900,
    title: 'Projekt',
    backgroundColor: '#15151a',
    show: !hideWindows,
    webPreferences: webPreferences(),
  });
  devtoolsShortcut(consoleWin);
  load(consoleWin, 'console');
  consoleWin.on('closed', () => {
    consoleWin = null;
    app.quit();
  });
}

function createProjector(displayId?: number): void {
  projectorWin?.destroy();
  projectorDisplayId = displayId ?? projectorDisplayId;
  displayId = projectorDisplayId;
  // PROJEKT_WINDOWED=1 : sortie dans une fenêtre, même si un projecteur est branché (tests).
  const display = process.env.PROJEKT_WINDOWED === '1'
    ? undefined
    : (screen.getAllDisplays().find((d) => d.id === displayId) ?? projectorDisplay());

  projectorWin = new BrowserWindow({
    title: 'Projekt - sortie',
    backgroundColor: '#000000',
    show: !hideWindows,
    frame: !display,
    autoHideMenuBar: true,
    ...(display
      ? { ...display.bounds, fullscreen: true }
      : { width: 960, height: 540 }),
    // La sortie ne doit jamais ralentir, même cachée ou recouverte.
    webPreferences: webPreferences({ backgroundThrottling: false }),
  });
  devtoolsShortcut(projectorWin);
  load(projectorWin, 'projector');
  // La console a besoin des proportions exactes de la sortie pour l'onglet Calage.
  const sendSize = () => consoleWin?.webContents.send('projector:size', projectorSize());
  projectorWin.on('resize', sendSize);
  projectorWin.webContents.on('did-finish-load', sendSize);
  projectorWin.on('closed', () => (projectorWin = null));
}

/**
 * Fenêtre cachée de l'export du clip. Elle ne charge que la page locale d'export, d'où l'absence
 * d'isolation de contexte : les pixels vont directement dans l'IPC (voir preload/export.ts).
 */
function createExportWindow(): BrowserWindow {
  const win = new BrowserWindow({
    show: false,
    width: 320,
    height: 180,
    title: 'Projekt - export',
    paintWhenInitiallyHidden: false,
    webPreferences: {
      preload: join(import.meta.dirname, '../preload/export.cjs'),
      sandbox: true,
      contextIsolation: false,
      nodeIntegration: false,
      backgroundThrottling: false,
    },
  });
  if (process.env.PROJEKT_DEBUG === '1')
    win.webContents.on('console-message', (e) => console.log(`[export] ${e.level}: ${e.message}`));
  load(win, 'export');
  return win;
}

/** Export demandé par la console : la capture `id` (nom de dossier), à la taille donnée. */
function exportCapture(id: string, p: Partial<ExportParams>): { ok: boolean; message: string } {
  const c = captures.find((x) => x.id === id);
  if (!c) return { ok: false, message: 'Capture introuvable' };
  if (captureManager.currentDir === c.dir) return { ok: false, message: 'Capture en cours : attendre la fin de l\'enregistrement' };
  const r = startExport({ ...DEFAULT_EXPORT, ...p, captureDir: c.dir });
  master.setMessage(r.message);
  return r;
}

function projectorSize(): { width: number; height: number } | null {
  if (!projectorWin) return null;
  const [width, height] = projectorWin.getContentSize() as [number, number];
  return { width, height };
}

function broadcast(channel: string, payload: unknown): void {
  for (const w of [consoleWin, projectorWin]) w?.webContents.send(channel, payload);
}

async function saveScene(path?: string): Promise<string> {
  const target = path ?? scenePath;
  if (!target) throw new Error('Aucun chemin de scène : précise un chemin');
  const dir = dirname(resolve(target));
  const portable = mapAssets(store.get(), (p) => {
    const rel = relative(dir, p);
    return rel.startsWith('..') || isAbsolute(rel) ? p : rel;
  });
  await writeFile(target, JSON.stringify(portable, null, 2));
  scenePath = target;
  return target;
}

async function loadScene(path: string): Promise<Scene> {
  sceneNumber = undefined;
  const scene = store.load(await readSceneFile(path));
  scenePath = path;
  return scene;
}

/**
 * Dossier où ranger masque et calques : celui de la scène, sinon un dossier
 * « <dessin>-projekt » à côté du dessin, sinon un dossier de travail.
 */
function projectDir(): string {
  if (scenePath) return dirname(scenePath);
  const print = store.get().assets.print;
  if (print) {
    const dir = dirname(print);
    return basename(dir).endsWith('-projekt') ? dir : join(dir, `${basename(print, extname(print))}-projekt`);
  }
  return join(app.getPath('userData'), 'feuilles', new Date().toISOString().slice(0, 19).replace(/[:T]/g, '-'));
}

interface IndexMapPayload {
  width: number;
  height: number;
  data: Uint8Array;
  /** Index des régions modifiées depuis le dernier enregistrement. */
  touched: number[];
}

/**
 * Enregistre la carte d'index peinte dans la console : mask.png pour le moteur,
 * et masks/<région>.png pour chaque région modifiée (retouchables, lus par le MCP).
 * Le chemin du masque ne change pas : les fenêtres gardent leur copie à jour sans recharger.
 */
async function saveIndexMap(p: IndexMapPayload): Promise<Scene> {
  const scene = store.get();
  const dir = scene.assets.mask && basename(scene.assets.mask) === 'mask.png' ? dirname(scene.assets.mask) : projectDir();
  await mkdir(join(dir, 'masks'), { recursive: true });
  const maskPath = join(dir, 'mask.png');
  await writeFile(maskPath, await encodeGrayPng(p.width, p.height, p.data));

  const ops: SceneOp[] = [];
  if (scene.assets.mask !== maskPath) ops.push({ op: 'set_assets', assets: { mask: maskPath } });
  const layer = new Uint8Array(p.data.length);
  for (const index of p.touched) {
    const r = scene.regions.find((x) => x.index === index);
    if (!r) continue;
    for (let i = 0; i < layer.length; i++) layer[i] = p.data[i] === index ? 255 : 0;
    const file = join(dir, 'masks', `${r.id}.png`);
    await writeFile(file, await encodeGrayPng(p.width, p.height, layer));
    if (r.mask !== file) ops.push({ op: 'update_region', id: r.id, patch: { mask: file } });
  }
  const next = ops.length ? store.apply(ops, { coalesceKey: 'paint-save' }) : scene;
  if (scenePath) await saveScene();
  return next;
}

/** Feuille blanche : pas de dessin, une carte d'index vide aux proportions choisies. */
async function newSheet(width: number, height: number): Promise<Scene> {
  scenePath = undefined;
  const dir = join(app.getPath('userData'), 'feuilles', new Date().toISOString().slice(0, 19).replace(/[:T]/g, '-'));
  await mkdir(join(dir, 'masks'), { recursive: true });
  const maskPath = join(dir, 'mask.png');
  await writeFile(maskPath, await encodeGrayPng(width, height, new Uint8Array(width * height)));
  const scene = createScene('Feuille blanche');
  scene.assets.mask = maskPath;
  return store.load(scene);
}

let autosaveTimer: NodeJS.Timeout | undefined;
function scheduleAutosave(): void {
  clearTimeout(autosaveTimer);
  autosaveTimer = setTimeout(async () => {
    await mkdir(app.getPath('userData'), { recursive: true });
    await writeFile(autosavePath(), JSON.stringify(store.get(), null, 2));
  }, AUTOSAVE_MS);
}

/** Effets ajoutés par l'utilisateur : chaque changement est envoyé à toutes les fenêtres. */
let effects: EffectLibrary;

/** Demande à la console de compiler le shader avec une liste de modules candidate. */
let checkSeq = 0;
function checkEffects(candidate: EffectModule[]): Promise<string | null> {
  const win = consoleWin;
  if (!win) return Promise.reject(new Error('Console fermée : impossible de vérifier le GLSL'));
  const id = ++checkSeq;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('Vérification du shader expirée')), 8000);
    ipcMain.once(`effects:check:${id}`, (_e, error: string | null) => {
      clearTimeout(timer);
      resolve(error);
    });
    win.webContents.send('effects:check', { id, modules: candidate });
  });
}

/** Demande une capture de l'aperçu à la console. */
let snapshotSeq = 0;
function requestSnapshot(width?: number): Promise<string> {
  const win = consoleWin;
  if (!win) return Promise.reject(new Error('Console fermée'));
  const id = ++snapshotSeq;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('Capture expirée')), 5000);
    ipcMain.once(`snapshot:${id}`, (_e, dataUrl: string) => {
      clearTimeout(timer);
      resolve(dataUrl.replace(/^data:image\/png;base64,/, ''));
    });
    win.webContents.send('snapshot:request', { id, width });
  });
}


// --- Pilotage depuis Ableton (plugin Master) --------------------------------

function abletonState() {
  return {
    capture: captureManager.state,
    captureSeconds: captureManager.currentDuration,
    message: master.lastMessage,
    exportProgress: exportProgress(),
    masterConnected: master.master !== null,
    table: scenesTable,
    captures,
  };
}

function pushAbleton(): void {
  consoleWin?.webContents.send('ableton:changed', abletonState());
}

async function refreshCaptures(): Promise<void> {
  captures = await listCaptures(capturesRoot());
  pushAbleton();
}

async function setSceneEntry(n: number, path: string | null): Promise<void> {
  if (!validSceneNumber(n)) throw new Error(`Numéro de scène invalide : ${n} (1 à ${SCENE_NUMBERS})`);
  const next = { ...scenesTable };
  if (path) next[String(n)] = path;
  else delete next[String(n)];
  scenesTable = next;
  await writeScenesTable(scenesTablePath(), scenesTable);
  pushAbleton();
}

/** Charge la scène n de la table. Un numéro sans scène ne fait rien et le dit dans le message de status. */
async function loadSceneNumber(n: number): Promise<string> {
  if (n === 0) return master.lastMessage;
  if (!validSceneNumber(n)) return `Scène ${n} : numéro invalide (1 à ${SCENE_NUMBERS})`;
  const path = scenesTable[String(n)];
  if (!path) return `Scène ${n} : aucune scène associée`;
  if (!existsSync(path)) return `Scène ${n} : fichier introuvable (${basename(path)})`;
  try {
    const scene = await loadScene(path);
    sceneNumber = n;
    return `Scène ${n} chargée : ${scene.name}`;
  } catch (e) {
    return `Scène ${n} : lecture impossible (${(e as Error).message})`;
  }
}

function setBlack(v: number): void {
  if (v === blackValue) return;
  blackValue = v;
  broadcast('display:black', v);
}

/** Ouvre (plein écran sur l'écran choisi) ou ferme la sortie projecteur, comme le bouton de la console. */
function setFullscreen(on: boolean): void {
  if (!on) {
    projectorWin?.destroy();
    projectorWin = null;
    return;
  }
  if (projectorWin && !projectorWin.isDestroyed()) return;
  createProjector();
}

const captureManager = new CaptureManager({
  root: capturesRoot,
  sceneInfo: () => ({ scene: store.get(), scenePath, sceneNumber }),
  onChange: (finished) => {
    master.sendStatus();
    if (finished) void refreshCaptures();
    else pushAbleton();
    // PROJEKT_EXPORT_ON_CAPTURE=1920x1080@30 : chaque capture terminée est exportée aussitôt.
    const auto = finished && parseExportSpec(process.env.PROJEKT_EXPORT_ON_CAPTURE);
    if (auto && captureManager.last) {
      const dir = captureManager.lastDir;
      if (dir) master.setMessage(startExport({ ...auto, captureDir: dir }).message);
    }
  },
  log: (m) => console.warn(m),
});

const master = new MasterController({
  send: (data, port, address) => linkReceiver?.send(data, port, address),
  status: () => ({ scene: store.get().name, capture: captureManager.state, exportProgress: exportProgress() }),
  loadSceneNumber,
  setBlack,
  setFullscreen,
  setCapture: (on) => captureManager.setArmed(on),
  startExport: (p) => startExport(p),
  cancelExport: () => cancelExport(),
  changed: pushAbleton,
  log: (m) => console.warn(m),
});

function registerIpc(): void {
  ipcMain.handle('scene:get', () => store.get());
  ipcMain.handle('scene:new', () => {
    scenePath = undefined;
    sceneNumber = undefined;
    return store.load(createScene());
  });
  ipcMain.handle('projector:size', () => projectorSize());
  ipcMain.handle('scene:apply', (_e, ops: SceneOp[], coalesceKey?: string) => store.apply(ops, { coalesceKey }));
  ipcMain.handle('scene:undo', () => store.undo());
  ipcMain.handle('scene:redo', () => store.redo());
  ipcMain.handle('scene:save', async (_e, saveAs: boolean) => {
    let path = saveAs ? undefined : scenePath;
    if (!path) {
      const r = await dialog.showSaveDialog(consoleWin!, {
        defaultPath: 'scene.projekt.json',
        filters: [{ name: 'Scène Projekt', extensions: ['json'] }],
      });
      if (r.canceled || !r.filePath) return null;
      path = r.filePath;
    }
    return saveScene(path);
  });
  ipcMain.handle('scene:open', async () => {
    const r = await dialog.showOpenDialog(consoleWin!, {
      filters: [{ name: 'Scène Projekt', extensions: ['json'] }],
      properties: ['openFile'],
    });
    if (r.canceled || !r.filePaths[0]) return null;
    return loadScene(r.filePaths[0]);
  });
  ipcMain.handle('effects:get', () => ({ modules: effects ? allEffects().filter((d) => !d.builtin) : [] }));
  ipcMain.handle('file:pick', async (_e, kind: 'image' | 'audio' | 'media') => {
    const images = ['png', 'jpg', 'jpeg', 'webp', 'gif'];
    const videos = ['mp4', 'webm', 'mov', 'm4v', 'ogv'];
    const filters =
      kind === 'image'
        ? [{ name: 'Images', extensions: images }]
        : kind === 'media'
          ? [{ name: 'Images et vidéos', extensions: [...images, ...videos] }]
          : [{ name: 'Audio', extensions: ['mp3', 'wav', 'ogg', 'flac', 'm4a'] }];
    const r = await dialog.showOpenDialog(consoleWin!, { filters, properties: ['openFile'] });
    return r.canceled ? null : (r.filePaths[0] ?? null);
  });

  ipcMain.handle('displays:list', () => {
    const primary = screen.getPrimaryDisplay().id;
    return screen.getAllDisplays().map((d) => ({
      id: d.id,
      label: `${d.label || 'Écran'} ${d.size.width}x${d.size.height}${d.id === primary ? ' (principal)' : ''}`,
    }));
  });
  ipcMain.handle('projector:open', (_e, displayId?: number) => createProjector(displayId));

  // Images audio : la console analyse, le projecteur reçoit. Pas de passage par le store.
  ipcMain.on('audio:frame', (_e, frame: AudioFrame) => projectorWin?.webContents.send('audio:frame', frame));

  // Édition des calques : les modifications partent en direct vers le projecteur.
  for (const channel of ['mask:patch', 'mask:cursor', 'mask:focus', 'mask:replace'])
    ipcMain.on(channel, (_e, payload: unknown) => projectorWin?.webContents.send(channel, payload));
  ipcMain.handle('mask:save', (_e, p: IndexMapPayload) => saveIndexMap(p));
  // Section Ableton de la console : table des scènes et captures.
  ipcMain.handle('ableton:get', () => abletonState());
  ipcMain.handle('scenes:set', async (_e, n: number, path: string | null) => {
    await setSceneEntry(n, path);
    return abletonState();
  });
  ipcMain.handle('scenes:assign-current', async (_e, n: number) => {
    let path = scenePath;
    if (!path) {
      const r = await dialog.showSaveDialog(consoleWin!, {
        defaultPath: 'scene.projekt.json',
        filters: [{ name: 'Scène Projekt', extensions: ['json'] }],
      });
      if (r.canceled || !r.filePath) return abletonState();
      path = await saveScene(r.filePath);
    }
    await setSceneEntry(n, path);
    return abletonState();
  });
  ipcMain.handle('scenes:pick', async (_e, n: number) => {
    const r = await dialog.showOpenDialog(consoleWin!, {
      filters: [{ name: 'Scène Projekt', extensions: ['json'] }],
      properties: ['openFile'],
    });
    if (!r.canceled && r.filePaths[0]) await setSceneEntry(n, r.filePaths[0]);
    return abletonState();
  });
  ipcMain.handle('capture:arm', (_e, on: boolean) => {
    captureManager.setArmed(on);
    return abletonState();
  });
  ipcMain.handle('captures:delete', async (_e, id: string) => {
    if (captureManager.currentDir && basename(captureManager.currentDir) === id) throw new Error('Capture en cours');
    await deleteCapture(capturesRoot(), id);
    await refreshCaptures();
    return abletonState();
  });
  ipcMain.handle('display:black', () => blackValue);
  ipcMain.handle('export:start', (_e, id: string, p: Partial<ExportParams>) => exportCapture(id, p ?? {}));
  ipcMain.handle('export:cancel', () => {
    const r = cancelExport();
    master.setMessage(r.message);
    return r;
  });

  ipcMain.handle('mask:new-sheet', (_e, width: number, height: number) => newSheet(width, height));
}

app.whenReady().then(async () => {
  // Sert les fichiers locaux de la scène (dessin, masque, audio) aux fenêtres.
  // L'en-tête CORS évite que WebGL considère les images comme « contaminées ».
  protocol.handle(ASSET_SCHEME, async (req) => {
    const path = decodeURIComponent(new URL(req.url).pathname);
    // On transmet l'en-tête Range : la lecture vidéo demande des morceaux du fichier.
    const range = req.headers.get('Range');
    const res = await net.fetch(pathToFileURL(path).toString(), range ? { headers: { Range: range } } : undefined);
    const headers = new Headers(res.headers);
    headers.set('Access-Control-Allow-Origin', '*');
    return new Response(res.body, { status: res.status, headers });
  });

  // Modules d'effets avant la scène : ses effets doivent exister pour être validés.
  effects = new EffectLibrary(join(app.getPath('userData'), 'effets'), (modules) => broadcast('effects:changed', modules));
  await effects.load();
  effects.watch();

  if (existsSync(autosavePath())) {
    try {
      store.load(JSON.parse(await readFile(autosavePath(), 'utf8')));
    } catch (e) {
      console.warn('Scène auto-enregistrée illisible, on repart de zéro', e);
    }
  }
  let statusScene = store.get().name;
  store.subscribe((scene) => {
    broadcast('scene:changed', scene);
    scheduleAutosave();
    if (scene.name !== statusScene) {
      statusScene = scene.name;
      master.sendStatus();
    }
  });
  scenesTable = await readScenesTable(scenesTablePath());
  captures = await listCaptures(capturesRoot());
  onExportChange((_progress, message) => master.setMessage(message));
  configureExport({
    capturesRoot,
    // PROJEKT_EXPORT_DIR : autre dossier de sortie (tests) ; défaut : Vidéos de l'utilisateur.
    outputDir: () => process.env.PROJEKT_EXPORT_DIR || app.getPath('videos'),
    sceneTablePath: (n) => scenesTable[String(n)],
    embeddedFfmpeg: () =>
      embeddedCandidates({ resourcesPath: app.isPackaged ? process.resourcesPath : undefined, appPath: app.getAppPath() }),
    createWindow: createExportWindow,
    currentCapture: () => captureManager.currentDir,
    log: (m) => console.warn(m),
  });
  onExportEnd((end) => {
    console.log(end.ok ? `[export] ${end.message}` : `[export] ${end.message}`);
    // PROJEKT_EXPORT_QUIT=1 : l'app quitte à la fin d'un export (réussi ou en erreur), code 0 ou 1.
    if (process.env.PROJEKT_EXPORT_QUIT === '1' && !end.cancelled) {
      // Le status final part vers le Master avant la sortie.
      setTimeout(() => app.exit(end.ok ? 0 : 1), 300);
    }
  });

  Menu.setApplicationMenu(null);
  registerIpc();
  createConsole();
  createProjector();

  startBridge({
    get_scene: async () => store.get(),
    apply_ops: async ({ ops }) => store.apply(ops),
    undo: async () => ({ done: store.undo(), scene: store.get() }),
    redo: async () => ({ done: store.redo(), scene: store.get() }),
    save_scene: async ({ path }) => ({ path: await saveScene(path) }),
    load_scene: async ({ path }) => loadScene(path),
    snapshot: async ({ width }) => ({ mimeType: 'image/png', data: await requestSnapshot(width) }),
    get_effects: async () => ({
      modules: allEffects().map(({ shaderId: _id, ...m }) => m),
      errors: effects.errors,
      folder: effects.folder,
    }),
    save_effect_module: async ({ module }) => effects.save(module, checkEffects),
    remove_effect_module: async ({ type }) => ({ removed: await effects.remove(type) }),
    capture_status: async () => ({ ...abletonState(), captures: undefined }),
    list_captures: async () => ({ captures }),
    debug_eval: async ({ code }) => {
      if (process.env.PROJEKT_DEBUG !== '1') throw new Error('Désactivé (PROJEKT_DEBUG=1 pour l\'activer)');
      return consoleWin?.webContents.executeJavaScript(code);
    },
    capture_window: async ({ window }) => {
      const win = window === 'projector' ? projectorWin : consoleWin;
      if (!win) throw new Error(`Fenêtre ${window} fermée`);
      const img = await win.webContents.capturePage();
      return { mimeType: 'image/png', data: img.toPNG().toString('base64') };
    },
  });

  // Projekt Link : un port pris ne doit jamais empêcher l'app de démarrer.
  startLinkReceiver({
    onState: (state) => broadcast('link:state', state),
    onMessage: (m, from, state, at) => {
      captureManager.onMessage(m, state, at * 1000);
      void master.handle(m, from);
    },
  })
    .then((r) => (linkReceiver = r))
    .catch((e: Error) => console.warn(`Projekt Link indisponible : ${e.message}`));

  screen.on('display-added', () => projectorWin || createProjector());
});

let quitting = false;
let finishingCapture = false;
app.on('before-quit', (e) => {
  // Un export en cours est annulé proprement (ffmpeg arrêté, fichier partiel supprimé) avant de quitter.
  if (exportProgress() >= 0 && !quitting) {
    e.preventDefault();
    quitting = true;
    onExportEnd(() => app.quit());
    cancelExport();
    return;
  }
  // Une capture en cours est terminée et écrite (en-tête WAV, capture.json) avant de quitter.
  if (!finishingCapture && captureManager.state !== 0) {
    e.preventDefault();
    finishingCapture = true;
    captureManager.setArmed(false);
    void captureManager
      .flush()
      .catch((err: Error) => console.warn(`Capture : fermeture incomplète (${err.message})`))
      .finally(() => {
        linkReceiver?.close();
        app.quit();
      });
    return;
  }
  linkReceiver?.close();
  captureManager.setArmed(false);
});
app.on('window-all-closed', () => app.quit());
