import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, readFile, readdir, rm, stat } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { applyLinkMessage, createLinkState, createScene, parseCaptureEvents, parseCaptureMeta, type LinkMessage, type LinkState } from '@projekt/core';
import { CaptureManager } from '../src/main/capture-manager.ts';
import { deleteCapture, listCaptures, type CaptureFileMeta } from '../src/main/capture-writer.ts';
import { decodeOsc, encodeOsc } from '../src/main/osc.ts';
import { encodeStatus, MasterController, parseControl } from '../src/main/master.ts';

const RATE = 48000;
const FRAMES = 512;
const START = RATE * 60;
const f = (x: number) => ({ f: x });

/** Passe par l'encodage OSC pour tester aussi le décodage des types d, h et b. */
function msg(address: string, args: Parameters<typeof encodeOsc>[1]): LinkMessage {
  return decodeOsc(encodeOsc(address, args))!;
}

function audio(block: number): LinkMessage {
  const pcm = Buffer.alloc(FRAMES * 4);
  for (let i = 0; i < FRAMES; i++) {
    const v = Math.round(Math.sin((2 * Math.PI * 440 * (block * FRAMES + i)) / RATE) * 12000);
    pcm.writeInt16LE(v, i * 4);
    pcm.writeInt16LE(v, i * 4 + 2);
  }
  return msg('/projekt/audio', [{ h: START + block * FRAMES }, { d: (block * FRAMES * 2) / RATE }, RATE, 2, new Uint8Array(pcm)]);
}

/** Simule la réception : état mis à jour, puis le gestionnaire, comme link.ts. */
function feeder(manager: CaptureManager) {
  let state: LinkState = createLinkState();
  let t0 = 1_000_000;
  return (m: LinkMessage, advanceMs = 0): void => {
    t0 += advanceMs;
    if (m.address !== '/projekt/audio') state = applyLinkMessage(state, m, t0 / 1000);
    manager.onMessage(m, state, t0);
  };
}

async function tempRoot(): Promise<string> {
  return mkdtemp(join(tmpdir(), 'projekt-capture-'));
}

async function waitFor(cond: () => boolean): Promise<void> {
  for (let i = 0; i < 200 && !cond(); i++) await new Promise((r) => setTimeout(r, 10));
  assert.ok(cond(), 'condition non atteinte');
}

test('capture simulée : WAV valide, durée juste, events.jsonl relisible, capture.json', async () => {
  const root = await tempRoot();
  try {
    let finished: CaptureFileMeta | undefined;
    const scene = createScene('Ma scène');
    const manager = new CaptureManager({
      root: () => root,
      sceneInfo: () => ({ scene, scenePath: '/x/scene.json', sceneNumber: 3 }),
      onChange: (m) => void (m && (finished = m)),
    });
    const feed = feeder(manager);

    // Non armée : rien n'est écrit.
    feed(msg('/projekt/transport', [1, f(120), f(0), 4, 4]));
    assert.equal(manager.state, 0);
    feed(msg('/projekt/transport', [0, f(120), f(0), 4, 4]));

    manager.setArmed(true);
    assert.equal(manager.state, 1);
    feed(msg('/projekt/hello', [1, 'notes', '0.1.0']));
    assert.equal(manager.state, 1, 'armée mais le transport ne joue pas');

    feed(msg('/projekt/transport', [1, f(120), f(0), 4, 4]));
    assert.equal(manager.state, 2);

    const blocks = 100; // 100 x 512 = 51200 trames
    for (let b = 0; b < blocks; b++) {
      if (b === 40) continue; // un bloc manquant : silence
      feed(audio(b), (FRAMES / RATE) * 1000);
      if (b === 10) feed(msg('/projekt/macro', [1, 2, f(0.5)]));
    }
    feed(msg('/projekt/transport', [0, f(120), f(1), 4, 4]));
    await waitFor(() => finished !== undefined);
    assert.equal(manager.state, 1, 'armée, plus en enregistrement');

    const dirs = await readdir(root);
    assert.equal(dirs.length, 1);
    const dir = join(root, dirs[0]!);

    // WAV
    const wav = await readFile(join(dir, 'audio.wav'));
    assert.equal(wav.toString('latin1', 0, 4), 'RIFF');
    assert.equal(wav.toString('latin1', 8, 12), 'WAVE');
    assert.equal(wav.readUInt16LE(20), 1);
    assert.equal(wav.readUInt16LE(22), 2);
    assert.equal(wav.readUInt32LE(24), RATE);
    assert.equal(wav.readUInt16LE(34), 16);
    const dataBytes = wav.readUInt32LE(40);
    assert.equal(dataBytes, blocks * FRAMES * 4);
    assert.equal(wav.length, 44 + dataBytes);
    assert.equal(wav.readUInt32LE(4), 36 + dataBytes);
    // Placement : le bloc 5 est à sa place, le bloc 40 manquant est du silence.
    const sample = (frame: number) => wav.readInt16LE(44 + frame * 4);
    assert.equal(sample(5 * FRAMES + 100), Math.round(Math.sin((2 * Math.PI * 440 * (5 * FRAMES + 100)) / RATE) * 12000));
    for (let i = 0; i < FRAMES; i++) assert.equal(sample(40 * FRAMES + i), 0);

    // Durée
    const expected = (blocks * FRAMES) / RATE;
    const meta = parseCaptureMeta(await readFile(join(dir, 'capture.json'), 'utf8'))! as CaptureFileMeta;
    assert.ok(Math.abs(meta.duration - expected) < 0.05, `durée ${meta.duration} attendue ${expected}`);
    assert.equal(meta.sampleRate, RATE);
    assert.equal(meta.channels, 2);
    assert.equal(meta.startSample, START);
    assert.equal(meta.bpm, 120);
    assert.equal(meta.scene, 3);
    assert.equal(meta.sceneName, 'Ma scène');
    assert.equal(meta.scenePath, '/x/scene.json');
    assert.equal(meta.hasAudio, true);
    const copy = JSON.parse(await readFile(join(dir, 'scene.json'), 'utf8'));
    assert.equal(copy.name, 'Ma scène');
    assert.equal(finished!.duration, meta.duration);

    // events.jsonl : relisible par le parseur du cœur, temps sur l'horloge audio, sans l'audio.
    const events = parseCaptureEvents(await readFile(join(dir, 'events.jsonl'), 'utf8'));
    assert.ok(events.length >= 4);
    assert.ok(events.every((e) => e.address !== '/projekt/audio'));
    const macro = events.find((e) => e.address === '/projekt/macro')!;
    assert.deepEqual(macro.args, [1, 2, 0.5]);
    // Reçu juste après le bloc 10 : daté à la fin de ce bloc (bloc 11 commence), pas à son début.
    assert.ok(Math.abs(macro.t - (11 * FRAMES) / RATE) < 0.002, `t macro ${macro.t}`);
    assert.ok(events.some((e) => e.address === '/projekt/transport' && e.args[0] === 0));
    assert.ok(events.every((e) => e.t >= 0 && e.t <= meta.duration + 0.1));

    // Liste et suppression
    const list = await listCaptures(root);
    assert.equal(list.length, 1);
    assert.equal(list[0]!.hasAudio, true);
    await assert.rejects(deleteCapture(root, '../x'));
    assert.equal(await deleteCapture(root, list[0]!.id), true);
    assert.deepEqual(await listCaptures(root), []);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('capture sans audio : valide, temps sur l\'horloge du transport', async () => {
  const root = await tempRoot();
  try {
    let finished: CaptureFileMeta | undefined;
    const manager = new CaptureManager({ root: () => root, sceneInfo: () => ({ scene: createScene('S') }), onChange: (m) => void (m && (finished = m)) });
    const feed = feeder(manager);
    manager.setArmed(true);
    feed(msg('/projekt/transport', [1, f(120), f(8), 4, 4]));
    feed(msg('/projekt/macro', [1, 1, f(0.7)]), 1000); // une seconde plus tard : 2 temps à 120 bpm
    feed(msg('/projekt/transport', [0, f(120), f(12), 4, 4]), 1000);
    await waitFor(() => finished !== undefined);
    const dir = join(root, (await readdir(root))[0]!);
    assert.deepEqual((await readdir(dir)).sort(), ['capture.json', 'events.jsonl', 'scene.json']);
    const events = parseCaptureEvents(await readFile(join(dir, 'events.jsonl'), 'utf8'));
    const macro = events.find((e) => e.address === '/projekt/macro')!;
    assert.ok(Math.abs(macro.t - 1) < 0.01, `t macro ${macro.t}`);
    assert.equal(finished!.hasAudio, false);
    assert.ok(finished!.duration >= 1.9);
    assert.equal((await stat(join(dir, 'capture.json'))).isFile(), true);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('désarmer arrête une capture en cours', async () => {
  const root = await tempRoot();
  try {
    let finished: CaptureFileMeta | undefined;
    const manager = new CaptureManager({ root: () => root, sceneInfo: () => ({ scene: createScene('S') }), onChange: (m) => void (m && (finished = m)) });
    const feed = feeder(manager);
    manager.setArmed(true);
    feed(msg('/projekt/transport', [1, f(120), f(0), 4, 4]));
    feed(audio(0), 10);
    manager.setArmed(false);
    assert.equal(manager.state, 0);
    await waitFor(() => finished !== undefined);
    assert.equal(finished!.hasAudio, true);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('encodage du status conforme au contrat', () => {
  const m = decodeOsc(encodeStatus({ scene: 'Pendules', capture: 2, exportProgress: -1, message: 'Scène 3 chargée' }))!;
  assert.equal(m.address, '/projekt/status');
  assert.deepEqual(m.args, [1, 'Pendules', 2, -1, 'Scène 3 chargée']);
  const p = decodeOsc(encodeStatus({ scene: '', capture: 0, exportProgress: 0.5, message: '' }))!;
  assert.deepEqual(p.args, [1, '', 0, 0.5, '']);
});

test('décodage des commandes /projekt/control', () => {
  assert.deepEqual(parseControl(['scene', 4]), { action: 'scene', n: 4 });
  assert.deepEqual(parseControl(['black', 2]), { action: 'black', value: 1 });
  assert.deepEqual(parseControl(['fullscreen', 1]), { action: 'fullscreen', on: true });
  assert.deepEqual(parseControl(['capture', 0]), { action: 'capture', on: false });
  assert.deepEqual(parseControl(['export']), { action: 'export', width: 3840, height: 2160, fps: 60 });
  assert.deepEqual(parseControl(['export', 1920, 1080, 30]), { action: 'export', width: 1920, height: 1080, fps: 30 });
  assert.deepEqual(parseControl(['export_cancel']), { action: 'export_cancel' });
  assert.equal(parseControl(['inconnue']), null);
  assert.equal(parseControl([]), null);
});

test('le Master reçoit un status au hello, applique les commandes et signale une scène absente', async () => {
  const sent: { port: number; address: string; args: unknown[] }[] = [];
  const calls: string[] = [];
  const master = new MasterController({
    send: (data, port, address) => sent.push({ port, address, args: decodeOsc(data)!.args }),
    status: () => ({ scene: 'S', capture: 0, exportProgress: -1 }),
    loadSceneNumber: async (n) => (n === 1 ? 'Scène 1 chargée : S' : `Scène ${n} : aucune scène associée`),
    setBlack: (v) => calls.push(`black ${v}`),
    setFullscreen: (on) => void calls.push(`fullscreen ${on}`),
    setCapture: (on) => void calls.push(`capture ${on}`),
    startExport: () => ({ ok: false, message: 'Export pas encore disponible' }),
    cancelExport: () => ({ ok: false, message: 'Export pas encore disponible' }),
  });
  const from = { address: '127.0.0.1', port: 5555 };

  await master.handle(msg('/projekt/hello', [1, 'notes', '0.1.0']), { address: '127.0.0.1', port: 1 });
  assert.equal(sent.length, 0, 'seul un hello master fait répondre');

  await master.handle(msg('/projekt/hello', [16, 'master', '0.2.0']), from);
  assert.equal(sent.length, 1);
  assert.equal(sent[0]!.port, 5555);
  assert.deepEqual(sent[0]!.args, [1, 'S', 0, -1, '']);

  await master.handle(msg('/projekt/control', ['black', f(0.5)]), from);
  await master.handle(msg('/projekt/control', ['fullscreen', 1]), from);
  await master.handle(msg('/projekt/control', ['capture', 1]), from);
  assert.deepEqual(calls, ['black 0.5', 'fullscreen true', 'capture true']);

  await master.handle(msg('/projekt/control', ['scene', 7]), from);
  assert.equal(sent.at(-1)!.args[4], 'Scène 7 : aucune scène associée');
  await master.handle(msg('/projekt/control', ['export', 1920, 1080, 30]), from);
  assert.equal(sent.at(-1)!.args[4], 'Export pas encore disponible');
});
