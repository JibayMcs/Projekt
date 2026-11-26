import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  CaptureReplayer,
  linkBeatsAt,
  linkNote,
  modulationSourceValue,
  parseCaptureEvents,
  parseCaptureMeta,
} from '../src/index.ts';

const jsonl = [
  '{"t":0,"address":"/projekt/transport","args":[1,120,0,4,4]}',
  '{"t":0.5,"address":"/projekt/note","args":[1,60,0.8,1]}',
  '',
  'pas du json',
  '{"t":1,"address":"/projekt/note","args":[1,60,0,1]}',
  '{"t":"x","address":"/projekt/note","args":[]}',
  '{"t":2,"address":"/projekt/transport","args":[1,60,4,4,4]}',
  '{"t":3,"address":"/projekt/macro","args":[1,2,0.5]}',
  '{"t":3.5,"address":"/projekt/macro","args":[1,2',
].join('\n');

test('parseur JSONL tolérant', () => {
  const ev = parseCaptureEvents(jsonl);
  assert.equal(ev.length, 5);
  assert.deepEqual(ev.map((e) => e.t), [0, 0.5, 1, 2, 3]);
  assert.deepEqual(parseCaptureEvents('{"t":2,"address":"/a"}\n{"t":1,"address":"/b","args":[{"x":1},3,null]}').map((e) => [e.address, e.args]), [
    ['/b', [3]],
    ['/a', []],
  ]);
});

test('parseCaptureMeta', () => {
  assert.equal(parseCaptureMeta('nope'), null);
  assert.equal(parseCaptureMeta('{"sampleRate":0}'), null);
  const m = parseCaptureMeta('{"sampleRate":48000,"duration":12.5}')!;
  assert.equal(m.sampleRate, 48000);
  assert.equal(m.startSample, 0);
  assert.equal(m.version, 1);
});

test('rejeu : transport extrapolé et changement de tempo', () => {
  const r = new CaptureReplayer(parseCaptureEvents(jsonl));
  assert.equal(linkBeatsAt(r.stateAt(1), 1), 2); // 120 bpm : 2 noires par seconde
  assert.equal(linkBeatsAt(r.stateAt(2), 2), 4);
  // 60 bpm depuis t = 2 à la position 4
  assert.equal(linkBeatsAt(r.stateAt(2.5), 2.5), 4.5);
  assert.equal(linkBeatsAt(r.stateAt(10), 10), 12);
});

test('rejeu : notes tenues puis relâchées', () => {
  const r = new CaptureReplayer(parseCaptureEvents(jsonl));
  assert.equal(linkNote(r.stateAt(0.2), 1, 60, 0, 0, 0.2), 0);
  assert.ok(Math.abs(linkNote(r.stateAt(0.75), 1, 60, 0, 0, 0.75) - 0.8) < 1e-9);
  assert.equal(linkNote(r.stateAt(1.5), 1, 60, 0, 0, 1.5), 0);
});

test('rejeu : retour en arrière identique à un rejeu neuf', () => {
  const events = parseCaptureEvents(jsonl);
  const r = new CaptureReplayer(events);
  r.stateAt(5);
  const back = r.stateAt(0.75);
  assert.deepEqual(back, new CaptureReplayer(events).stateAt(0.75));
  assert.equal(linkBeatsAt(back, 0.75), 1.5);
  // pas de saut non plus : rejouer en avant donne le même état
  assert.deepEqual(r.stateAt(5), new CaptureReplayer(events).stateAt(5));
  assert.equal(r.stateAt(5).slots['1']!.macros[1], 0.5);
});

test('rejeu : liste non triée et capture vide', () => {
  const r = new CaptureReplayer([
    { t: 1, address: '/projekt/transport', args: [0, 90, 7, 4, 4] },
    { t: 0, address: '/projekt/transport', args: [1, 120, 0, 4, 4] },
  ]);
  assert.equal(linkBeatsAt(r.stateAt(0.5), 0.5), 1);
  assert.equal(linkBeatsAt(r.stateAt(3), 3), 7); // arrêté
  assert.equal(new CaptureReplayer([]).duration, 0);
  assert.equal(linkBeatsAt(new CaptureReplayer([]).stateAt(4), 4), 0);
});

test('source link.position évaluée avec l\'horloge de la capture', () => {
  const r = new CaptureReplayer(parseCaptureEvents(jsonl));
  const m = { source: 'link.position' } as Parameters<typeof modulationSourceValue>[0];
  const audio = undefined as unknown as Parameters<typeof modulationSourceValue>[1];
  assert.equal(modulationSourceValue(m, audio, 1, r.stateAt(1), 1), 2);
});
