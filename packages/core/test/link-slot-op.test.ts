import test from 'node:test';
import assert from 'node:assert/strict';
import { applyOp, createScene, SceneOpSchema, type Scene } from '../src/index.ts';

const withLink = (slots: Record<string, string>): Scene => ({ ...createScene('Test'), link: { slots } });

test('set_link_slot : nomme un slot sans toucher aux autres', () => {
  const scene = withLink({ '1': 'Kick', '2': 'Basse' });
  const next = applyOp(scene, { op: 'set_link_slot', slot: 3, name: 'Pad' });
  assert.deepEqual(next.link?.slots, { '1': 'Kick', '2': 'Basse', '3': 'Pad' });
  assert.deepEqual(scene.link?.slots, { '1': 'Kick', '2': 'Basse' }, 'la scène d origine n est pas modifiée');
});

test('set_link_slot : renomme un slot existant', () => {
  const next = applyOp(withLink({ '1': 'Kick', '2': 'Basse' }), { op: 'set_link_slot', slot: 2, name: 'Sub' });
  assert.deepEqual(next.link?.slots, { '1': 'Kick', '2': 'Sub' });
});

test('set_link_slot : nom vide retire le nom du slot seulement', () => {
  const next = applyOp(withLink({ '1': 'Kick', '2': 'Basse' }), { op: 'set_link_slot', slot: 1, name: '' });
  assert.deepEqual(next.link?.slots, { '2': 'Basse' });
});

test('set_link_slot : fonctionne sur une scène sans bloc link', () => {
  const next = applyOp(createScene('Test'), { op: 'set_link_slot', slot: 16, name: 'Voix' });
  assert.deepEqual(next.link?.slots, { '16': 'Voix' });
});

test('set_link_slot : slot hors de 1 à 16 refusé', () => {
  assert.throws(() => SceneOpSchema.parse({ op: 'set_link_slot', slot: 0, name: 'X' }));
  assert.throws(() => SceneOpSchema.parse({ op: 'set_link_slot', slot: 17, name: 'X' }));
});
