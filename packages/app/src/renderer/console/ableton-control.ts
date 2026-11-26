import { LINK_SLOTS } from '@projekt/core';
import type { AbletonState } from '../../preload/index.ts';
import { api } from '../shared/api.ts';
import { h } from './dom.ts';

/** Tailles d'export proposées dans la console (le Master envoie la sienne). */
const EXPORT_PRESETS = [
  { label: '4K 60 i/s', width: 3840, height: 2160, fps: 60 },
  { label: '4K 30 i/s', width: 3840, height: 2160, fps: 30 },
  { label: '1080p 60 i/s', width: 1920, height: 1080, fps: 60 },
  { label: '1080p 30 i/s', width: 1920, height: 1080, fps: 30 },
];

const CAPTURE_LABELS = ['Désarmée', 'Armée : démarre à la première lecture du transport', 'Enregistre'];

/** Dernière version de l'état, et fonction qui met à jour la section affichée (une seule à la fois). */
let latest: AbletonState | null = null;
let show: ((s: AbletonState) => void) | null = null;
api.onAbleton((s) => {
  latest = s;
  show?.(s);
});

function formatDuration(seconds: number): string {
  const s = Math.round(seconds);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

function formatDate(iso: string, fallback: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? fallback : d.toLocaleString('fr-FR');
}

/** Table des scènes (16 numéros), état de la capture et liste des captures. */
export function abletonControlSection(): HTMLElement[] {
  const message = h('p', { class: 'muted' });
  const captureLabel = h('span', { class: 'grow' });
  const armButton = h('button', {}, 'Armer');
  const scenesBox = h('div', {});
  const capturesBox = h('div', {});
  let armed = false;
  const presetSelect = h('select', { title: 'Taille et cadence du clip exporté' }) as HTMLSelectElement;
  EXPORT_PRESETS.forEach((p, i) => presetSelect.append(h('option', { value: String(i) }, p.label)));
  const cancelButton = h('button', { class: 'danger', onclick: () => void api.cancelExport() }, 'Annuler l\'export');
  const exportRow = h('div', { class: 'row' }, h('label', {}, 'Export'), presetSelect, h('span', { class: 'grow' }), cancelButton);
  armButton.addEventListener('click', () => void api.armCapture(!armed));

  const sceneRow = (n: number, path: string | undefined) => {
    const name = path ? (path.split(/[\\/]/).pop() ?? path) : 'Aucune scène';
    return h(
      'div',
      { class: 'row' },
      h('label', {}, `Scène ${n}`),
      h('span', { class: path ? 'grow' : 'grow muted', title: path ?? '' }, name),
      h('button', { title: 'Associer la scène courante à ce numéro', onclick: () => void api.assignCurrentScene(n) }, 'Courante'),
      h('button', { title: 'Choisir un fichier de scène', onclick: () => void api.pickSceneEntry(n) }, 'Fichier'),
      path ? h('button', { class: 'danger', title: 'Retirer', onclick: () => void api.setSceneEntry(n, null) }, 'x') : null,
    );
  };

  const render = (s: AbletonState) => {
    armed = s.capture !== 0;
    captureLabel.textContent =
      s.capture === 2 ? `Enregistre (${formatDuration(s.captureSeconds)})` : (CAPTURE_LABELS[s.capture] ?? '');
    armButton.textContent = armed ? 'Désarmer' : 'Armer';
    armButton.className = armed ? 'active' : '';
    const parts = [s.masterConnected ? 'Master connecté' : 'Master non détecté'];
    if (s.exportProgress >= 0) parts.push(`export ${Math.round(s.exportProgress * 100)} %`);
    if (s.message) parts.push(s.message);
    message.textContent = parts.join(' - ');
    const exporting = s.exportProgress >= 0;
    cancelButton.style.display = exporting ? '' : 'none';
    // Les lignes ne sont pas reconstruites au milieu d'un clic : le rendu est instantané et sans saisie.
    scenesBox.replaceChildren(...Array.from({ length: LINK_SLOTS }, (_, i) => sceneRow(i + 1, s.table[String(i + 1)])));
    capturesBox.replaceChildren(
      ...(s.captures.length
        ? s.captures.map((c) =>
            h(
              'div',
              { class: 'row' },
              h('span', { class: 'grow', title: c.dir }, `${formatDate(c.date, c.id)} - ${formatDuration(c.duration)}${c.hasAudio ? '' : ' (sans audio)'}`),
              h(
                'button',
                {
                  title: 'Rendre cette capture en clip MP4 (dossier Vidéos)',
                  disabled: exporting || (s.capture === 2 && c === s.captures[0]),
                  onclick: () => {
                    const p = EXPORT_PRESETS[Number(presetSelect.value)] ?? EXPORT_PRESETS[0]!;
                    void api.exportCapture(c.id, { width: p.width, height: p.height, fps: p.fps });
                  },
                },
                'Exporter',
              ),
              h(
                'button',
                {
                  class: 'danger',
                  onclick: () => {
                    if (confirm(`Supprimer la capture du ${formatDate(c.date, c.id)} ?`)) void api.deleteCapture(c.id);
                  },
                },
                'Supprimer',
              ),
            ),
          )
        : [h('p', { class: 'empty' }, 'Aucune capture.')]),
    );
  };

  show = render;
  if (latest) render(latest);
  void api.getAbleton().then((s) => {
    latest = s;
    if (show === render) render(s);
  });

  return [
    message,
    h('h3', {}, 'Table des scènes'),
    h('p', { class: 'muted' }, 'Le paramètre Scène du Master charge la scène du numéro choisi.'),
    scenesBox,
    h('h3', {}, 'Capture'),
    h('div', { class: 'row' }, h('label', {}, 'État'), captureLabel, armButton),
    exportRow,
    capturesBox,
  ];
}
