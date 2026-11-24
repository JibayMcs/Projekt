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
