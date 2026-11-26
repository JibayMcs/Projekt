import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  applyLinkMessage,
  createLinkState,
  createScene,
  linkBeatsAt,
  modulationSourceValue,
  parseScene,
  ModulationSchema,
  SILENCE,
  type LinkState,
} from '../src/index.ts';

const near = (a: number, b: number, eps = 1e-6) => assert.ok(Math.abs(a - b) < eps, `${a} != ${b}`);
const msg = (address: string, ...args: (number | string)[]) => ({ address, args });

/** Valeur brute d'une source link.* à l'instant `now`. */
function src(source: string, extra: object, link: LinkState | undefined, now: number): number {
  const m = ModulationSchema.parse({ id: 'm', source, target: { effectId: 'e', param: 'p' }, ...extra });
  return modulationSourceValue(m, SILENCE, 0, link, now);
}

test('applyLinkMessage : hello, macro, level', () => {
  let s = createLinkState();
  s = applyLinkMessage(s, msg('/projekt/hello', 2, 'fx', '1.0'), 5);
  s = applyLinkMessage(s, msg('/projekt/macro', 2, 3, 0.5), 5);
  s = applyLinkMessage(s, msg('/projekt/level', 2, 0.25, 0.8), 5);
  assert.equal(s.slots['2']?.kind, 'fx');
  assert.equal(s.slots['2']?.helloAt, 5);
  assert.equal(s.slots['2']?.macros[2], 0.5);
  assert.equal(s.slots['2']?.rms, 0.25);
  assert.equal(s.slots['2']?.peak, 0.8);
  assert.deepEqual(JSON.parse(JSON.stringify(s)), s);
});

test('applyLinkMessage : messages invalides ignorés, état non muté', () => {
  const s = createLinkState();
  const before = JSON.stringify(s);
  assert.equal(applyLinkMessage(s, msg('/projekt/macro', 17, 1, 1), 0), s);
  assert.equal(applyLinkMessage(s, msg('/projekt/macro', 1, 9, 1), 0), s);
  assert.equal(applyLinkMessage(s, msg('/inconnu', 1), 0), s);
  applyLinkMessage(s, msg('/projekt/macro', 1, 1, 1), 0);
  assert.equal(JSON.stringify(s), before);
});

test('applyLinkMessage : notes on / off', () => {
  let s = createLinkState();
  s = applyLinkMessage(s, msg('/projekt/note', 1, 36, 0.8, 1), 1);
  assert.equal(s.slots['1']?.notes[0]?.off, null);
  s = applyLinkMessage(s, msg('/projekt/note', 1, 36, 0, 1), 2);
  const n = s.slots['1']?.notes[0];
  assert.deepEqual([n?.note, n?.velocity, n?.on, n?.off, n?.channel], [36, 0.8, 1, 2, 1]);
});

test('transport extrapolé', () => {
  let s = createLinkState();
  s = applyLinkMessage(s, msg('/projekt/transport', 1, 120, 4, 4, 4), 10);
  near(linkBeatsAt(s, 10.5), 5);
  s = applyLinkMessage(s, msg('/projekt/transport', 0, 120, 4, 4, 4), 11);
  near(linkBeatsAt(s, 20), 4);
});

test('sans LinkState, les sources link.* valent 0', () => {
  for (const s of ['link.macro', 'link.level', 'link.note', 'link.hit', 'link.beat', 'link.bar', 'link.pulse', 'link.position'])
    near(src(s, {}, undefined, 1), 0);
});

test('link.macro et link.level', () => {
  let s = createLinkState();
  s = applyLinkMessage(s, msg('/projekt/macro', 3, 2, 0.5), 0);
  s = applyLinkMessage(s, msg('/projekt/level', 3, 0.4, 0.9), 0);
  near(src('link.macro', { slot: 3, index: 2 }, s, 1), 0.5);
  near(src('link.macro', { slot: 3, index: 1 }, s, 1), 0);
  near(src('link.level', { slot: 3 }, s, 1), 0.4);
  near(src('link.level', {}, s, 1), 0);
});

test('link.note : attack, tenue, release, vélocité, filtre de note', () => {
  let s = createLinkState();
  s = applyLinkMessage(s, msg('/projekt/note', 1, 40, 0.5, 1), 10);
  const p = { attack: 1, release: 2 };
  near(src('link.note', p, s, 10.5), 0.25);
  near(src('link.note', p, s, 12), 0.5);
  s = applyLinkMessage(s, msg('/projekt/note', 1, 40, 0, 1), 13);
  near(src('link.note', p, s, 14), 0.25);
  near(src('link.note', p, s, 16), 0);
  near(src('link.note', { ...p, note: 41 }, s, 13), 0);
  near(src('link.note', { ...p, note: 40 }, s, 13), 0.5);
});

test('link.hit : décroît même si la note est tenue', () => {
  let s = createLinkState();
  s = applyLinkMessage(s, msg('/projekt/note', 1, 36, 1, 1), 10);
  near(src('link.hit', { release: 1 }, s, 10), 1);
  near(src('link.hit', { release: 1 }, s, 10.25), 0.75);
  near(src('link.hit', { release: 1 }, s, 12), 0);
});

test('link.beat, link.bar, link.pulse', () => {
  let s = createLinkState();
  s = applyLinkMessage(s, msg('/projekt/transport', 1, 120, 0, 3, 4), 10);
  near(src('link.beat', {}, s, 10.25), 0.5);
  near(src('link.bar', {}, s, 10.5), 1 / 3);
  near(src('link.pulse', { release: 0.5 }, s, 10.25), 0.5);
  near(src('link.pulse', { release: 0.5 }, s, 10.5), 1);
  s = applyLinkMessage(s, msg('/projekt/transport', 0, 120, 0, 3, 4), 11);
  near(src('link.pulse', {}, s, 12), 0);
});

test('scènes existantes et champs optionnels', () => {
  for (const f of ['examples/demo/scene.projekt.json', 'examples/coin/scene.projekt.json', 'examples/coin/cube-vivant.projekt.json']) {
    const scene = parseScene(JSON.parse(readFileSync(new URL('../../../' + f, import.meta.url), 'utf8')));
    assert.ok(scene.version);
  }
  assert.equal(createScene().link, undefined);
  assert.equal(parseScene({ version: 1, link: { slots: { '1': 'Kick' } } }).link?.slots['1'], 'Kick');
  assert.throws(() => ModulationSchema.parse({ id: 'm', source: 'link.note', target: { effectId: 'e', param: 'p' }, slot: 17 }));
});

test('link.position : position absolue extrapolée, figée à l\'arrêt', () => {
  let s = createLinkState();
  s = applyLinkMessage(s, msg('/projekt/transport', 1, 120, 448.5, 4, 4), 10);
  near(src('link.position', {}, s, 10), 448.5);
  near(src('link.position', {}, s, 11), 450.5);
  s = applyLinkMessage(s, msg('/projekt/transport', 0, 120, 451, 4, 4), 12);
  near(src('link.position', {}, s, 30), 451);
});
