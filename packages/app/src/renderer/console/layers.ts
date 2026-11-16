import { wallAspect, type Region, type Scene, type SceneOp } from '@projekt/core';
import { decodeIndexMap, type IndexMap } from '@projekt/render';
import { canny, createMask, extractInk, fillBetweenEdges, floodFill, polygonMask, toGray, type Mask } from '@projekt/vision/pure';
import { api } from '../shared/api.ts';
import { defaultColor } from './colors.ts';
import { h } from './dom.ts';

/**
 * Onglet Calques : une table à calque pour peindre les régions à la main
 * (tablette graphique, souris). Le dessin sert de fond de référence dans la console
 * mais n'est jamais projeté ; sur le mur, on voit les calques et une croix de visée.
 *
 * Les calques sont exclusifs : la carte d'index ne garde qu'une région par pixel,
 * donc peindre un calque le retire des autres. « Protéger » empêche au contraire
 * de mordre sur ce qui est déjà attribué.
 */

type Tool = 'brush' | 'eraser' | 'lasso' | 'polygon' | 'fill';
type EdgeSource = 'ink' | 'canny' | 'layers';
type Rect = { x0: number; y0: number; x1: number; y1: number };

interface UndoEntry {
  rect: Rect;
  before: Uint8Array;
  after: Uint8Array;
}

const TOOLS: { id: Tool; label: string; key: string; hint: string }[] = [
  { id: 'brush', label: 'Pinceau', key: 'B', hint: 'Peint le calque. Alt : efface. La pression du stylo règle la taille.' },
  { id: 'eraser', label: 'Gomme', key: 'E', hint: 'Efface le calque courant (le bout gomme du stylo aussi).' },
  { id: 'lasso', label: 'Contour', key: 'L', hint: 'Trace un contour à main levée : il est rempli au relâché. Alt : retire.' },
  { id: 'polygon', label: 'Polygone', key: 'P', hint: 'Un clic par sommet ; double-clic, Entrée ou clic sur le premier point pour fermer. Échap annule.' },
  { id: 'fill', label: 'Pot', key: 'G', hint: 'Remplit la zone cliquée, arrêtée par le trait du dessin, les contours ou les calques.' },
];

const SHEETS: { label: string; ratio: number | 'projector' }[] = [
  { label: 'A4 / A3 portrait', ratio: 1 / Math.SQRT2 },
  { label: 'A4 / A3 paysage', ratio: Math.SQRT2 },
  { label: 'Carré', ratio: 1 },
  { label: '16:9', ratio: 16 / 9 },
  { label: 'Proportions du projecteur', ratio: 'projector' },
];
const SHEET_LONG_SIDE = 3000;
const SAVE_DELAY_MS = 1200;
const UNDO_LIMIT = 60;

function unionRect(a: Rect | null, b: Rect): Rect {
  return a ? { x0: Math.min(a.x0, b.x0), y0: Math.min(a.y0, b.y0), x1: Math.max(a.x1, b.x1), y1: Math.max(a.y1, b.y1) } : { ...b };
}

function hexToRgb(hex: string): [number, number, number] {
  const v = parseInt(hex.slice(1), 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}

export interface LayerEditorHooks {
  apply: (ops: SceneOp[], coalesceKey?: string) => void;
  /** Répercute une modification sur les autres vues de la console. */
  onPatch: (x: number, y: number, w: number, h: number, data: Uint8Array) => void;
  onReplace: (map: IndexMap) => void;
}

export class LayerEditor {
  private scene: Scene | null = null;
  private map: IndexMap | null = null;
  private mapKey: string | undefined;
  private print: ImageBitmap | null = null;
  private printKey: string | undefined;
  private overlay: OffscreenCanvas | null = null;
  private overlayCtx: OffscreenCanvasRenderingContext2D | null = null;
  private lut = new Uint8ClampedArray(256 * 4);

  private current: string | null = null;
  private tool: Tool = 'brush';
  private size = 30;
  private protect = false;
  private dimOthers = true;
  private edgeSource: EdgeSource = 'ink';
  private gap = 2;
  private edges: { key: string; mask: Mask } | null = null;
  private gray: { key: string; data: Uint8Array } | null = null;

  private view = { scale: 1, ox: 0, oy: 0 };
  private fitted = false;
  private pointer: { x: number; y: number; pressure: number } | null = null;
  private stroke: { snapshot: Uint8Array; rect: Rect | null; last: [number, number] | null; erase: boolean } | null = null;
  private path: [number, number][] = [];
  private panning: { x: number; y: number; ox: number; oy: number } | null = null;
  private spaceDown = false;
  private altDown = false;

  private undoStack: UndoEntry[] = [];
  private redoStack: UndoEntry[] = [];
  private touched = new Set<number>();
  private saveTimer: ReturnType<typeof setTimeout> | undefined;
  private saving = false;
  private pendingPatch: Rect | null = null;
  private needsDraw = true;
  private projectorAspect = 16 / 9;

  readonly root: HTMLElement;
  private readonly canvas: HTMLCanvasElement;
  private readonly ctx: CanvasRenderingContext2D;
  private readonly toolbarEl: HTMLElement;
  private readonly layersEl: HTMLElement;
  private readonly statusEl: HTMLElement;
  private readonly hooks: LayerEditorHooks;

  constructor(root: HTMLElement, hooks: LayerEditorHooks) {
    this.root = root;
    this.hooks = hooks;
    this.toolbarEl = h('div', { class: 'toolbar layer-tools' });
    this.layersEl = h('div', { class: 'layer-bar' });
    this.canvas = h('canvas', { class: 'layer-canvas' });
    this.statusEl = h('div', { class: 'hint layer-status' });
    root.append(this.toolbarEl, this.layersEl, h('div', { class: 'layer-stage' }, this.canvas), this.statusEl);
    this.ctx = this.canvas.getContext('2d')!;

    this.canvas.addEventListener('pointerdown', (e) => this.onPointerDown(e));
    this.canvas.addEventListener('pointermove', (e) => this.onPointerMove(e));
    this.canvas.addEventListener('pointerup', (e) => this.onPointerUp(e));
    this.canvas.addEventListener('pointerleave', () => this.onPointerLeave());
    this.canvas.addEventListener('dblclick', () => this.tool === 'polygon' && this.closePolygon());
    this.canvas.addEventListener('wheel', (e) => this.onWheel(e), { passive: false });
    window.addEventListener('keydown', (e) => this.onKey(e, true), { capture: true });
    window.addEventListener('keyup', (e) => this.onKey(e, false), { capture: true });
    new ResizeObserver(() => this.resizeCanvas()).observe(this.canvas.parentElement!);
    void api.getProjectorSize().then((s) => s && (this.projectorAspect = s.width / s.height));
    api.onProjectorSize((s) => (this.projectorAspect = s.width / s.height));

    this.renderToolbar();
    const loop = () => {
      if (this.visible) this.draw();
      requestAnimationFrame(loop);
    };
    loop();
  }

  private get visible(): boolean {
    return this.root.offsetParent !== null;
  }

  private get currentRegion(): Region | undefined {
    return this.scene?.regions.find((r) => r.id === this.current);
  }

  /** Appelé quand l'onglet devient visible ou caché. */
  setActive(active: boolean): void {
    if (active) {
      this.resizeCanvas();
      this.sendFocus();
    } else {
      api.sendFocus({ index: -1, dim: 1 });
      api.sendCursor(null);
    }
  }

  setScene(scene: Scene): void {
    this.scene = scene;
    if (!this.current || !scene.regions.some((r) => r.id === this.current)) this.current = scene.regions.at(-1)?.id ?? null;
    void this.syncAssets(scene);
    this.buildLut();
    this.renderLayers();
    this.renderToolbar();
    if (this.visible) this.sendFocus();
  }

  // --- Fichiers -------------------------------------------------------------

  private printLoad: Promise<void> = Promise.resolve();

  private async syncAssets(scene: Scene): Promise<void> {
    const rev = scene.assets.revision;
    const printKey = scene.assets.print && `${scene.assets.print}?v=${rev}`;
    if (printKey !== this.printKey) {
      this.printKey = printKey;
      this.print?.close();
      this.print = null;
      this.gray = null;
      this.edges = null;
      this.fitted = false;
      const path = scene.assets.print;
      this.printLoad = (async () => {
        if (!path) return;
        const blob = await (await fetch(`${api.assetUrl(path)}?v=${rev}`)).blob();
        const bmp = await createImageBitmap(blob);
        if (printKey === this.printKey) this.print = bmp;
        this.needsDraw = true;
      })().catch((e) => console.error('Dessin illisible', e));
    }
    // Les appels rapprochés attendent tous le même chargement du dessin.
    await this.printLoad;

    // Source de la carte : le fichier masque, sinon une carte vide à la taille du dessin.
    const mapKey = scene.assets.mask ? `${scene.assets.mask}?v=${rev}` : printKey ? `vide:${printKey}` : undefined;
    if (mapKey === this.mapKey) return;
    // Des retouches pas encore enregistrées ont priorité sur le fichier.
    if (this.touched.size && this.map) return;
    this.mapKey = mapKey;
    if (scene.assets.mask) {
      const m = await decodeIndexMap(`${api.assetUrl(scene.assets.mask)}?v=${rev}`);
      if (mapKey === this.mapKey) this.setMap(m, false);
    } else if (this.print) {
      this.setMap({ width: this.print.width, height: this.print.height, data: new Uint8Array(this.print.width * this.print.height) }, true);
    } else {
      this.setMap(null, false);
    }
    this.status();
  }

  private setMap(m: IndexMap | null, publish: boolean): void {
    this.map = m;
    this.undoStack = [];
    this.redoStack = [];
    this.edges = null;
    this.gray = null;
    if (m) {
      this.overlay = new OffscreenCanvas(m.width, m.height);
      this.overlayCtx = this.overlay.getContext('2d')!;
      this.refreshOverlay({ x0: 0, y0: 0, x1: m.width, y1: m.height });
      if (publish) this.publishMap();
    } else {
      this.overlay = null;
      this.overlayCtx = null;
    }
    this.fitted = false;
    this.needsDraw = true;
  }

  /** Envoie la carte entière aux autres vues (création d'une carte en mémoire). */
  private publishMap(): void {
    if (!this.map) return;
    api.sendMaskReplace(this.map);
    this.hooks.onReplace(this.map);
  }

  private scheduleSave(): void {
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => void this.save(), SAVE_DELAY_MS);
    this.status();
  }

  private async save(): Promise<void> {
    if (!this.map || !this.touched.size) return;
    if (this.saving) return this.scheduleSave();
    this.saving = true;
    const touched = [...this.touched];
    this.touched.clear();
    this.status();
    try {
      const before = this.scene?.assets.mask;
      const scene = await api.saveIndexMap({ width: this.map.width, height: this.map.height, data: this.map.data, touched });
      this.mapKey = scene.assets.mask && `${scene.assets.mask}?v=${scene.assets.revision}`;
      // Premier enregistrement : le projecteur charge un nouveau fichier, on lui renvoie l'état exact.
      if (before !== scene.assets.mask) this.publishMap();
    } catch (e) {
      for (const t of touched) this.touched.add(t);
      console.error('Enregistrement des calques impossible', e);
    } finally {
      this.saving = false;
      this.status();
    }
  }

  // --- Interface ------------------------------------------------------------

  private renderToolbar(): void {
    const toolButtons = TOOLS.map((t) =>
      h('button', { class: this.tool === t.id ? 'active' : '', title: `${t.hint} (${t.key})`, onclick: () => this.setTool(t.id) }, t.label),
    );
    const size = h('input', {
      type: 'range', min: 2, max: 400, value: String(this.size), title: 'Taille du pinceau ([ et ])',
      oninput: (e: Event) => { this.size = Number((e.target as HTMLInputElement).value); this.needsDraw = true; this.updateCursor(); },
    });
    const check = (label: string, value: boolean, title: string, set: (v: boolean) => void) =>
      h('label', { class: 'toggle', title }, h('input', { type: 'checkbox', checked: value, onchange: (e: Event) => set((e.target as HTMLInputElement).checked) }), label);
    const source = h(
      'select',
      { title: 'Ce qui arrête le pot de peinture', onchange: (e: Event) => { this.edgeSource = (e.target as HTMLSelectElement).value as EdgeSource; this.edges = null; } },
      h('option', { value: 'ink', selected: this.edgeSource === 'ink' }, 'Pot : trait du dessin'),
      h('option', { value: 'canny', selected: this.edgeSource === 'canny' }, 'Pot : contours (Canny)'),
      h('option', { value: 'layers', selected: this.edgeSource === 'layers' }, 'Pot : calques'),
    );
    const sheet = h(
      'select',
      { title: 'Repartir d\'une feuille blanche, sans dessin', onchange: (e: Event) => { const i = Number((e.target as HTMLSelectElement).value); (e.target as HTMLSelectElement).value = ''; if (!Number.isNaN(i)) void this.newSheet(i); } },
      h('option', { value: '', selected: true }, 'Feuille blanche…'),
      ...SHEETS.map((s, i) => h('option', { value: i }, s.label)),
    );
    this.toolbarEl.replaceChildren(
      h('div', { class: 'group' }, ...toolButtons),
      h('div', { class: 'group' }, h('span', { class: 'muted' }, 'Taille'), size),
      h('div', { class: 'group' }, source),
      check('Protéger les autres calques', this.protect, 'Ne peint que sur le vide et sur le calque courant', (v) => (this.protect = v)),
      check('Atténuer les autres', this.dimOthers, 'Sur le mur, les autres calques sont assombris', (v) => { this.dimOthers = v; this.buildLut(); this.refreshAll(); this.sendFocus(); }),
      h('div', { class: 'group' },
        h('button', { title: 'Donne au calque courant tout ce qui n\'appartient à aucun calque', onclick: () => this.fillRest() }, 'Remplir le reste'),
        h('button', { title: 'Efface tout le calque courant', onclick: () => this.clearLayer() }, 'Vider le calque'),
      ),
      h('div', { class: 'group' },
        h('button', { title: 'Ctrl+Z', onclick: () => this.undo() }, 'Annuler'),
        h('button', { title: 'Ctrl+Maj+Z', onclick: () => this.redo() }, 'Rétablir'),
        h('button', { title: 'Recadrer la vue (0)', onclick: () => this.fit() }, 'Recadrer'),
        sheet,
      ),
    );
  }

  private renderLayers(): void {
    const regions = this.scene?.regions ?? [];
    const chips = regions.map((r) =>
      h(
        'button',
        { class: `layer-chip${r.id === this.current ? ' active' : ''}`, title: `Calque n°${r.index}`, onclick: () => this.select(r.id) },
        h('span', { class: 'swatch', style: `background:${r.color}` }),
        r.name,
      ),
    );
    this.layersEl.replaceChildren(...chips, h('button', { class: 'layer-chip add', onclick: () => this.addLayer() }, '+ Calque'));
  }

  private status(): void {
    const t = TOOLS.find((x) => x.id === this.tool)!;
    const save = this.saving ? 'Enregistrement…' : this.touched.size ? 'Modifications en attente' : 'Enregistré';
    const msg = !this.map
      ? 'Choisis un dessin (panneau Fichiers) ou crée une feuille blanche pour commencer.'
      : !this.current
        ? 'Crée un calque (+ Calque) pour commencer à peindre.'
        : `${t.hint}  ·  Molette : zoom, Espace ou clic molette : déplacer  ·  ${save}`;
    this.statusEl.textContent = msg;
  }

  private setTool(t: Tool): void {
    this.tool = t;
    this.path = [];
    this.renderToolbar();
    this.status();
    this.updateCursor();
    this.needsDraw = true;
  }

  private select(id: string): void {
    this.current = id;
    this.renderLayers();
    this.buildLut();
    this.refreshAll();
    this.sendFocus();
    this.status();
  }

  private addLayer(): void {
    const scene = this.scene;
    if (!scene) return;
    const used = new Set(scene.regions.map((r) => r.index));
    let index = 1;
    while (used.has(index)) index++;
    const ids = new Set(scene.regions.map((r) => r.id));
    let n = scene.regions.length + 1;
    while (ids.has(`calque-${n}`)) n++;
    const id = `calque-${n}`;
    this.current = id;
    this.hooks.apply([
      { op: 'upsert_region', region: { id, name: `Calque ${n}`, index, color: defaultColor(scene.regions.length), opacity: 1, enabled: true } },
    ]);
  }

  private async newSheet(i: number): Promise<void> {
    const s = SHEETS[i]!;
    // Proportions de l'image telle qu'elle arrive sur le mur (projecteur couché compris).
    const ratio = s.ratio === 'projector' ? wallAspect(this.projectorAspect, this.scene?.calibration.orientation) : s.ratio;
    const width = Math.round(ratio >= 1 ? SHEET_LONG_SIDE : SHEET_LONG_SIDE * ratio);
    const height = Math.round(ratio >= 1 ? SHEET_LONG_SIDE / ratio : SHEET_LONG_SIDE);
    this.touched.clear();
    await api.newSheet(width, height);
  }

  private sendFocus(): void {
    const r = this.currentRegion;
    api.sendFocus({ index: r && this.dimOthers ? r.index : -1, dim: 0.3 });
  }

  // --- Couleurs des calques dans la console --------------------------------

  private buildLut(): void {
    this.lut.fill(0);
    for (const r of this.scene?.regions ?? []) {
      if (!r.enabled) continue;
      const [cr, cg, cb] = hexToRgb(r.color);
      const active = r.id === this.current;
      const o = r.index * 4;
      this.lut.set([cr, cg, cb, active ? 170 : this.dimOthers ? 70 : 140], o);
    }
  }

  private refreshAll(): void {
    if (this.map) this.refreshOverlay({ x0: 0, y0: 0, x1: this.map.width, y1: this.map.height });
  }

  private refreshOverlay(r: Rect): void {
    const m = this.map;
    if (!m || !this.overlayCtx) return;
    const w = r.x1 - r.x0, hh = r.y1 - r.y0;
    if (w <= 0 || hh <= 0) return;
    const img = this.overlayCtx.createImageData(w, hh);
    const px = img.data;
    for (let y = 0; y < hh; y++) {
      const row = (r.y0 + y) * m.width + r.x0;
      for (let x = 0; x < w; x++) {
        const o = m.data[row + x]! * 4;
        const k = (y * w + x) * 4;
        px[k] = this.lut[o]!;
        px[k + 1] = this.lut[o + 1]!;
        px[k + 2] = this.lut[o + 2]!;
        px[k + 3] = this.lut[o + 3]!;
      }
    }
    this.overlayCtx.putImageData(img, r.x0, r.y0);
    this.needsDraw = true;
  }

  // --- Vue -------------------------------------------------------------------

  private resizeCanvas(): void {
    const parent = this.canvas.parentElement!;
    const dpr = window.devicePixelRatio;
    this.canvas.width = Math.max(1, Math.round(parent.clientWidth * dpr));
    this.canvas.height = Math.max(1, Math.round(parent.clientHeight * dpr));
    this.canvas.style.width = `${parent.clientWidth}px`;
    this.canvas.style.height = `${parent.clientHeight}px`;
    if (!this.fitted) this.fit();
    this.needsDraw = true;
  }

  private fit(): void {
    const m = this.map;
    const cw = this.canvas.clientWidth, ch = this.canvas.clientHeight;
    if (!m || !cw || !ch) return;
    const scale = Math.min(cw / m.width, ch / m.height) * 0.96;
    this.view = { scale, ox: (cw - m.width * scale) / 2, oy: (ch - m.height * scale) / 2 };
    this.fitted = true;
    this.needsDraw = true;
  }

  private toMap(e: { clientX: number; clientY: number }): [number, number] {
    const r = this.canvas.getBoundingClientRect();
    return [(e.clientX - r.left - this.view.ox) / this.view.scale, (e.clientY - r.top - this.view.oy) / this.view.scale];
  }

  private draw(): void {
    if (!this.needsDraw) return;
    this.needsDraw = false;
    if (!this.fitted) this.fit();
    const ctx = this.ctx;
    const dpr = window.devicePixelRatio;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.fillStyle = '#101014';
    ctx.fillRect(0, 0, this.canvas.width, this.canvas.height);
    const m = this.map;
    if (!m) return;
    const { scale, ox, oy } = this.view;
    ctx.setTransform(dpr * scale, 0, 0, dpr * scale, dpr * ox, dpr * oy);
    // Fond de référence : le dessin (jamais projeté), ou du papier blanc.
    if (this.print) {
      ctx.imageSmoothingEnabled = true;
      ctx.drawImage(this.print, 0, 0, m.width, m.height);
    } else {
      ctx.fillStyle = '#f4f1ea';
      ctx.fillRect(0, 0, m.width, m.height);
    }
    if (this.overlay) {
      ctx.imageSmoothingEnabled = scale < 1;
      ctx.drawImage(this.overlay, 0, 0);
    }

    // Outils en cours, dessinés en pixels d'écran.
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const sp = (x: number, y: number): [number, number] => [ox + x * scale, oy + y * scale];
    const color = this.currentRegion?.color ?? '#ffffff';
    if (this.path.length) {
      ctx.beginPath();
      this.path.forEach(([x, y], i) => (i ? ctx.lineTo(...sp(x, y)) : ctx.moveTo(...sp(x, y))));
      if (this.tool === 'polygon' && this.pointer) ctx.lineTo(...sp(this.pointer.x, this.pointer.y));
      ctx.strokeStyle = color;
      ctx.lineWidth = 2;
      ctx.setLineDash(this.altDown ? [6, 4] : []);
      ctx.stroke();
      ctx.setLineDash([]);
      if (this.tool === 'polygon') {
        ctx.fillStyle = color;
        for (const [x, y] of this.path) ctx.fillRect(sp(x, y)[0] - 3, sp(x, y)[1] - 3, 6, 6);
      }
    }
    if (this.pointer && (this.tool === 'brush' || this.tool === 'eraser')) {
      ctx.beginPath();
      ctx.arc(...sp(this.pointer.x, this.pointer.y), this.brushRadius(this.pointer.pressure) * scale, 0, Math.PI * 2);
      ctx.strokeStyle = this.tool === 'eraser' || this.altDown ? '#ffffff' : color;
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }
  }

  private onWheel(e: WheelEvent): void {
    e.preventDefault();
    const r = this.canvas.getBoundingClientRect();
    const mx = e.clientX - r.left, my = e.clientY - r.top;
    const k = Math.exp(-e.deltaY * 0.0015);
    const scale = Math.min(40, Math.max(0.02, this.view.scale * k));
    const f = scale / this.view.scale;
    this.view = { scale, ox: mx - (mx - this.view.ox) * f, oy: my - (my - this.view.oy) * f };
    this.needsDraw = true;
  }

  // --- Saisie ----------------------------------------------------------------

  private brushRadius(pressure: number): number {
    return (this.size / 2) * (0.2 + 0.8 * pressure);
  }

  private pressureOf(e: PointerEvent): number {
    return e.pointerType === 'pen' ? Math.max(0.05, e.pressure) : 1;
  }

  private onKey(e: KeyboardEvent, down: boolean): void {
    if (!this.visible || e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
    if (e.key === ' ') {
      this.spaceDown = down;
      e.preventDefault();
      return;
    }
    if (e.key === 'Alt') {
      this.altDown = down;
      this.needsDraw = true;
      e.preventDefault();
      return;
    }
    if (!down) return;
    const stop = () => {
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      stop();
      if (e.shiftKey) this.redo();
      else this.undo();
      return;
    }
    if (e.ctrlKey || e.metaKey) return;
    const tool = TOOLS.find((t) => t.key.toLowerCase() === e.key.toLowerCase());
    if (tool) return stop(), this.setTool(tool.id);
    if (e.key === '[' || e.key === ']') {
      stop();
      this.size = Math.min(400, Math.max(2, Math.round(this.size * (e.key === ']' ? 1.2 : 1 / 1.2))));
      this.renderToolbar();
      this.updateCursor();
      this.needsDraw = true;
    } else if (e.key === 'Enter' && this.tool === 'polygon') {
      stop();
      this.closePolygon();
    } else if (e.key === 'Escape') {
      stop();
      this.path = [];
      this.needsDraw = true;
    } else if (e.key === '0') {
      stop();
      this.fit();
    }
  }

  private onPointerDown(e: PointerEvent): void {
    try {
      this.canvas.setPointerCapture(e.pointerId);
    } catch {
      // Pointeur déjà relâché ou synthétique : la capture n'est qu'un confort.
    }
    if (e.button === 1 || this.spaceDown) {
      this.panning = { x: e.clientX, y: e.clientY, ox: this.view.ox, oy: this.view.oy };
      return;
    }
    if (e.button !== 0 && e.button !== 5) return;
    const m = this.map;
    const region = this.currentRegion;
    if (!m || !region) return;
    const [x, y] = this.toMap(e);
    // Le bout gomme d'un stylo Wacom arrive comme bouton 5.
    const erase = this.tool === 'eraser' || e.altKey || e.button === 5 || (e.buttons & 32) !== 0;

    if (this.tool === 'brush' || this.tool === 'eraser') {
      this.stroke = { snapshot: m.data.slice(), rect: null, last: null, erase };
      this.stampTo(x, y, this.pressureOf(e));
    } else if (this.tool === 'lasso') {
      this.path = [[x, y]];
    } else if (this.tool === 'polygon') {
      const first = this.path[0];
      if (first && this.path.length > 2 && Math.hypot(first[0] - x, first[1] - y) * this.view.scale < 10) this.closePolygon();
      else this.path.push([x, y]);
    } else if (this.tool === 'fill') {
      void this.fillAt(Math.floor(x), Math.floor(y), erase);
    }
    this.needsDraw = true;
  }

  private onPointerMove(e: PointerEvent): void {
    if (this.panning) {
      this.view = { ...this.view, ox: this.panning.ox + e.clientX - this.panning.x, oy: this.panning.oy + e.clientY - this.panning.y };
      this.needsDraw = true;
      return;
    }
    const events = e.getCoalescedEvents?.().length ? e.getCoalescedEvents() : [e];
    for (const ev of events) {
      const [x, y] = this.toMap(ev);
      if (this.stroke) this.stampTo(x, y, this.pressureOf(ev));
      else if (this.tool === 'lasso' && this.path.length && (ev.buttons & 1)) this.path.push([x, y]);
    }
    const [x, y] = this.toMap(e);
    this.pointer = { x, y, pressure: this.pressureOf(e) };
    this.updateCursor();
    this.needsDraw = true;
  }

  private onPointerUp(e: PointerEvent): void {
    if (this.panning) {
      this.panning = null;
      return;
    }
    if (this.stroke) {
      const s = this.stroke;
      this.stroke = null;
      if (s.rect) this.pushUndo(s.rect, s.snapshot);
    } else if (this.tool === 'lasso' && this.path.length > 2) {
      this.fillPolygon(this.path, e.altKey);
      this.path = [];
    }
    this.needsDraw = true;
  }

  private onPointerLeave(): void {
    this.pointer = null;
    api.sendCursor(null);
    this.needsDraw = true;
  }

  /** Croix de visée projetée sur le papier, à la taille du pinceau. */
  private updateCursor(): void {
    const m = this.map;
    const p = this.pointer;
    if (!m || !p || p.x < 0 || p.y < 0 || p.x > m.width || p.y > m.height) {
      api.sendCursor(null);
      return;
    }
    const big = Math.max(m.width, m.height);
    const radius = this.tool === 'brush' || this.tool === 'eraser' ? this.brushRadius(p.pressure) / big : 0.006;
    api.sendCursor({ x: p.x / m.width, y: p.y / m.height, radius });
  }

  // --- Peinture ---------------------------------------------------------------

  /** Écrit un pixel selon les règles des calques. Renvoie vrai s'il a changé. */
  private write(i: number, index: number, erase: boolean): boolean {
    const d = this.map!.data;
    const v = d[i]!;
    if (erase) {
      if (v !== index) return false;
      d[i] = 0;
    } else {
      if (v === index || (this.protect && v !== 0)) return false;
      d[i] = index;
      if (v) this.touched.add(v);
    }
    this.touched.add(index);
    return true;
  }

  private stampTo(x: number, y: number, pressure: number): void {
    const s = this.stroke!;
    const r = this.brushRadius(pressure);
    if (s.last) {
      // Tampons rapprochés le long du segment : un trait continu même en mouvement rapide.
      const [fx, fy] = s.last;
      const steps = Math.max(1, Math.ceil(Math.hypot(x - fx, y - fy) / Math.max(0.5, r * 0.3)));
      for (let k = 1; k <= steps; k++) this.stamp(fx + ((x - fx) * k) / steps, fy + ((y - fy) * k) / steps, r, s.erase);
    } else {
      this.stamp(x, y, r, s.erase);
    }
    s.last = [x, y];
  }

  private stamp(cx: number, cy: number, r: number, erase: boolean): void {
    const m = this.map!;
    const index = this.currentRegion!.index;
    const rect = {
      x0: Math.max(0, Math.floor(cx - r)),
      y0: Math.max(0, Math.floor(cy - r)),
      x1: Math.min(m.width, Math.ceil(cx + r) + 1),
      y1: Math.min(m.height, Math.ceil(cy + r) + 1),
    };
    if (rect.x1 <= rect.x0 || rect.y1 <= rect.y0) return;
    let changed = false;
    const r2 = r * r;
    for (let y = rect.y0; y < rect.y1; y++)
      for (let x = rect.x0; x < rect.x1; x++) {
        const dx = x + 0.5 - cx, dy = y + 0.5 - cy;
        if (dx * dx + dy * dy <= r2 && this.write(y * m.width + x, index, erase)) changed = true;
      }
    if (!changed) return;
    this.stroke!.rect = unionRect(this.stroke!.rect, rect);
    this.changed(rect);
  }

  /** Applique un masque binaire au calque courant (contour, polygone, pot). */
  private applyMask(mask: Mask, erase: boolean): void {
    const m = this.map!;
    const index = this.currentRegion!.index;
    const snapshot = m.data.slice();
    let rect: Rect | null = null;
    for (let i = 0; i < mask.data.length; i++) {
      if (!mask.data[i] || !this.write(i, index, erase)) continue;
      const x = i % m.width, y = (i - x) / m.width;
      rect = unionRect(rect, { x0: x, y0: y, x1: x + 1, y1: y + 1 });
    }
    if (!rect) return;
    this.changed(rect);
    this.pushUndo(rect, snapshot);
  }

  private fillPolygon(points: [number, number][], erase: boolean): void {
    if (!this.map || !this.currentRegion) return;
    this.applyMask(polygonMask(this.map.width, this.map.height, points), erase);
  }

  private closePolygon(): void {
    if (this.path.length > 2) this.fillPolygon(this.path, this.altDown);
    this.path = [];
    this.needsDraw = true;
  }

  private async fillAt(x: number, y: number, erase: boolean): Promise<void> {
    const m = this.map;
    if (!m || x < 0 || y < 0 || x >= m.width || y >= m.height) return;
    let region: Mask | null;
    if (this.edgeSource === 'layers' || !this.print) {
      // Remplit la zone d'un seul tenant qui a la même valeur que le pixel cliqué.
      const v = m.data[y * m.width + x]!;
      const same = createMask(m.width, m.height);
      for (let i = 0; i < same.data.length; i++) same.data[i] = m.data[i] === v ? 1 : 0;
      region = floodFill(same, x, y);
    } else {
      const edges = await this.edgeMask();
      region = fillBetweenEdges(edges, x, y, this.gap);
    }
    if (region) this.applyMask(region, erase);
  }

  /** Bords pour le pot de peinture, calculés une fois par dessin et par source. */
  private async edgeMask(): Promise<Mask> {
    const m = this.map!;
    const key = `${this.printKey}:${this.edgeSource}:${m.width}x${m.height}`;
    if (this.edges?.key === key) return this.edges.mask;
    this.statusEl.textContent = this.edgeSource === 'canny' ? 'Détection des contours (Canny)…' : 'Analyse du trait…';
    await new Promise((r) => setTimeout(r, 30));
    const gray = this.grayOf();
    const mask = this.edgeSource === 'canny' ? canny(gray, m.width, m.height) : extractInk(gray, m.width, m.height);
    this.edges = { key, mask };
    this.status();
    return mask;
  }

  private grayOf(): Uint8Array {
    const m = this.map!;
    const key = `${this.printKey}:${m.width}x${m.height}`;
    if (this.gray?.key === key) return this.gray.data;
    const c = new OffscreenCanvas(m.width, m.height);
    const ctx = c.getContext('2d', { willReadFrequently: true })!;
    ctx.drawImage(this.print!, 0, 0, m.width, m.height);
    const data = toGray(ctx.getImageData(0, 0, m.width, m.height).data, m.width, m.height, 4);
    this.gray = { key, data };
    return data;
  }

  private fillRest(): void {
    const m = this.map;
    const r = this.currentRegion;
    if (!m || !r) return;
    const empty = createMask(m.width, m.height);
    for (let i = 0; i < empty.data.length; i++) empty.data[i] = m.data[i] === 0 ? 1 : 0;
    this.applyMask(empty, false);
  }

  private clearLayer(): void {
    const m = this.map;
    const r = this.currentRegion;
    if (!m || !r) return;
    const mine = createMask(m.width, m.height);
    for (let i = 0; i < mine.data.length; i++) mine.data[i] = m.data[i] === r.index ? 1 : 0;
    this.applyMask(mine, true);
  }

  // --- Propagation, annulation -------------------------------------------------

  /** Une zone a changé : couleurs dans la console, envoi au projecteur, enregistrement. */
  private changed(rect: Rect): void {
    this.refreshOverlay(rect);
    if (!this.pendingPatch) requestAnimationFrame(() => this.flushPatch());
    this.pendingPatch = unionRect(this.pendingPatch, rect);
    this.scheduleSave();
  }

  private flushPatch(): void {
    const m = this.map;
    const r = this.pendingPatch;
    this.pendingPatch = null;
    if (!m || !r) return;
    const w = r.x1 - r.x0, hh = r.y1 - r.y0;
    const data = new Uint8Array(w * hh);
    for (let y = 0; y < hh; y++) data.set(m.data.subarray((r.y0 + y) * m.width + r.x0, (r.y0 + y) * m.width + r.x1), y * w);
    api.sendMaskPatch({ x: r.x0, y: r.y0, w, h: hh, data });
    this.hooks.onPatch(r.x0, r.y0, w, hh, data);
  }

  private cut(src: Uint8Array, r: Rect): Uint8Array {
    const m = this.map!;
    const w = r.x1 - r.x0;
    const out = new Uint8Array(w * (r.y1 - r.y0));
    for (let y = r.y0; y < r.y1; y++) out.set(src.subarray(y * m.width + r.x0, y * m.width + r.x1), (y - r.y0) * w);
    return out;
  }

  private pushUndo(rect: Rect, snapshot: Uint8Array): void {
    this.undoStack.push({ rect, before: this.cut(snapshot, rect), after: this.cut(this.map!.data, rect) });
    if (this.undoStack.length > UNDO_LIMIT) this.undoStack.shift();
    this.redoStack = [];
  }

  private restore(r: Rect, data: Uint8Array): void {
    const m = this.map!;
    const w = r.x1 - r.x0;
    for (let y = r.y0; y < r.y1; y++) {
      const row = data.subarray((y - r.y0) * w, (y - r.y0 + 1) * w);
      for (let x = 0; x < w; x++) {
        const i = y * m.width + r.x0 + x;
        if (m.data[i] !== row[x]) {
          if (m.data[i]) this.touched.add(m.data[i]!);
          if (row[x]) this.touched.add(row[x]!);
        }
      }
      m.data.set(row, y * m.width + r.x0);
    }
    this.changed(r);
  }

  undo(): void {
    const e = this.undoStack.pop();
    if (!e || !this.map) return;
    this.restore(e.rect, e.before);
    this.redoStack.push(e);
  }

  redo(): void {
    const e = this.redoStack.pop();
    if (!e || !this.map) return;
    this.restore(e.rect, e.after);
    this.undoStack.push(e);
  }
}
