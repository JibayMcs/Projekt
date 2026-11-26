import {
  MAX_EFFECT_STACK,
  LINK_MACROS,
  LINK_SLOTS,
  MODULATION_SOURCES,
  effectParams,
  effectTypes,
  getEffect,
  type Effect,
  type Modulation,
  type ModulationSource,
  type Region,
  type Scene,
  type SceneOp,
} from '@projekt/core';
import { api } from '../shared/api.ts';
import { defaultColor } from './colors.ts';
import { h, slider } from './dom.ts';
import { abletonSection, noteName, slotLabel, type LinkHub } from './link.ts';

export interface PanelContext {
  apply: (ops: SceneOp[], coalesceKey?: string) => void;
  audio: {
    useMicrophone: () => void;
    useFile: () => void;
    stop: () => void;
    meters: HTMLElement;
  };
  link: LinkHub;
}

const SOURCE_LABELS: Record<ModulationSource, string> = {
  'audio.bass': 'Basses',
  'audio.mid': 'Médiums',
  'audio.high': 'Aigus',
  'audio.energy': 'Énergie',
  'audio.onset': 'Attaques',
  'lfo.sine': 'LFO sinus',
  'lfo.triangle': 'LFO triangle',
  'lfo.saw': 'LFO dents de scie',
  'lfo.square': 'LFO carré',
  'lfo.random': 'Hasard doux',
  'link.macro': 'Ableton - Macro',
  'link.level': 'Ableton - Niveau de piste',
  'link.note': 'Ableton - Note (enveloppe)',
  'link.hit': 'Ableton - Note (impulsion)',
  'link.beat': 'Ableton - Temps',
  'link.bar': 'Ableton - Mesure',
  'link.pulse': 'Ableton - Pulsation',
  'link.position': 'Ableton - Position (temps)',
};

function nextFreeIndex(scene: Scene): number {
  const used = new Set(scene.regions.map((r) => r.index));
  for (let i = 1; i < 256; i++) if (!used.has(i)) return i;
  throw new Error('Plus de 255 régions');
}

function uniqueId(prefix: string, taken: { id: string }[]): string {
  const ids = new Set(taken.map((x) => x.id));
  for (let i = 1; ; i++) if (!ids.has(`${prefix}-${i}`)) return `${prefix}-${i}`;
}

/** Lit le masque et renvoie les valeurs distinctes du canal rouge (hors 0), triées. */
async function maskIndices(path: string): Promise<number[]> {
  const img = new Image();
  img.crossOrigin = 'anonymous';
  img.src = api.assetUrl(path);
  await img.decode();
  const c = new OffscreenCanvas(img.naturalWidth, img.naturalHeight);
  const ctx = c.getContext('2d', { colorSpace: 'srgb' })!;
  ctx.drawImage(img, 0, 0);
  const data = ctx.getImageData(0, 0, c.width, c.height).data;
  const found = new Set<number>();
  for (let i = 0; i < data.length; i += 4) if (data[i]! > 0) found.add(data[i]!);
  return [...found].sort((a, b) => a - b);
}

const sizes = new Map<string, Promise<{ width: number; height: number } | null>>();

/** Dimensions d'une image (mises en cache par chemin). */
function imageSize(path: string): Promise<{ width: number; height: number } | null> {
  let p = sizes.get(path);
  if (!p) {
    const img = new Image();
    img.src = api.assetUrl(path);
    p = img.decode().then(
      () => ({ width: img.naturalWidth, height: img.naturalHeight }),
      () => null,
    );
    sizes.set(path, p);
  }
  return p;
}

function fileRow(
  label: string,
  path: string | undefined,
  onPick: () => void,
  onClear: () => void,
): { row: HTMLElement; info: HTMLElement } {
  const info = h('span', { class: 'file-info' });
  const row = h(
    'div',
    { class: 'row file' },
    h('label', {}, label),
    h(
      'div',
      { class: 'file-name', title: path ?? '' },
      path ? h('span', {}, path.split('/').pop()!) : h('span', { class: 'empty' }, 'aucun'),
      info,
    ),
    h('button', { onclick: onPick }, path ? 'Changer' : 'Choisir'),
    path && h('button', { class: 'danger', title: `Retirer le ${label.toLowerCase()}`, onclick: onClear }, '×'),
  );
  return { row, info };
}

function filesSection(scene: Scene, ctx: PanelContext): HTMLElement[] {
  const pick = (key: 'print' | 'mask') => async () => {
    const path = await api.pickFile('image');
    if (path) ctx.apply([{ op: 'set_assets', assets: { [key]: path } }]);
  };
  const clear = (key: 'print' | 'mask') => () => ctx.apply([{ op: 'clear_assets', keys: [key] }]);
  const { print, mask } = scene.assets;
  const drawing = fileRow('Dessin', print, pick('print'), clear('print'));
  const maskRow = fileRow('Masque', mask, pick('mask'), clear('mask'));
  const warning = h('p', { class: 'warning', hidden: true });

  // Dimensions affichées, et alerte si le masque n'a pas le cadrage du dessin.
  void Promise.all([print ? imageSize(print) : null, mask ? imageSize(mask) : null]).then(([p, m]) => {
    if (p) drawing.info.textContent = `${p.width}x${p.height}`;
    if (m) maskRow.info.textContent = `${m.width}x${m.height}`;
    if (p && m && Math.abs(p.width / p.height - m.width / m.height) > 0.01) {
      warning.textContent = "Le masque n'a pas les proportions du dessin : il vient sans doute d'un autre projet.";
      warning.hidden = false;
    }
  });

  return [h('h2', {}, 'Fichiers'), drawing.row, maskRow.row, warning];
}

function regionCard(r: Region, ctx: PanelContext): HTMLElement {
  const update = (patch: Partial<Omit<Region, 'id'>>, key?: string) =>
    ctx.apply([{ op: 'update_region', id: r.id, patch }], key);
  const pickMedia = async () => {
    const path = await api.pickFile('media');
    if (path) update({ source: 'media', media: path });
  };
  const onSource = (e: Event) => {
    const v = (e.target as HTMLSelectElement).value as Region['source'];
    // Choisir « Média » sans fichier ouvre le sélecteur ; annuler laisse la région telle quelle.
    if (v === 'media' && !r.media) {
      (e.target as HTMLSelectElement).value = r.source;
      void pickMedia();
    } else update({ source: v });
  };
  const mediaRow =
    r.source === 'media' &&
    h(
      'div',
      { class: 'row' },
      h('label', {}, 'Média'),
      h('div', { class: 'file-name', title: r.media ?? '' }, h('span', {}, r.media ? r.media.split('/').pop()! : 'aucun')),
      h(
        'select',
        { title: 'Calage du média dans la région', onchange: (e: Event) => update({ fit: (e.target as HTMLSelectElement).value as Region['fit'] }) },
        h('option', { value: 'cover', selected: r.fit === 'cover' }, 'Remplir'),
        h('option', { value: 'contain', selected: r.fit === 'contain' }, 'Tout montrer'),
        h('option', { value: 'stretch', selected: r.fit === 'stretch' }, 'Étirer'),
      ),
      h('button', { onclick: () => void pickMedia() }, 'Changer'),
    );
  return h(
    'div',
    { class: 'card' },
    h(
      'div',
      { class: 'row' },
      h('input', { type: 'checkbox', checked: r.enabled, title: 'Active', onchange: (e: Event) => update({ enabled: (e.target as HTMLInputElement).checked }) }),
      h('input', { type: 'color', value: r.color, oninput: (e: Event) => update({ color: (e.target as HTMLInputElement).value }, `color:${r.id}`) }),
      h('input', { type: 'text', class: 'grow', value: r.name, onchange: (e: Event) => update({ name: (e.target as HTMLInputElement).value || r.name }) }),
      h('span', { class: 'value', title: 'Index dans le masque' }, `#${r.index}`),
      h('button', { class: 'danger', title: 'Supprimer', onclick: () => ctx.apply([{ op: 'remove_region', id: r.id }]) }, '×'),
    ),
    h(
      'div',
      { class: 'row', title: "Ce que projette la région, teinté par sa couleur (blanc = couleurs d'origine)" },
      h('label', {}, 'Projette'),
      h(
        'select',
        { class: 'grow', onchange: onSource },
        h('option', { value: 'color', selected: r.source === 'color' }, 'Couleur unie'),
        h('option', { value: 'image', selected: r.source === 'image' }, 'Image du dessin'),
        h('option', { value: 'media', selected: r.source === 'media' }, 'Média (image ou vidéo)…'),
      ),
    ),
    mediaRow,
    slider({ label: 'Opacité', value: r.opacity, min: 0, max: 1, onInput: (v) => update({ opacity: v }, `opacity:${r.id}`) }),
  );
}

function regionsSection(scene: Scene, ctx: PanelContext): HTMLElement[] {
  const add = () => {
    const index = nextFreeIndex(scene);
    ctx.apply([
      { op: 'upsert_region', region: { id: uniqueId('region', scene.regions), name: `Région ${index}`, index, color: defaultColor(scene.regions.length), opacity: 1, enabled: true } },
    ]);
  };
  const detect = async () => {
    if (!scene.assets.mask) return;
    const known = new Set(scene.regions.map((r) => r.index));
    const palette = scene.palette.colors;
    const ops: SceneOp[] = [];
    let taken = [...scene.regions];
    for (const index of await maskIndices(scene.assets.mask)) {
      if (known.has(index)) continue;
      const id = uniqueId('region', taken);
      const region = { id, name: `Région ${index}`, index, color: palette.length ? palette[ops.length % palette.length]! : defaultColor(taken.length - 1), opacity: 1, enabled: true, source: 'color' as const, fit: 'cover' as const };
      taken = [...taken, region];
      ops.push({ op: 'upsert_region', region });
    }
    if (ops.length) ctx.apply(ops);
  };
  return [
    h('h2', {}, `Régions (${scene.regions.length})`),
    ...(scene.regions.length ? scene.regions.map((r) => regionCard(r, ctx)) : [h('p', { class: 'empty' }, 'Aucune région.')]),
    h('div', { class: 'row' }, h('button', { onclick: add }, 'Ajouter'), h('button', { onclick: detect, disabled: !scene.assets.mask }, 'Détecter depuis le masque')),
  ];
}

function effectCard(e: Effect, scene: Scene, ctx: PanelContext): HTMLElement {
  const def = getEffect(e.type);
  if (!def)
    return h('div', { class: 'card' }, h('div', { class: 'row' }, h('span', { class: 'grow warning' }, `Module « ${e.type} » introuvable`),
      h('button', { class: 'danger', onclick: () => ctx.apply([{ op: 'remove_effect', id: e.id }]) }, '×')));
  const params = effectParams(e.type, e.params);
  const update = (patch: Partial<Omit<Effect, 'id'>>, key?: string) => ctx.apply([{ op: 'update_effect', id: e.id, patch }], key);

  const typeSelect = h(
    'select',
    { class: 'grow', title: def.description, onchange: (ev: Event) => update({ type: (ev.target as HTMLSelectElement).value, params: {} }) },
    ...effectTypes().map((t) => h('option', { value: t, selected: t === e.type }, getEffect(t)!.label)),
  );

  const regions = h(
    'div',
    { class: 'chips' },
    ...scene.regions.map((r) =>
      h(
        'label',
        {},
        h('input', {
          type: 'checkbox',
          checked: e.regionIds.includes(r.id),
          onchange: (ev: Event) => {
            const on = (ev.target as HTMLInputElement).checked;
            const ids = on ? [...e.regionIds, r.id] : e.regionIds.filter((x) => x !== r.id);
            if (ids.length) update({ regionIds: ids });
            else (ev.target as HTMLInputElement).checked = true;
          },
        }),
        r.name,
      ),
    ),
  );

  const paramSliders = Object.entries(def.params).map(([name, p]) =>
      slider({
        label: name,
        title: p.description,
        value: params[name]!,
        min: p.min,
        max: p.max,
        onInput: (v) => update({ params: { [name]: v } }, `fx:${e.id}:${name}`),
      }),
    );

  return h(
    'div',
    { class: 'card' },
    h(
      'div',
      { class: 'row' },
      h('input', { type: 'checkbox', checked: e.enabled, title: 'Actif', onchange: (ev: Event) => update({ enabled: (ev.target as HTMLInputElement).checked }) }),
      typeSelect,
      h('button', { title: 'Monter : appliqué plus tôt dans la pile', onclick: () => ctx.apply([{ op: 'move_effect', id: e.id, delta: -1 }]) }, '↑'),
      h('button', { title: 'Descendre : appliqué plus tard dans la pile', onclick: () => ctx.apply([{ op: 'move_effect', id: e.id, delta: 1 }]) }, '↓'),
      h('button', { class: 'danger', title: 'Supprimer', onclick: () => ctx.apply([{ op: 'remove_effect', id: e.id }]) }, '×'),
    ),
    regions,
    ...paramSliders,
    modulationRow(e, scene, ctx),
  );
}

type ModPatch = Partial<Pick<Modulation, 'amount' | 'smoothing' | 'rate' | 'slot' | 'index' | 'note' | 'attack' | 'release'>> & {
  source?: ModulationSource | '';
  param?: string;
};

type LinkField = 'slot' | 'index' | 'note' | 'attack' | 'release';

/** Réglages utiles selon la source link.*. */
const LINK_FIELDS: Partial<Record<ModulationSource, LinkField[]>> = {
  'link.macro': ['slot', 'index'],
  'link.level': ['slot'],
  'link.note': ['slot', 'note', 'attack', 'release'],
  'link.hit': ['slot', 'note', 'release'],
  'link.pulse': ['release'],
  'link.position': [],
};

/** Une modulation par effet dans l'interface ; l'IA peut en poser davantage via MCP. */
function modulationRow(e: Effect, scene: Scene, ctx: PanelContext): HTMLElement {
  const def = getEffect(e.type)!;
  const mod = scene.modulations.find((m) => m.target.effectId === e.id);
  const id = mod?.id ?? `${e.id}-mod`;
  const paramNames = Object.keys(def.params);

  const set = (patch: ModPatch, key?: string) => {
    const source = patch.source ?? mod?.source ?? '';
    if (!source) {
      if (mod) ctx.apply([{ op: 'remove_modulation', id: mod.id }]);
      return;
    }
    const { source: _source, param, ...rest } = patch;
    ctx.apply(
      [
        {
          op: 'upsert_modulation',
          modulation: {
            amount: 0.5,
            smoothing: 0.6,
            rate: 0.1,
            ...mod,
            ...rest,
            id,
            source,
            target: { effectId: e.id, param: param ?? mod?.target.param ?? paramNames[0]! },
          },
        },
      ],
      key,
    );
  };

  const fields: LinkField[] = mod ? (LINK_FIELDS[mod.source] ?? []) : [];
  const note = mod?.note ?? -1;
  const learnMode = mod?.source === 'link.macro' ? 'macro' : mod?.source === 'link.note' || mod?.source === 'link.hit' ? 'note' : null;
  const learning = !!mod && ctx.link.learningId === mod.id;

  const learnButton =
    mod && learnMode
      ? h(
          'button',
          {
            title: learnMode === 'note' ? 'Jouer une note dans Ableton pour régler le slot et la note' : 'Bouger une macro dans Ableton pour régler le slot et la macro',
            class: learning ? 'active' : '',
            onclick: (ev: Event) => {
              const btn = ev.target as HTMLButtonElement;
              if (ctx.link.learningId === mod.id) {
                ctx.link.cancelLearn();
                btn.textContent = 'Apprendre';
                btn.classList.remove('active');
                return;
              }
              btn.textContent = 'En attente...';
              btn.classList.add('active');
              ctx.link.learn(mod.id, learnMode, (r) => set(learnMode === 'note' ? { slot: r.slot, note: r.note } : { slot: r.slot, index: r.index }));
            },
          },
          learning ? 'En attente...' : 'Apprendre',
        )
      : null;

  const linkRows: (HTMLElement | false)[] = [];
  if (mod) {
    linkRows.push(
      fields.includes('slot') &&
        h(
          'div',
          { class: 'row' },
          h('label', {}, 'Slot'),
          h(
            'select',
            { class: 'grow', onchange: (ev: Event) => set({ slot: Number((ev.target as HTMLSelectElement).value) }) },
            ...Array.from({ length: LINK_SLOTS }, (_, i) => h('option', { value: String(i + 1), selected: (mod.slot ?? 1) === i + 1 }, slotLabel(scene, i + 1))),
          ),
          learnButton,
        ),
      fields.includes('index') &&
        h(
          'div',
          { class: 'row' },
          h('label', {}, 'Macro'),
          h(
            'select',
            { class: 'grow', onchange: (ev: Event) => set({ index: Number((ev.target as HTMLSelectElement).value) }) },
            ...Array.from({ length: LINK_MACROS }, (_, i) => h('option', { value: String(i + 1), selected: (mod.index ?? 1) === i + 1 }, `Macro ${i + 1}`)),
          ),
        ),
      fields.includes('note') &&
        h(
          'div',
          { class: 'row', title: 'Note MIDI suivie (-1 = toutes les notes)' },
          h('label', {}, 'Note'),
          h('input', {
            type: 'number',
            class: 'grow',
            min: '-1',
            max: '127',
            step: '1',
            value: String(note),
            onchange: (ev: Event) => {
              const v = Math.round(Number((ev.target as HTMLInputElement).value));
              set({ note: Number.isFinite(v) ? Math.min(127, Math.max(-1, v)) : -1 });
            },
          }),
          h('span', { class: 'value note-name' }, noteName(note)),
        ),
      fields.includes('attack') &&
        slider({ label: 'Attack (s)', title: 'Durée de montée', value: mod.attack ?? 0.01, min: 0, max: 2, onInput: (v) => set({ attack: v }, `attack:${mod.id}`) }),
      fields.includes('release') &&
        slider({ label: 'Release (s)', title: 'Durée de descente', value: mod.release ?? 0.3, min: 0, max: 4, onInput: (v) => set({ release: v }, `release:${mod.id}`) }),
    );
  }

  return h(
    'div',
    {},
    h(
      'div',
      { class: 'row' },
      h('label', {}, 'Modulation'),
      h(
        'select',
        { class: 'grow', onchange: (ev: Event) => set({ source: (ev.target as HTMLSelectElement).value as ModulationSource | '' }) },
        h('option', { value: '', selected: !mod }, 'Aucune'),
        ...MODULATION_SOURCES.map((s) => h('option', { value: s, selected: mod?.source === s }, SOURCE_LABELS[s])),
      ),
      mod &&
        h(
          'select',
          { onchange: (ev: Event) => set({ param: (ev.target as HTMLSelectElement).value }) },
          ...paramNames.map((n) => h('option', { value: n, selected: mod.target.param === n }, n)),
        ),
    ),
    ...linkRows.filter((r): r is HTMLElement => !!r),
    mod && slider({ label: 'Quantité', value: mod.amount, min: -2, max: 2, onInput: (v) => set({ amount: v }, `mod:${mod.id}`) }),
    mod && slider({ label: 'Lissage', title: '0 = brut, proche de 1 = très lissé', value: mod.smoothing, min: 0, max: 0.99, onInput: (v) => set({ smoothing: v }, `smooth:${mod.id}`) }),
    mod?.source.startsWith('lfo.') &&
      slider({ label: 'Fréquence (Hz)', title: 'Cycles par seconde', value: mod.rate, min: 0.01, max: 4, onInput: (v) => set({ rate: v }, `rate:${mod.id}`) }),
  );
}

function effectsSection(scene: Scene, ctx: PanelContext): HTMLElement[] {
  const add = () => {
    const first = scene.regions[0];
    if (!first) return;
    ctx.apply([{ op: 'upsert_effect', effect: { id: uniqueId('fx', scene.effects), type: 'breathe', regionIds: [first.id], params: {}, enabled: true } }]);
  };
  // Au-delà de la pile maximale, les effets suivants d'une région sont ignorés au rendu.
  const crowded = scene.regions.filter((r) => scene.effects.filter((e) => e.enabled && e.regionIds.includes(r.id)).length > MAX_EFFECT_STACK);
  return [
    h('h2', {}, `Effets (${scene.effects.length})`),
    h('p', { class: 'hint' }, `Les effets d'une même région s'empilent dans l'ordre de la liste (${MAX_EFFECT_STACK} au plus).`),
    ...(crowded.length
      ? [h('p', { class: 'warning' }, `Plus de ${MAX_EFFECT_STACK} effets sur : ${crowded.map((r) => r.name).join(', ')}. Les suivants sont ignorés.`)]
      : []),
    ...scene.effects.map((e) => effectCard(e, scene, ctx)),
    h('div', { class: 'row' }, h('button', { onclick: add, disabled: !scene.regions.length }, 'Ajouter un effet')),
  ];
}

function audioSection(ctx: PanelContext): HTMLElement[] {
  return [
    h('h2', {}, 'Audio'),
    h(
      'div',
      { class: 'row' },
      h('button', { onclick: ctx.audio.useMicrophone }, 'Micro'),
      h('button', { onclick: ctx.audio.useFile }, 'Fichier'),
      h('button', { onclick: ctx.audio.stop }, 'Arrêt'),
    ),
    ctx.audio.meters,
  ];
}

function outputSection(scene: Scene, ctx: PanelContext): HTMLElement[] {
  const o = scene.output;
  const set = (output: Partial<Scene['output']>, key?: string) => ctx.apply([{ op: 'set_output', output }], key);
  const displays = h('select', { class: 'grow' });
  void api.listDisplays().then((list) => displays.append(...list.map((d) => h('option', { value: d.id }, d.label))));

  return [
    h('h2', {}, 'Sortie projecteur'),
    slider({ label: 'Luminosité', value: o.brightness, min: 0, max: 2, onInput: (v) => set({ brightness: v }, 'out:brightness') }),
    slider({ label: 'Contraste', value: o.contrast, min: 0, max: 2, onInput: (v) => set({ contrast: v }, 'out:contrast') }),
    slider({ label: 'Gamma', value: o.gamma, min: 0.2, max: 3, onInput: (v) => set({ gamma: v }, 'out:gamma') }),
    h(
      'div',
      { class: 'row', title: "Hors des calques : rien, ou l'image du dessin projetée telle quelle" },
      h('label', {}, 'Hors calques'),
      h(
        'select',
        { class: 'grow', onchange: (e: Event) => set({ background: (e.target as HTMLSelectElement).value as Scene['output']['background'] }) },
        h('option', { value: 'none', selected: o.background !== 'image' }, 'Noir'),
        h('option', { value: 'image', selected: o.background === 'image' }, 'Image du dessin'),
      ),
    ),
    h('div', { class: 'row' }, h('label', {}, 'Écran'), displays, h('button', { onclick: () => api.openProjector(Number(displays.value)) }, 'Ouvrir')),
  ];
}

export function renderPanel(root: HTMLElement, scene: Scene, ctx: PanelContext): void {
  const scroll = root.scrollTop;
  root.replaceChildren(
    ...filesSection(scene, ctx),
    ...regionsSection(scene, ctx),
    ...effectsSection(scene, ctx),
    ...abletonSection(scene, ctx.link, ctx.apply),
    ...audioSection(ctx),
    ...outputSection(scene, ctx),
  );
  root.scrollTop = scroll;
}
