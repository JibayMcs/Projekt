import * as THREE from 'three';
import {
  allEffects,
  effectsVersion,
  getEffect,
  MAX_EFFECT_STACK,
  ModulationEngine,
  SILENCE,
  type AudioFrame,
  type LinkState,
  type Scene,
} from '@projekt/core';
import { compositeFragment, fullscreenVertex, outputFragment, REGION_ROWS } from './shaders.ts';
import { calibrationWarp, type WarpFn } from './warp.ts';

export type RenderMode =
  /** Console : dessin non déformé, papier simulé. */
  | 'preview'
  /** Sortie projecteur : lumière seule, déformée selon le calage. */
  | 'projector';

export interface RendererOptions {
  mode: RenderMode;
  /** Transforme un chemin de fichier de la scène en URL chargeable par le navigateur. */
  resolveAsset: (path: string) => string;
}

/** Carte d'index des régions : un octet par pixel, ligne par ligne depuis le haut. */
export interface IndexMap {
  width: number;
  height: number;
  data: Uint8Array;
}

export interface Cursor {
  /** Position dans le dessin, 0..1, y vers le bas. */
  x: number;
  y: number;
  /** Rayon, en part du grand côté du dessin. */
  radius: number;
}

/** Résolution maximale de l'image intermédiaire : le dessin est gardé à sa taille native jusque-là. */
const MAX_COMPOSITE_SIDE = 4096;
/** Médias (images, vidéos) affichables en même temps : un sampler par case. */
const MEDIA_SLOTS = 4;
const VIDEO_EXT = /\.(mp4|webm|mov|m4v|ogv)$/i;

interface MediaEntry {
  texture: THREE.Texture;
  aspect: number;
  video?: HTMLVideoElement;
}
/** Subdivisions du maillage de sortie : assez pour qu'une perspective reste juste. */
const WARP_SEGMENTS = 48;

/** Décode le canal rouge d'une image en carte d'index. */
export async function decodeIndexMap(url: string): Promise<IndexMap> {
  const blob = await (await fetch(url)).blob();
  const bmp = await createImageBitmap(blob, { colorSpaceConversion: 'none', premultiplyAlpha: 'none' });
  const c = new OffscreenCanvas(bmp.width, bmp.height);
  const ctx = c.getContext('2d', { willReadFrequently: true })!;
  ctx.drawImage(bmp, 0, 0);
  const rgba = ctx.getImageData(0, 0, bmp.width, bmp.height).data;
  const data = new Uint8Array(bmp.width * bmp.height);
  for (let i = 0; i < data.length; i++) data[i] = rgba[i * 4]!;
  return { width: bmp.width, height: bmp.height, data };
}

export class ProjektRenderer {
  readonly gl: THREE.WebGLRenderer;
  private readonly opts: RendererOptions;
  private readonly camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
  private readonly quad = new THREE.PlaneGeometry(2, 2);
  private readonly warpGeometry = new THREE.BufferGeometry();
  private readonly masks = new THREE.Group();
  private readonly maskMaterial = new THREE.MeshBasicMaterial({ color: 0x000000, depthTest: false, side: THREE.DoubleSide });

  private readonly compositeScene = new THREE.Scene();
  private readonly outputScene = new THREE.Scene();
  private readonly compositeMat: THREE.ShaderMaterial;
  private readonly outputMat: THREE.ShaderMaterial;
  private target: THREE.WebGLRenderTarget;

  private readonly regionData = new Float32Array(256 * REGION_ROWS * 4);
  private readonly regionTex: THREE.DataTexture;
  private maskTex: THREE.DataTexture | null = null;
  private mask: IndexMap | null = null;
  private readonly modulations = new ModulationEngine();
  private readonly loader = new THREE.TextureLoader();

  private scene: Scene | null = null;
  private printKey: string | undefined;
  private maskKey: string | undefined;
  private printSize: THREE.Vector2 | null = null;
  private audio: AudioFrame = SILENCE;
  private link: LinkState | undefined;
  /** Horloge manuelle (secondes) ; null = horloge normale. */
  private manualClock: number | null = null;
  private readonly exportScene = new THREE.Scene();
  /** Cible et tampons de l'export, réutilisés tant que la taille ne change pas. */
  private exportTarget: THREE.WebGLRenderTarget | null = null;
  private exportBuffers: Uint8Array[] = [];
  private exportBufferIndex = 0;
  private exportRow = new Uint8Array(0);
  private readonly exportGeometry = new THREE.BufferGeometry();
  private readonly timer = new THREE.Timer();
  private onSize?: (w: number, h: number) => void;
  private warpDirty = true;
  private shaderVersion = 0;
  /** Boîte englobante de chaque index de région (x0, y0, x1, y1 en 0..1, y vers le bas). */
  private readonly boxes = new Float32Array(256 * 4);
  private boxesDirty = false;
  private boxesTime = 0;
  private readonly media = new Map<string, MediaEntry>();
  private readonly mediaSlots: (string | null)[] = new Array(MEDIA_SLOTS).fill(null);

  constructor(canvas: HTMLCanvasElement, opts: RendererOptions) {
    this.opts = opts;
    this.gl = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: false });
    this.gl.setPixelRatio(opts.mode === 'projector' ? 1 : window.devicePixelRatio);
    this.gl.setClearColor(0x000000, 1);

    this.regionTex = new THREE.DataTexture(this.regionData, 256, REGION_ROWS, THREE.RGBAFormat, THREE.FloatType);
    this.regionTex.magFilter = this.regionTex.minFilter = THREE.NearestFilter;
    this.regionTex.needsUpdate = true;

    this.target = this.makeTarget();

    this.compositeMat = new THREE.ShaderMaterial({
      vertexShader: fullscreenVertex,
      // Effets intégrés pour commencer ; le premier rendu installe les modules vérifiés.
      fragmentShader: compositeFragment(allEffects().filter((m) => m.builtin)),
      uniforms: {
        uPrint: { value: null },
        uMask: { value: null },
        uRegions: { value: this.regionTex },
        uHasPrint: { value: false },
        uHasMask: { value: false },
        uTime: { value: 0 },
        uPrintMix: { value: 0 },
        uSimulatePaper: { value: opts.mode === 'preview' },
        uCursor: { value: new THREE.Vector4(0, 0, 0, 0) },
        uFocus: { value: -1 },
        uDim: { value: 0.25 },
        uDrawingSize: { value: new THREE.Vector2(1600, 1000) },
        uBackgroundImage: { value: false },
        uMedia0: { value: null },
        uMedia1: { value: null },
        uMedia2: { value: null },
        uMedia3: { value: null },
      },
    });
    this.shaderVersion = -1;
    this.outputMat = new THREE.ShaderMaterial({
      vertexShader: fullscreenVertex,
      fragmentShader: outputFragment,
      uniforms: {
        uComposite: { value: this.target.texture },
        uBrightness: { value: 1 },
        uContrast: { value: 1 },
        uGamma: { value: 1 },
        uBlack: { value: 0 },
        uTestPattern: { value: false },
        uPrintSize: { value: new THREE.Vector2(1600, 1000) },
      },
    });
    this.compositeScene.add(new THREE.Mesh(this.quad, this.compositeMat));
    this.outputScene.add(new THREE.Mesh(this.warpGeometry, this.outputMat));
    // Les masques noirs sont dessinés par-dessus, dans l'espace du projecteur.
    this.masks.renderOrder = 1;
    this.outputScene.add(this.masks);
    // Rendu d'export : un quad plein cadre, sans calage ni masques. Les uv suivent le maillage de
    // sortie (v = 0 en haut) pour que le shader de sortie lise la composition dans le bon sens.
    this.exportGeometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array([-1, 1, 0, 1, 1, 0, -1, -1, 0, 1, -1, 0]), 3));
    this.exportGeometry.setAttribute('uv', new THREE.BufferAttribute(new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), 2));
    this.exportGeometry.setIndex([0, 2, 1, 1, 2, 3]);
    this.exportScene.add(new THREE.Mesh(this.exportGeometry, this.outputMat));
  }

  /**
   * Horloge manuelle : si `t` (secondes) est donné, uTime, le temps des modulations et celui de l'état
   * link valent `t` (rendu déterministe, relecture d'une capture). `null` rend l'horloge normale.
   */
  setManualClock(t: number | null): void {
    this.manualClock = t;
  }

  /** Fondu au noir de la sortie, de 0 (image normale) à 1 (noir), appliqué dans la passe de sortie. */
  setBlack(v: number): void {
    this.outputMat.uniforms.uBlack!.value = Math.min(1, Math.max(0, v));
  }

  /** Instant de l'état link : celui de l'horloge manuelle, sinon l'horloge murale. */
  private linkNow(): number {
    return this.manualClock ?? Date.now() / 1000;
  }

  /** Appelé quand les dimensions du dessin changent (pour adapter l'aperçu). */
  onDrawingSize(cb: (w: number, h: number) => void): void {
    this.onSize = cb;
  }

  setAudio(frame: AudioFrame): void {
    this.audio = frame;
  }

  /** État Projekt Link (Ableton) pour les sources de modulation link.*. */
  setLink(state: LinkState): void {
    this.link = state;
  }

  /** Croix de visée projetée sur le papier (null pour la masquer). */
  setCursor(c: Cursor | null): void {
    const u = this.compositeMat.uniforms.uCursor!.value as THREE.Vector4;
    if (c) u.set(c.x, c.y, c.radius, 1);
    else u.w = 0;
  }

  /** Met en avant une région (les autres sont atténuées), ou aucune avec -1. */
  setFocus(index: number, dim = 0.25): void {
    this.compositeMat.uniforms.uFocus!.value = index;
    this.compositeMat.uniforms.uDim!.value = dim;
  }

  setScene(scene: Scene): void {
    const prev = this.scene;
    this.scene = scene;
    const rev = scene.assets.revision;
    const printKey = scene.assets.print && `${scene.assets.print}?v=${rev}`;
    const maskKey = scene.assets.mask && `${scene.assets.mask}?v=${rev}`;
    if (printKey !== this.printKey) {
      this.printKey = printKey;
      this.loadPrint(scene.assets.print, rev);
    }
    if (maskKey !== this.maskKey) {
      this.maskKey = maskKey;
      if (scene.assets.mask) {
        const key = maskKey;
        decodeIndexMap(`${this.opts.resolveAsset(scene.assets.mask)}?v=${rev}`).then(
          (m) => key === this.maskKey && this.setIndexMap(m),
          (err) => console.error(`Impossible de charger ${scene.assets.mask}`, err),
        );
      } else {
        this.setIndexMap(null);
      }
    }

    const o = scene.output;
    const u = this.outputMat.uniforms;
    u.uBrightness!.value = o.brightness;
    u.uContrast!.value = o.contrast;
    u.uGamma!.value = o.gamma;
    u.uTestPattern!.value = o.testPattern;
    this.compositeMat.uniforms.uPrintMix!.value = o.showPrint ? 1 : 0;
    this.compositeMat.uniforms.uBackgroundImage!.value = o.background === 'image';
    if (prev?.calibration !== scene.calibration) this.warpDirty = true;
  }

  /** Remplace la carte d'index (chargement d'un fichier ou édition). */
  setIndexMap(m: IndexMap | null): void {
    this.maskTex?.dispose();
    this.maskTex = null;
    this.mask = m;
    const u = this.compositeMat.uniforms;
    if (m) {
      // Copie : l'éditeur garde sa propre carte et n'envoie que les zones modifiées.
      const data = m.data.slice();
      this.mask = { ...m, data };
      this.maskTex = new THREE.DataTexture(data, m.width, m.height, THREE.RedFormat, THREE.UnsignedByteType);
      this.maskTex.magFilter = this.maskTex.minFilter = THREE.NearestFilter;
      this.maskTex.unpackAlignment = 1;
      this.maskTex.needsUpdate = true;
    }
    u.uMask!.value = this.maskTex;
    u.uHasMask!.value = Boolean(m);
    this.computeBoxes();
    this.updateDrawingSize();
  }

  /** Recopie un rectangle modifié de la carte d'index (édition en direct). */
  patchIndexMap(x: number, y: number, w: number, h: number, data: Uint8Array): void {
    const m = this.mask;
    if (!m || !this.maskTex) return;
    for (let r = 0; r < h; r++) m.data.set(data.subarray(r * w, (r + 1) * w), (y + r) * m.width + x);
    this.maskTex.needsUpdate = true;
    this.boxesDirty = true;
  }

  /** Boîtes englobantes des régions : un passage sur la carte d'index. */
  private computeBoxes(): void {
    const b = this.boxes;
    b.fill(0);
    const m = this.mask;
    this.boxesDirty = false;
    this.boxesTime = performance.now();
    if (!m) return;
    const minX = new Int32Array(256).fill(m.width), minY = new Int32Array(256).fill(m.height);
    const maxX = new Int32Array(256).fill(-1), maxY = new Int32Array(256).fill(-1);
    for (let y = 0; y < m.height; y++) {
      const row = y * m.width;
      for (let x = 0; x < m.width; x++) {
        const v = m.data[row + x]!;
        if (!v) continue;
        if (x < minX[v]!) minX[v] = x;
        if (x > maxX[v]!) maxX[v] = x;
        if (y < minY[v]!) minY[v] = y;
        if (y > maxY[v]!) maxY[v] = y;
      }
    }
    for (let v = 1; v < 256; v++) {
      if (maxX[v]! < 0) continue;
      b.set([minX[v]! / m.width, minY[v]! / m.height, (maxX[v]! + 1) / m.width, (maxY[v]! + 1) / m.height], v * 4);
    }
  }

  /** Charge (une fois) une image ou une vidéo utilisée par une région. */
  private mediaFor(path: string): MediaEntry | undefined {
    const hit = this.media.get(path);
    if (hit) return hit;
    const url = this.opts.resolveAsset(path);
    if (VIDEO_EXT.test(path)) {
      const video = document.createElement('video');
      Object.assign(video, { src: url, loop: true, muted: true, playsInline: true, crossOrigin: 'anonymous', autoplay: true });
      const entry: MediaEntry = { texture: new THREE.VideoTexture(video), aspect: 16 / 9, video };
      video.addEventListener('loadedmetadata', () => (entry.aspect = video.videoWidth / Math.max(1, video.videoHeight)));
      video.play().catch((e) => console.error(`Lecture impossible : ${path}`, e));
      this.media.set(path, entry);
      return entry;
    }
    const entry: MediaEntry = { texture: new THREE.Texture(), aspect: 1 };
    this.media.set(path, entry);
    this.loader.load(
      url,
      (tex) => {
        entry.texture = tex;
        const img = tex.image as { width: number; height: number };
        entry.aspect = img.width / Math.max(1, img.height);
      },
      undefined,
      (err) => console.error(`Impossible de charger ${path}`, err),
    );
    return entry;
  }

  /** Attribue une case de sampler à chaque média utilisé, et libère les autres. */
  private assignMedia(scene: Scene): Map<string, number> {
    const used = [...new Set(scene.regions.filter((r) => r.enabled && r.source === 'media' && r.media).map((r) => r.media!))];
    const slots = new Map<string, number>();
    used.slice(0, MEDIA_SLOTS).forEach((path, i) => {
      slots.set(path, i);
      this.compositeMat.uniforms[`uMedia${i}`]!.value = this.mediaFor(path)?.texture ?? null;
    });
    for (const [path, entry] of this.media) {
      if (used.includes(path)) continue;
      entry.video?.pause();
      entry.video?.removeAttribute('src');
      entry.texture.dispose();
      this.media.delete(path);
    }
    return slots;
  }

  resize(width: number, height: number): void {
    this.gl.setSize(width, height, false);
    this.warpDirty = true;
  }

  /** Taille du dessin : celle du print, sinon celle du masque (feuille blanche). */
  get drawingSize(): { width: number; height: number } {
    if (this.printSize) return { width: this.printSize.x, height: this.printSize.y };
    if (this.mask) return { width: this.mask.width, height: this.mask.height };
    return { width: 1600, height: 1000 };
  }

  /** Déformation effective du dessin vers l'image projetée. */
  warp(): WarpFn {
    if (this.opts.mode === 'preview') return (u, v) => [u, v];
    const { width, height } = this.drawingSize;
    const c = this.gl.domElement;
    return calibrationWarp(this.scene?.calibration ?? {}, width / height, c.width / Math.max(1, c.height));
  }

  /** Rend une image. À appeler dans une boucle requestAnimationFrame. */
  render(): void {
    this.prepareFrame();
    this.gl.setRenderTarget(null);
    this.gl.clear();
    this.gl.render(this.outputScene, this.camera);
  }

  /**
   * Rend une image pour l'export, sans calage (ni déformation ni masques noirs), à la taille donnée,
   * et renvoie ses pixels RGBA (width * height * 4 octets). Les lignes sont rangées de haut en bas
   * (première ligne = haut de l'image), l'ordre attendu par ffmpeg (`-f rawvideo -pix_fmt rgba`) :
   * readRenderTargetPixels lit de bas en haut, on retourne donc les lignes ici. Passer
   * `flipY = false` pour obtenir l'ordre brut d'OpenGL (image à l'envers pour ffmpeg).
   * Le fondu au noir (setBlack) et l'horloge manuelle s'appliquent.
   */
  renderFrame(width: number, height: number, flipY = true): Uint8Array {
    this.prepareFrame();
    const rt = this.exportRenderTarget(width, height);
    const pixels = this.nextExportBuffer(width, height);
    this.fitExportGeometry(width, height);
    try {
      this.gl.setRenderTarget(rt);
      this.gl.clear();
      this.gl.render(this.exportScene, this.camera);
      this.gl.readRenderTargetPixels(rt, 0, 0, width, height, pixels);
    } finally {
      this.gl.setRenderTarget(null);
    }
    if (!flipY) return pixels;
    // Retournement sur place : une seule ligne de travail, aucune copie de l'image entière.
    const row = width * 4;
    if (this.exportRow.length !== row) this.exportRow = new Uint8Array(row);
    const tmp = this.exportRow;
    for (let y = 0, z = height - 1; y < z; y++, z--) {
      const a = pixels.subarray(y * row, (y + 1) * row);
      const b = pixels.subarray(z * row, (z + 1) * row);
      tmp.set(a);
      a.set(b);
      b.set(tmp);
    }
    return pixels;
  }

  /**
   * Cadre le dessin dans l'image exportée sans le déformer : il est centré, avec des bandes noires
   * si ses proportions diffèrent de celles du clip (le reste de l'image est effacé en noir).
   */
  private fitExportGeometry(width: number, height: number): void {
    const d = this.drawingSize;
    const drawingAspect = d.width / Math.max(1, d.height);
    const frameAspect = width / Math.max(1, height);
    const sx = drawingAspect >= frameAspect ? 1 : drawingAspect / frameAspect;
    const sy = drawingAspect >= frameAspect ? frameAspect / drawingAspect : 1;
    const pos = this.exportGeometry.getAttribute('position') as THREE.BufferAttribute;
    if (pos.getX(1) === sx && pos.getY(0) === sy) return;
    pos.set([-sx, sy, 0, sx, sy, 0, -sx, -sy, 0, sx, -sy, 0]);
    pos.needsUpdate = true;
  }

  /** Cible de rendu de l'export à la taille demandée (recréée seulement si la taille change). */
  private exportRenderTarget(width: number, height: number): THREE.WebGLRenderTarget {
    const rt = this.exportTarget;
    if (rt && rt.width === width && rt.height === height) return rt;
    rt?.dispose();
    this.exportBuffers = [];
    this.exportTarget = new THREE.WebGLRenderTarget(width, height, { depthBuffer: false, type: THREE.UnsignedByteType, format: THREE.RGBAFormat });
    return this.exportTarget;
  }

  /**
   * Tampon de pixels de l'image suivante. Deux tampons alternés : l'image précédente, encore en route
   * vers ffmpeg, n'est jamais écrasée par la suivante.
   */
  private nextExportBuffer(width: number, height: number): Uint8Array {
    if (this.exportBuffers.length !== 2) this.exportBuffers = [new Uint8Array(width * height * 4), new Uint8Array(width * height * 4)];
    this.exportBufferIndex ^= 1;
    return this.exportBuffers[this.exportBufferIndex]!;
  }

  /** Passe 1 (composition dans l'espace du dessin), commune au rendu écran et au rendu d'export. */
  private prepareFrame(): void {
    this.timer.update();
    const t = this.manualClock ?? this.timer.getElapsed();
    this.compositeMat.uniforms.uTime!.value = t;
    // Un module ajouté ou modifié : on reconstruit le shader.
    if (this.shaderVersion !== effectsVersion()) {
      this.shaderVersion = effectsVersion();
      this.compositeMat.fragmentShader = compositeFragment(this.workingModules());
      this.compositeMat.needsUpdate = true;
    }
    // Pendant la peinture, les boîtes sont recalculées au plus deux fois par seconde.
    if (this.boxesDirty && performance.now() - this.boxesTime > 500) this.computeBoxes();
    if (this.scene) this.updateRegionTable(this.scene, t);
    if (this.warpDirty) this.buildWarpMesh();

    this.gl.setRenderTarget(this.target);
    this.gl.render(this.compositeScene, this.camera);
    this.gl.setRenderTarget(null);
  }

  /**
   * Modules à compiler : tous, sauf ceux dont le GLSL ne compile pas. Un module invalide
   * (fichier modifié à la main) est écarté et signalé au lieu de rendre la sortie noire.
   */
  private workingModules(): ReturnType<typeof allEffects> {
    const all = allEffects();
    if (!this.checkModules(all)) return all;
    const builtins = all.filter((m) => m.builtin);
    const bad = all.filter((m) => !m.builtin && this.checkModules([...builtins, m]));
    console.error(`Effets ignorés, GLSL invalide : ${bad.map((m) => m.type).join(', ')}`);
    return all.filter((m) => !bad.includes(m));
  }

  /**
   * Compile le shader avec une liste de modules donnée, sans rien changer à l'affichage.
   * Renvoie le journal d'erreur du compilateur GLSL, ou null si tout compile.
   */
  checkModules(modules: Parameters<typeof compositeFragment>[0]): string | null {
    const mat = new THREE.ShaderMaterial({
      vertexShader: fullscreenVertex,
      fragmentShader: compositeFragment(modules),
      uniforms: THREE.UniformsUtils.clone(this.compositeMat.uniforms),
    });
    const scene = new THREE.Scene().add(new THREE.Mesh(this.quad, mat));
    // Three ne contrôle un shader qu'à sa première utilisation : on fait un vrai rendu d'essai.
    const probe = new THREE.WebGLRenderTarget(1, 1, { depthBuffer: false });
    let error: string | null = null;
    const previous = this.gl.debug.onShaderError;
    const previousTarget = this.gl.getRenderTarget();
    this.gl.debug.onShaderError = (gl, program, _vs, fs) => {
      error = gl.getShaderInfoLog(fs) || gl.getProgramInfoLog(program) || 'Erreur de compilation du shader';
    };
    try {
      this.gl.setRenderTarget(probe);
      this.gl.render(scene, this.camera);
    } finally {
      this.gl.setRenderTarget(previousTarget);
      this.gl.debug.onShaderError = previous;
      mat.dispose();
      probe.dispose();
    }
    return error;
  }

  /** Rend puis capture immédiatement le canevas (le tampon est encore valide dans la même tâche). */
  snapshot(): string {
    this.render();
    return this.gl.domElement.toDataURL('image/png');
  }

  dispose(): void {
    this.target.dispose();
    this.exportTarget?.dispose();
    this.regionTex.dispose();
    this.maskTex?.dispose();
    this.compositeMat.dispose();
    this.outputMat.dispose();
    this.quad.dispose();
    this.warpGeometry.dispose();
    this.exportGeometry.dispose();
    for (const m of this.masks.children) (m as THREE.Mesh).geometry.dispose();
    this.maskMaterial.dispose();
    for (const e of this.media.values()) {
      e.video?.pause();
      e.texture.dispose();
    }
    this.gl.dispose();
  }

  private makeTarget(): THREE.WebGLRenderTarget {
    const { width, height } = this.drawingSize;
    const cap = Math.min(MAX_COMPOSITE_SIDE, this.gl.capabilities.maxTextureSize);
    const k = Math.min(1, cap / Math.max(width, height));
    // Mipmaps + anisotropie : un trait fin reste net quand l'image est réduite ou vue en biais.
    const t = new THREE.WebGLRenderTarget(Math.round(width * k), Math.round(height * k), {
      depthBuffer: false,
      generateMipmaps: true,
      minFilter: THREE.LinearMipmapLinearFilter,
      magFilter: THREE.LinearFilter,
    });
    t.texture.anisotropy = this.gl.capabilities.getMaxAnisotropy();
    return t;
  }

  private updateDrawingSize(): void {
    const { width, height } = this.drawingSize;
    (this.compositeMat.uniforms.uDrawingSize!.value as THREE.Vector2).set(width, height);
    (this.outputMat.uniforms.uPrintSize!.value as THREE.Vector2).set(width, height);
    if (this.target.width / this.target.height !== width / height) {
      this.target.dispose();
      this.target = this.makeTarget();
      this.outputMat.uniforms.uComposite!.value = this.target.texture;
    }
    this.warpDirty = true;
    this.onSize?.(width, height);
  }

  /** Maillage de sortie : chaque sommet porte sa position projetée et sa coordonnée dans le dessin. */
  private buildWarpMesh(): void {
    this.warpDirty = false;
    const n = WARP_SEGMENTS;
    const warp = this.warp();
    const pos = new Float32Array((n + 1) * (n + 1) * 3);
    const uv = new Float32Array((n + 1) * (n + 1) * 2);
    for (let j = 0; j <= n; j++)
      for (let i = 0; i <= n; i++) {
        const k = j * (n + 1) + i;
        const u = i / n, v = j / n;
        const [x, y] = warp(u, v);
        pos.set([x * 2 - 1, 1 - y * 2, 0], k * 3);
        uv.set([u, v], k * 2);
      }
    const index: number[] = [];
    for (let j = 0; j < n; j++)
      for (let i = 0; i < n; i++) {
        const a = j * (n + 1) + i, b = a + 1, c = a + n + 1, d = c + 1;
        index.push(a, c, b, b, c, d);
      }
    this.warpGeometry.setAttribute('position', new THREE.BufferAttribute(pos, 3));
    this.warpGeometry.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
    this.warpGeometry.setIndex(index);
    this.warpGeometry.computeBoundingSphere();
    this.buildMasks();
  }

  private buildMasks(): void {
    for (const m of this.masks.children) (m as THREE.Mesh).geometry.dispose();
    this.masks.clear();
    if (this.opts.mode !== 'projector') return;
    const toClip = ([x, y]: [number, number]) => new THREE.Vector2(x * 2 - 1, 1 - y * 2);
    for (const m of this.scene?.calibration.masks ?? []) {
      const outline = m.points.map(toClip);
      let shape: THREE.Shape;
      if (m.mode === 'keep') {
        // Tout l'écran, percé de la zone à garder.
        shape = new THREE.Shape([new THREE.Vector2(-2, -2), new THREE.Vector2(2, -2), new THREE.Vector2(2, 2), new THREE.Vector2(-2, 2)]);
        shape.holes.push(new THREE.Path(outline));
      } else {
        shape = new THREE.Shape(outline);
      }
      const mesh = new THREE.Mesh(new THREE.ShapeGeometry(shape), this.maskMaterial);
      mesh.renderOrder = 1;
      this.masks.add(mesh);
    }
  }

  private loadPrint(path: string | undefined, revision: number): void {
    const u = this.compositeMat.uniforms;
    if (!path) {
      (u.uPrint!.value as THREE.Texture | null)?.dispose();
      u.uPrint!.value = null;
      u.uHasPrint!.value = false;
      this.printSize = null;
      this.updateDrawingSize();
      return;
    }
    // L'ancienne texture reste affichée jusqu'à ce que la nouvelle soit prête : pas de clignotement.
    this.loader.load(
      `${this.opts.resolveAsset(path)}?v=${revision}`,
      (tex) => {
        (u.uPrint!.value as THREE.Texture | null)?.dispose();
        u.uPrint!.value = tex;
        u.uHasPrint!.value = true;
        const img = tex.image as { width: number; height: number };
        this.printSize = new THREE.Vector2(img.width, img.height);
        this.updateDrawingSize();
      },
      undefined,
      (err) => console.error(`Impossible de charger ${path}`, err),
    );
  }

  private updateRegionTable(scene: Scene, time: number): void {
    const d = this.regionData;
    d.fill(0);
    const at = (row: number, index: number) => (row * 256 + index) * 4;
    const slots = this.assignMedia(scene);

    for (const r of scene.regions) {
      if (!r.enabled) continue;
      // Valeurs sRGB brutes : tout le pipeline travaille dans l'espace d'affichage.
      const hex = parseInt(r.color.slice(1), 16);
      d.set([((hex >> 16) & 255) / 255, ((hex >> 8) & 255) / 255, (hex & 255) / 255, r.opacity], at(0, r.index));
      const slot = r.source === 'media' && r.media ? slots.get(r.media) : undefined;
      const source = r.source === 'image' ? 1 : slot !== undefined ? 2 : 0;
      const fit = r.fit === 'contain' ? 1 : r.fit === 'stretch' ? 2 : 0;
      const aspect = slot !== undefined ? (this.media.get(r.media!)?.aspect ?? 1) : 1;
      d.set([source, slot ?? 0, fit, aspect], at(1, r.index));
      d.set(this.boxes.subarray(r.index * 4, r.index * 4 + 4), at(2, r.index));
    }

    // Pile d'effets : jusqu'à MAX_EFFECT_STACK par région, dans l'ordre de la scène.
    const params = this.modulations.evaluate(scene, this.audio, time, this.link, this.linkNow());
    const depth = new Uint8Array(256);
    for (const e of scene.effects) {
      const def = e.enabled ? getEffect(e.type) : undefined;
      if (!def) continue;
      const p = params.get(e.id) ?? {};
      const values = [def.shaderId, ...Object.keys(def.params).map((name) => p[name] ?? 0)];
      while (values.length < 8) values.push(0);
      for (const id of e.regionIds) {
        const r = scene.regions.find((x) => x.id === id);
        if (!r || depth[r.index]! >= MAX_EFFECT_STACK) continue;
        const k = depth[r.index]!++;
        d.set(values.slice(0, 4), at(3 + 2 * k, r.index));
        d.set(values.slice(4, 8), at(4 + 2 * k, r.index));
      }
    }
    this.regionTex.needsUpdate = true;
  }
}
