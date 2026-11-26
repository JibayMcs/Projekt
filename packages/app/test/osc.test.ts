import { test } from 'node:test';
import assert from 'node:assert/strict';
import dgram from 'node:dgram';
import { decodeOsc, encodeOsc } from '../src/main/osc.ts';
import { startLinkReceiver } from '../src/main/link.ts';
import type { LinkState } from '@projekt/core';

const f = (x: number) => ({ f: x });

test('décode les 5 adresses du contrat', () => {
  assert.deepEqual(decodeOsc(encodeOsc('/projekt/hello', [3, 'notes', '0.1.0'])), {
    address: '/projekt/hello',
    args: [3, 'notes', '0.1.0'],
  });
  assert.deepEqual(decodeOsc(encodeOsc('/projekt/note', [1, 60, f(0.5), 2])), {
    address: '/projekt/note',
    args: [1, 60, 0.5, 2],
  });
  assert.deepEqual(decodeOsc(encodeOsc('/projekt/macro', [1, 4, f(0.25)])).args, [1, 4, 0.25]);
  assert.deepEqual(decodeOsc(encodeOsc('/projekt/level', [2, f(0.5), f(1)])).args, [2, 0.5, 1]);
  assert.deepEqual(decodeOsc(encodeOsc('/projekt/transport', [1, f(120), f(8.5), 4, 4])).args, [1, 120, 8.5, 4, 4]);
});

test('paquets invalides ou tronqués : null, sans exception', () => {
  const ok = encodeOsc('/projekt/transport', [1, f(120), f(8.5), 4, 4]);
  const bad: Buffer[] = [
    Buffer.alloc(0),
    Buffer.from('abc'),
    Buffer.from('#bundle\0', 'latin1'),
    Buffer.alloc(64, 0xff),
    Buffer.from('/projekt/x\0\0,i\0\0'), // argument manquant
    Buffer.from('/projekt/x\0\0,q\0\0\0\0\0\0'), // type inconnu
    Buffer.from('/projekt/x\0\0,s\0\0abcd'), // chaîne sans zéro
    Buffer.alloc(5000, 0x2f),
  ];
  for (let n = 0; n < ok.length; n++) bad.push(ok.subarray(0, n));
  for (const b of bad) {
    assert.doesNotThrow(() => decodeOsc(b));
  }
  for (const b of bad.slice(0, 8)) assert.equal(decodeOsc(b), null);
  assert.equal(decodeOsc(ok.subarray(0, ok.length - 4)), null);
});

test('récepteur UDP de bout en bout', async () => {
  const states: LinkState[] = [];
  const receiver = await startLinkReceiver({ port: 0, onState: (s) => states.push(s), log: () => {} });
  assert.ok(receiver.port);
  const sock = dgram.createSocket('udp4');
  const send = (b: Buffer) => new Promise<void>((r) => sock.send(b, receiver.port!, '127.0.0.1', () => r()));
  try {
    await send(Buffer.from('n importe quoi'));
    await send(encodeOsc('/projekt/macro', [2, 3, f(0.75)]));
    await send(encodeOsc('/projekt/transport', [1, f(90), f(4), 3, 4]));
    for (let i = 0; i < 50 && states.length === 0; i++) await new Promise((r) => setTimeout(r, 20));
    await new Promise((r) => setTimeout(r, 50));
    const last = states.at(-1)!;
    assert.ok(last);
    assert.equal(last.slots['2']!.macros[2], 0.75);
    assert.equal(last.transport.bpm, 90);
    assert.equal(last.transport.playing, true);
    assert.ok(states.length <= 2, 'messages groupés, au plus un envoi par 1/60 s');
  } finally {
    sock.close();
    receiver.close();
  }
});

test('port déjà pris : pas d exception, récepteur inactif', async () => {
  const blocker = dgram.createSocket('udp4');
  await new Promise<void>((r) => blocker.bind(0, '127.0.0.1', () => r()));
  const logs: string[] = [];
  const receiver = await startLinkReceiver({
    port: blocker.address().port,
    onState: () => {},
    log: (m) => logs.push(m),
  });
  assert.equal(receiver.port, null);
  assert.ok(logs.length > 0);
  receiver.close();
  blocker.close();
});

test('types d, h et b : aller-retour', () => {
  const blob = new Uint8Array([1, 2, 3, 4, 5]);
  const m = decodeOsc(encodeOsc('/projekt/audio', [{ h: 123456789012 }, { d: 12.5 }, 48000, 2, blob]));
  assert.ok(m);
  assert.equal(m.args[0], 123456789012);
  assert.equal(m.args[1], 12.5);
  assert.deepEqual(m.args.slice(2, 4), [48000, 2]);
  assert.ok(m.args[4] instanceof Uint8Array);
  assert.deepEqual([...(m.args[4] as Uint8Array)], [1, 2, 3, 4, 5]);
});

test('h : négatif, et bigint au-delà de 2^53', () => {
  assert.equal(decodeOsc(encodeOsc('/x', [{ h: -5 }]))!.args[0], -5);
  assert.equal(decodeOsc(encodeOsc('/x', [{ h: 2n ** 60n }]))!.args[0], 2n ** 60n);
  assert.equal(decodeOsc(encodeOsc('/x', [{ h: BigInt(Number.MAX_SAFE_INTEGER) }]))!.args[0], Number.MAX_SAFE_INTEGER);
});

test('b : vide, aligné, grand bloc, puis argument suivant', () => {
  assert.deepEqual([...(decodeOsc(encodeOsc('/x', [new Uint8Array(0)]))!.args[0] as Uint8Array)], []);
  const four = new Uint8Array([9, 8, 7, 6]);
  const big = new Uint8Array(4096).map((_, i) => i & 255);
  const m = decodeOsc(encodeOsc('/x', [four, big, 'fin']))!;
  assert.deepEqual([...(m.args[0] as Uint8Array)], [9, 8, 7, 6]);
  assert.deepEqual([...(m.args[1] as Uint8Array)], [...big]);
  assert.equal(m.args[2], 'fin');
});

test('d, h, b tronqués ou taille de blob invalide : null', () => {
  const d = encodeOsc('/x', [{ d: 1 }]);
  assert.equal(decodeOsc(d.subarray(0, d.length - 4)), null);
  const h = encodeOsc('/x', [{ h: 1 }]);
  assert.equal(decodeOsc(h.subarray(0, h.length - 4)), null);
  const b = encodeOsc('/x', [new Uint8Array([1, 2, 3, 4])]);
  b.writeInt32BE(1000, b.length - 8); // taille annoncée trop grande
  assert.equal(decodeOsc(b), null);
  b.writeInt32BE(-1, b.length - 8);
  assert.equal(decodeOsc(b), null);
});
