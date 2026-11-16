import {
  wallAspect,
  type Calibration,
  type Corners,
  type Orientation,
  type OutputMask,
  type Point,
  type Scene,
  type SceneOp,
} from '@projekt/core';
import { gridFromWarp, ProjektRenderer, type WarpFn } from '@projekt/render';
import { api } from '../shared/api.ts';
import { h } from './dom.ts';

const NUDGE = 0.001;
const NUDGE_FAST = 0.01;
const CORNER_NAMES = ['Haut-gauche', 'Haut-droit', 'Bas-droit', 'Bas-gauche'];
const EDGE_NAMES = ['Bord haut', 'Bord droit', 'Bord bas', 'Bord gauche'];
const GRID_SIZES = [3, 4, 5, 6];
const SVG_NS = 'http://www.w3.org/2000/svg';
const ORIENTATIONS: { rotate: Orientation['rotate']; label: string }[] = [
  { rotate: 0, label: 'Projecteur droit' },
  { rotate: 90, label: 'Couché à droite (90°)' },
  { rotate: 180, label: 'À l\'envers (180°)' },
  { rotate: 270, label: 'Couché à gauche (270°)' },
];

type EditMode = 'warp' | 'masks';

interface Drag {
  move: (dx: number, dy: number) => void;
}

/**
 * Onglet Calage, vu comme sur le mur (le cadre est tourné comme le projecteur).
 *
 * Mode Déformation : coins (ou grille) indépendants, poignées au milieu des bords
 * pour étirer un côté, et glisser à l'intérieur pour déplacer toute l'image.
 * Mode Masques noirs : polygones tracés sur l'image projetée qui coupent la lumière
 * (zone noire) ou ne la laissent passer qu'à l'intérieur (zone visible).
 */
export class CalibrationEditor {
  readonly renderer: ProjektRenderer;
  private calibration: Calibration = {};
  private mode: EditMode = 'warp';
  /** Points de déformation : 4 coins, ou les nœuds de la grille. */
  private points: Point[] = [];
  private selected = 0;
  private selectedMask: string | null = null;
  private draft: { mode: OutputMask['mode']; points: Point[] } | null = null;
  private hover: Point | null = null;
  private aspect = 16 / 9;
  private readonly area: HTMLElement;
  private readonly box: HTMLElement;
  private readonly canvas: HTMLCanvasElement;
  private readonly svg: SVGSVGElement;
  private readonly handleLayer: HTMLElement;
  private readonly status: HTMLElement;
  private readonly apply: (ops: SceneOp[], coalesceKey?: string) => void;
  private onToolbarChange?: () => void;

  constructor(area: HTMLElement, apply: (ops: SceneOp[], coalesceKey?: string) => void) {
    this.area = area;
    this.apply = apply;

    this.canvas = h('canvas', { class: 'calib-canvas' });
    this.svg = document.createElementNS(SVG_NS, 'svg');
    this.svg.setAttribute('viewBox', '0 0 1 1');
    this.svg.setAttribute('preserveAspectRatio', 'none');
    this.svg.classList.add('calib-svg');
    this.handleLayer = h('div', { class: 'calib-handles' });
    this.box = h('div', { class: 'calib-box' }, this.canvas, this.svg, this.handleLayer);
    this.status = h('span', { class: 'hint' });
    area.append(this.box);

    this.renderer = new ProjektRenderer(this.canvas, { mode: 'projector', resolveAsset: api.assetUrl });
    this.renderer.onDrawingSize(() => this.sync());

    this.box.addEventListener('pointerdown', (e) => this.onBoxDown(e));
    this.box.addEventListener('pointermove', (e) => this.onBoxMove(e));
    this.box.addEventListener('dblclick', () => this.closeDraft());
    new ResizeObserver(() => this.layout()).observe(area);
    // Phase de capture : les flèches ne doivent jamais arriver à un menu déroulant resté actif.
    window.addEventListener('keydown', (e) => this.onKey(e), { capture: true });
    void api.getProjectorSize().then((s) => s && this.setProjectorSize(s.width, s.height));
    api.onProjectorSize((s) => this.setProjectorSize(s.width, s.height));
  }

  private get visible(): boolean {
    return this.box.offsetParent !== null;
  }

  /** Enregistre le calage en gardant tout ce qui n'est pas modifié (orientation, masques...). */
  private save(patch: Partial<Calibration>, coalesceKey?: string): void {
    const next: Calibration = { ...this.calibration, ...patch };
    for (const k of Object.keys(next) as (keyof Calibration)[]) if (next[k] === undefined) delete next[k];
    this.calibration = next;
    this.apply([{ op: 'set_calibration', calibration: next }], coalesceKey);
  }

  // --- Barre d'outils ----------------------------------------------------------

  /** Barre d'outils de l'onglet (insérée par l'appelant au-dessus de la zone). */
  toolbar(scene: Scene, toggle: (key: 'testPattern' | 'showPrint', v: boolean) => void, rerender: () => void): HTMLElement {
    this.onToolbarChange = rerender;
    // Un menu ou une case relâche le focus aussitôt : les flèches reviennent aux coins.
    const done = (e: Event) => (e.target as HTMLElement).blur();
    const check = (label: string, value: boolean, title: string, set: (v: boolean) => void) =>
      h('label', { class: 'toggle', title }, h('input', { type: 'checkbox', checked: value, onchange: (e: Event) => { set((e.target as HTMLInputElement).checked); done(e); } }), label);

    const o = scene.calibration.orientation;
    // Changer l'orientation repart d'un dessin ajusté au centre : le projecteur a bougé.
    const setOrientation = (orientation: Orientation) => this.save({ orientation, corners: undefined, grid: undefined });
    const rotate = h(
      'select',
      { title: 'Position physique du projecteur', onchange: (e: Event) => { setOrientation({ rotate: Number((e.target as HTMLSelectElement).value) as Orientation['rotate'], flipX: o?.flipX ?? false }); done(e); } },
      ...ORIENTATIONS.map((x) => h('option', { value: x.rotate, selected: (o?.rotate ?? 0) === x.rotate }, x.label)),
    );
    const modeTabs = h(
      'div',
      { class: 'segmented' },
      h('button', { class: this.mode === 'warp' ? 'active' : '', onclick: () => this.setEditMode('warp') }, 'Déformation'),
      h('button', { class: this.mode === 'masks' ? 'active' : '', onclick: () => this.setEditMode('masks') }, 'Masques noirs'),
    );

    const common = [
      rotate,
      check('Rétroprojection', o?.flipX ?? false, 'Projection par l\'arrière d\'un écran translucide : image en miroir', (v) => setOrientation({ rotate: o?.rotate ?? 0, flipX: v })),
      check('Mire', scene.output.testPattern, 'Grille de calage projetée sur le dessin', (v) => toggle('testPattern', v)),
      check('Dessin visible', scene.output.showPrint, 'Projette le trait du dessin pour vérifier qu\'il tombe sur le papier', (v) => toggle('showPrint', v)),
      modeTabs,
    ];

    if (this.mode === 'warp') {
      const grid = scene.calibration.grid;
      const kind = h(
        'select',
        { title: 'Type de déformation', onchange: (e: Event) => { this.setWarpKind(Number((e.target as HTMLSelectElement).value)); done(e); } },
        h('option', { value: 0, selected: !grid }, '4 coins'),
        ...GRID_SIZES.map((n) => h('option', { value: n, selected: grid?.cols === n }, `Grille ${n}x${n}`)),
      );
      return h(
        'div',
        { class: 'toolbar' },
        ...common,
        kind,
        h('button', { onclick: () => this.save({ corners: undefined, grid: undefined }), title: 'Remet le dessin au centre, droit, sans déformation' }, 'Ajuster au centre'),
        this.status,
      );
    }

    const masks = scene.calibration.masks ?? [];
    const sel = masks.find((m) => m.id === this.selectedMask);
    return h(
      'div',
      { class: 'toolbar' },
      ...common,
      h('button', { title: 'Tracer une zone où la lumière est coupée', onclick: () => this.startDraft('cut') }, '+ Zone noire'),
      h('button', { title: 'Tracer la seule zone éclairée (ex. intérieur du cadre) : tout le reste devient noir', onclick: () => this.startDraft('keep') }, '+ Zone visible'),
      sel && h('button', { title: 'Échanger zone noire et zone visible', onclick: () => this.updateMask(sel.id, { mode: sel.mode === 'cut' ? 'keep' : 'cut' }) }, 'Inverser'),
      sel && h('button', { class: 'danger', title: 'Suppr', onclick: () => this.removeMask(sel.id) }, 'Supprimer'),
      h('span', { class: 'hint' }, `${masks.length} masque${masks.length > 1 ? 's' : ''}`),
      this.status,
    );
  }

  setScene(scene: Scene): void {
    this.renderer.setScene(scene);
    const turned = JSON.stringify(scene.calibration.orientation) !== JSON.stringify(this.calibration.orientation);
    this.calibration = scene.calibration;
    if (this.selectedMask && !scene.calibration.masks?.some((m) => m.id === this.selectedMask)) this.selectedMask = null;
    if (turned) this.layout();
    else this.sync();
  }

  render(): void {
    this.renderer.render();
  }

  private setEditMode(mode: EditMode): void {
    this.mode = mode;
    this.draft = null;
    this.onToolbarChange?.();
    this.sync();
  }

  private hint(): void {
    this.status.textContent =
      this.mode === 'warp'
        ? 'Glisser un coin, un milieu de bord ou l\'intérieur. Flèches : coin choisi · Ctrl+flèches : tout · + / − : taille · Tab : coin suivant · Maj : plus vite'
        : this.draft
          ? 'Un clic par sommet ; double-clic, Entrée ou clic sur le premier point pour fermer · Échap : annuler'
          : 'Choisir un masque pour le modifier, glisser ses sommets ou son intérieur · Suppr : supprimer';
  }

  // --- Mise en page ------------------------------------------------------------

  private setProjectorSize(width: number, height: number): void {
    this.aspect = width / Math.max(1, height);
    this.box.title = `Projecteur : ${width}x${height}`;
    this.layout();
  }

  /**
   * La boîte a les proportions de l'image du projecteur, et elle est tournée comme lui :
   * on voit ce qui arrive sur le mur, et on déplace les points dans le même sens que sur le mur.
   */
  private layout(): void {
    const { clientWidth: w, clientHeight: hh } = this.area;
    if (!w || !hh) return;
    const o = this.calibration.orientation;
    const turned = (o?.rotate ?? 0) % 180 !== 0;
    const footAspect = wallAspect(this.aspect, o);
    const footW = Math.min(w, hh * footAspect);
    const footH = footW / footAspect;
    const width = turned ? footH : footW;
    const height = turned ? footW : footH;
    this.box.style.width = `${width}px`;
    this.box.style.height = `${height}px`;
    this.box.style.transform = `${o?.flipX ? 'scaleX(-1) ' : ''}rotate(${o?.rotate ?? 0}deg)`;
    this.renderer.resize(Math.round(width), Math.round(height));
    this.sync();
  }

  /** Vecteur vu à l'écran (vue du mur) vers le repère de l'image du projecteur. */
  private toProjector(dx: number, dy: number): [number, number] {
    const o = this.calibration.orientation;
    const x = o?.flipX ? -dx : dx;
    const a = ((o?.rotate ?? 0) * Math.PI) / 180;
    return [x * Math.cos(a) + dy * Math.sin(a), -x * Math.sin(a) + dy * Math.cos(a)];
  }

  /** Position d'un pointeur en coordonnées normalisées de l'image du projecteur. */
  private pointerToProjector(e: { clientX: number; clientY: number }): Point {
    const r = this.box.getBoundingClientRect();
    const [lx, ly] = this.toProjector(e.clientX - (r.left + r.width / 2), e.clientY - (r.top + r.height / 2));
    return [lx / this.box.offsetWidth + 0.5, ly / this.box.offsetHeight + 0.5];
  }

  // --- Déformation -------------------------------------------------------------

  /** Passe en 4 coins (n = 0) ou en grille n x n, en partant de la déformation actuelle. */
  private setWarpKind(n: number): void {
    const warp = this.renderer.warp();
    const corners = this.cornersOf(warp);
    this.save(n ? { corners, grid: gridFromWarp(warp, n, n) } : { corners, grid: undefined });
  }

  private cornersOf(warp: WarpFn): Corners {
    return [warp(0, 0), warp(1, 0), warp(1, 1), warp(0, 1)];
  }

  private commitPoints(key = 'calibration'): void {
    const g = this.calibration.grid;
    if (g) this.save({ grid: { ...g, points: this.points } }, key);
    else this.save({ corners: this.points as Corners }, key);
  }

  /** Déplace tous les points (ou les points donnés) depuis leur position de départ. */
  private translate(from: Point[], indices: number[], dx: number, dy: number): void {
    for (const i of indices) this.points[i] = [from[i]![0] + dx, from[i]![1] + dy];
  }

  private scaleAll(k: number): void {
    const n = this.points.length;
    const cx = this.points.reduce((s, p) => s + p[0], 0) / n;
    const cy = this.points.reduce((s, p) => s + p[1], 0) / n;
    // Échelle mesurée en pixels d'écran : l'image grandit sans se déformer.
    this.points = this.points.map(([x, y]) => [cx + (x - cx) * k, cy + (y - cy) * k]);
    this.commitPoints();
  }

  // --- Masques noirs -----------------------------------------------------------

  private startDraft(mode: OutputMask['mode']): void {
    this.mode = 'masks';
    this.draft = { mode, points: [] };
    this.selectedMask = null;
    this.onToolbarChange?.();
    this.sync();
  }

  private closeDraft(): void {
    const d = this.draft;
    if (!d) return;
    this.draft = null;
    if (d.points.length >= 3) {
      const id = `masque-${Date.now().toString(36)}`;
      this.selectedMask = id;
      this.save({ masks: [...(this.calibration.masks ?? []), { id, mode: d.mode, points: d.points }] });
      this.onToolbarChange?.();
    }
    this.sync();
  }

  private updateMask(id: string, patch: Partial<OutputMask>, key?: string): void {
    this.save({ masks: (this.calibration.masks ?? []).map((m) => (m.id === id ? { ...m, ...patch } : m)) }, key);
    if (!key) this.onToolbarChange?.();
  }

  private removeMask(id: string): void {
    const masks = (this.calibration.masks ?? []).filter((m) => m.id !== id);
    this.selectedMask = null;
    this.save({ masks: masks.length ? masks : undefined });
    this.onToolbarChange?.();
  }

  private selectMask(id: string | null): void {
    if (this.selectedMask === id) return;
    this.selectedMask = id;
    this.onToolbarChange?.();
    this.sync();
  }

  // --- Saisie ------------------------------------------------------------------

  /**
   * Démarre un glisser : `move` reçoit le déplacement en coordonnées du projecteur.
   * On écoute la fenêtre : poignées et SVG sont redessinés à chaque mise à jour.
   */
  private startDrag(e: PointerEvent, move: Drag['move']): void {
    e.preventDefault();
    e.stopPropagation();
    const start = this.pointerToProjector(e);
    const onMove = (ev: PointerEvent) => {
      // Relâché hors de la fenêtre : on termine le geste au lieu de le laisser collé.
      if (ev.buttons === 0) return onUp();
      const p = this.pointerToProjector(ev);
      move(p[0] - start[0], p[1] - start[1]);
    };
    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      window.removeEventListener('blur', onUp);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
    window.addEventListener('blur', onUp);
  }

  private onBoxDown(e: PointerEvent): void {
    if (this.mode !== 'masks' || !this.draft || e.button !== 0) return;
    const p = this.pointerToProjector(e);
    const first = this.draft.points[0];
    const px = (q: Point) => Math.hypot((q[0] - p[0]) * this.box.offsetWidth, (q[1] - p[1]) * this.box.offsetHeight);
    if (first && this.draft.points.length >= 3 && px(first) < 10) this.closeDraft();
    else this.draft.points.push(p);
    this.sync();
  }

  private onBoxMove(e: PointerEvent): void {
    if (!this.draft) return;
    this.hover = this.pointerToProjector(e);
    this.drawOverlay();
  }

  private onKey(e: KeyboardEvent): void {
    if (!this.visible) return;
    const t = e.target as HTMLElement;
    if (t instanceof HTMLInputElement && (t.type === 'text' || t.type === 'number')) return;
    const keys = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Tab', 'Enter', 'Escape', 'Delete', 'Backspace', '+', '-', '='];
    if (!keys.includes(e.key)) return;
    // Un menu ou un bouton qui avait le focus le rend : la touche est pour nous.
    if (t instanceof HTMLSelectElement || t instanceof HTMLInputElement || t instanceof HTMLButtonElement) t.blur();
    e.preventDefault();
    e.stopImmediatePropagation();

    if (this.mode === 'masks') {
      if (e.key === 'Enter') this.closeDraft();
      else if (e.key === 'Escape') { this.draft = null; this.sync(); }
      else if ((e.key === 'Delete' || e.key === 'Backspace') && this.selectedMask) this.removeMask(this.selectedMask);
      return;
    }

    if (e.key === 'Tab') {
      const n = this.points.length;
      this.select((this.selected + (e.shiftKey ? n - 1 : 1)) % n);
      return;
    }
    if (e.key === '+' || e.key === '=' || e.key === '-') {
      this.scaleAll(e.key === '-' ? 1 / (e.shiftKey ? 1.02 : 1.005) : e.shiftKey ? 1.02 : 1.005);
      return;
    }
    const step = e.shiftKey ? NUDGE_FAST : NUDGE;
    const d: Record<string, Point> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
    const delta = d[e.key];
    if (!delta) return;
    // Les flèches suivent le mur, pas l'image du projecteur.
    const [dx, dy] = this.toProjector(delta[0] * this.box.offsetWidth, delta[1] * this.box.offsetHeight);
    const mx = dx / this.box.offsetWidth, my = dy / this.box.offsetHeight;
    const targets = e.ctrlKey || e.metaKey ? this.points.map((_, i) => i) : [this.selected];
    for (const i of targets) this.points[i] = [this.points[i]![0] + mx, this.points[i]![1] + my];
    this.commitPoints();
  }

  private select(i: number): void {
    this.selected = i;
    this.drawHandles();
  }

  // --- Affichage ---------------------------------------------------------------

  private sync(): void {
    const warp = this.renderer.warp();
    this.points = this.calibration.grid ? structuredClone(this.calibration.grid.points) : this.cornersOf(warp);
    this.selected = Math.min(this.selected, this.points.length - 1);
    this.drawOverlay(warp);
    this.drawHandles();
    this.hint();
    this.box.classList.toggle('auto', !this.calibration.corners && !this.calibration.grid);
    this.box.classList.toggle('drawing', Boolean(this.draft));
  }

  private outline(warp: WarpFn): Point[] {
    const n = 24;
    const side = (f: (t: number) => Point) => Array.from({ length: n }, (_, k) => f(k / n));
    return [...side((t) => warp(t, 0)), ...side((t) => warp(1, t)), ...side((t) => warp(1 - t, 1)), ...side((t) => warp(0, 1 - t))];
  }

  /** Contour de l'image, lignes de la grille et masques, en SVG dans le repère du projecteur. */
  private drawOverlay(warp = this.renderer.warp()): void {
    const pts = (p: Point[]) => p.map((q) => q.join(',')).join(' ');
    const out: string[] = [];
    if (this.mode === 'warp') {
      out.push(`<polygon class="body" points="${pts(this.outline(warp))}"/>`);
      const g = this.calibration.grid;
      if (g) {
        const steps = 24;
        for (let i = 1; i < g.cols - 1; i++) out.push(`<polyline points="${pts(Array.from({ length: steps + 1 }, (_, k) => warp(i / (g.cols - 1), k / steps)))}"/>`);
        for (let j = 1; j < g.rows - 1; j++) out.push(`<polyline points="${pts(Array.from({ length: steps + 1 }, (_, k) => warp(k / steps, j / (g.rows - 1))))}"/>`);
      }
    } else {
      out.push(`<polygon class="ghost" points="${pts(this.outline(warp))}"/>`);
      for (const m of this.calibration.masks ?? [])
        out.push(`<polygon class="mask ${m.mode}${m.id === this.selectedMask ? ' selected' : ''}" data-id="${m.id}" points="${pts(m.points)}"/>`);
      if (this.draft?.points.length) {
        const p = this.hover ? [...this.draft.points, this.hover] : this.draft.points;
        out.push(`<polyline class="draft ${this.draft.mode}" points="${pts(p)}"/>`);
      }
    }
    this.svg.innerHTML = out.join('');

    const body = this.svg.querySelector<SVGPolygonElement>('polygon.body');
    body?.addEventListener('pointerdown', (e) => {
      const from = structuredClone(this.points);
      const all = from.map((_, i) => i);
      this.startDrag(e, (dx, dy) => { this.translate(from, all, dx, dy); this.commitPoints('calibration-move'); });
    });
    for (const el of this.svg.querySelectorAll<SVGPolygonElement>('polygon.mask')) {
      el.addEventListener('pointerdown', (e) => {
        if (this.draft) return;
        const id = el.dataset.id!;
        this.selectMask(id);
        const from = structuredClone(this.calibration.masks!.find((m) => m.id === id)!.points);
        this.startDrag(e, (dx, dy) => this.updateMask(id, { points: from.map(([x, y]) => [x + dx, y + dy]) }, `mask-${id}`));
      });
    }
  }

  private handle(x: number, y: number, cls: string, title: string, onDown: (e: PointerEvent) => void): HTMLElement {
    const el = h('div', { class: cls, title });
    el.style.left = `${x * 100}%`;
    el.style.top = `${y * 100}%`;
    el.addEventListener('pointerdown', onDown);
    return el;
  }

  private drawHandles(): void {
    const els: HTMLElement[] = [];
    if (this.mode === 'warp') {
      const g = this.calibration.grid;
      this.points.forEach(([x, y], i) => {
        const title = g ? `Point ${(i % g.cols) + 1}, ${Math.floor(i / g.cols) + 1}` : CORNER_NAMES[i]!;
        const cls = `corner${g ? ' small' : ''}${i === this.selected ? ' selected' : ''}`;
        els.push(this.handle(x, y, cls, title, (e) => {
          this.select(i);
          const from = structuredClone(this.points);
          this.startDrag(e, (dx, dy) => { this.translate(from, [i], dx, dy); this.commitPoints(); });
        }));
      });
      // Milieux de bord (4 coins seulement) : étirer un côté en déplaçant ses deux coins.
      if (!g)
        for (let k = 0; k < 4; k++) {
          const a = this.points[k]!, b = this.points[(k + 1) % 4]!;
          els.push(this.handle((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, 'edge', EDGE_NAMES[k]!, (e) => {
            const from = structuredClone(this.points);
            this.startDrag(e, (dx, dy) => { this.translate(from, [k, (k + 1) % 4], dx, dy); this.commitPoints('calibration-edge'); });
          }));
        }
    } else if (!this.draft) {
      const m = this.calibration.masks?.find((x) => x.id === this.selectedMask);
      m?.points.forEach(([x, y], i) =>
        els.push(this.handle(x, y, 'corner small', `Sommet ${i + 1}`, (e) => {
          const from = structuredClone(m.points);
          this.startDrag(e, (dx, dy) => {
            const next = structuredClone(from);
            next[i] = [from[i]![0] + dx, from[i]![1] + dy];
            this.updateMask(m.id, { points: next }, `mask-${m.id}`);
          });
        })),
      );
    } else {
      this.draft.points.forEach(([x, y]) => els.push(this.handle(x, y, 'corner small draft-point', '', () => {})));
    }
    this.handleLayer.replaceChildren(...els);
  }
}
