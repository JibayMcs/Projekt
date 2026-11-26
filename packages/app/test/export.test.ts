import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, rm, writeFile, mkdir, chmod } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { analyzeAudio, parseWav } from '../src/main/audio-offline.ts';
import { embeddedCandidates, exportFileName, exportSize, ffmpegArgs, parseExportSpec, resolveFfmpeg, safeFilePart } from '../src/main/ffmpeg.ts';

function wav(samples: Int16Array, rate: number, channels: number, extraChunk = false): Buffer {
  const data = Buffer.from(samples.buffer, samples.byteOffset, samples.byteLength);
  const extra = extraChunk ? Buffer.concat([Buffer.from('LIST'), Buffer.from([3, 0, 0, 0]), Buffer.from('abc\0')]) : Buffer.alloc(0);
  const h = Buffer.alloc(44);
  h.write('RIFF', 0);
  h.writeUInt32LE(36 + extra.length + data.length, 4);
  h.write('WAVE', 8);
  h.write('fmt ', 12);
  h.writeUInt32LE(16, 16);
  h.writeUInt16LE(1, 20);
  h.writeUInt16LE(channels, 22);
  h.writeUInt32LE(rate, 24);
  h.writeUInt32LE(rate * channels * 2, 28);
  h.writeUInt16LE(channels * 2, 32);
  h.writeUInt16LE(16, 34);
  h.write('data', 36);
  h.writeUInt32LE(data.length, 40);
  // Chunk supplémentaire (taille impaire, complété à 2) avant data : l'en-tête n'est pas supposé de 44 octets.
  if (extraChunk) return Buffer.concat([h.subarray(0, 36), extra, h.subarray(36), data]);
  return Buffer.concat([h, data]);
}

test('parseWav lit la cadence, les canaux et la durée, même avec un chunk en plus', () => {
  const s = new Int16Array(48000 * 2 * 2); // 2 s stéréo
  for (const extra of [false, true]) {
    const info = parseWav(wav(s, 48000, 2, extra));
    assert.equal(info.sampleRate, 48000);
    assert.equal(info.channels, 2);
    assert.equal(info.dataBytes, s.byteLength);
    assert.equal(info.duration, 2);
  }
});

test('parseWav borne la taille à celle du fichier et refuse ce qui n est pas un WAV PCM 16 bits', () => {
  const full = wav(new Int16Array(1000), 8000, 1);
  assert.equal(parseWav(full.subarray(0, 44 + 501)).dataBytes, 500);
  assert.throws(() => parseWav(Buffer.from('pas un wav du tout')), /pas un fichier WAV/);
});

test('parseWav se rabat sur la taille réelle quand la taille déclarée est 0 (capture interrompue)', () => {
  // En-tête écrit au début de la capture (taille de données à 0), puis 1 s stéréo de PCM réel.
  const s = new Int16Array(48000 * 2 * 1);
  const full = wav(s, 48000, 2);
  full.writeUInt32LE(0, 40);
  full.writeUInt32LE(0, 4);
  const info = parseWav(full);
  assert.equal(info.dataBytes, s.byteLength);
  assert.equal(info.duration, 1);
  // Taille déclarée plus grande que le fichier (fichier tronqué) : même rabattement, sans octet partiel de trame.
  const cut = wav(new Int16Array(48000 * 2), 48000, 2);
  cut.writeUInt32LE(999999, 40);
  assert.equal(parseWav(cut.subarray(0, 44 + 4 * 1001 + 3)).dataBytes, 4 * 1001);
  // Durée lue sur l'en-tête partiel avec la taille réelle du fichier (cas de listCaptures).
  const head = full.subarray(0, 44);
  assert.equal(parseWav(head, full.length).duration, 1);
});

test('analyzeAudio : silence puis attaque, une image audio par image vidéo', () => {
  const rate = 48000;
  const pcm = new Int16Array(rate * 2); // 2 s mono : silence puis basse à 60 Hz à partir de 1 s
  for (let i = rate; i < pcm.length; i++) pcm[i] = Math.round(Math.sin((2 * Math.PI * 60 * i) / rate) * 20000);
  const frames = analyzeAudio(pcm, 1, rate, 30, 60);
  assert.equal(frames.length, 60);
  assert.equal(frames[10]!.bass, 0);
  assert.equal(frames[10]!.energy, 0);
  const loud = frames[45]!;
  assert.ok(loud.bass > 0.5, `basse ${loud.bass}`);
  assert.ok(loud.bass > loud.high, 'la basse domine les aigus');
  // Attaque détectée juste après 1 s.
  assert.ok(frames.slice(30, 36).some((f) => f.onset === 1), 'attaque détectée');
  for (const f of frames) for (const v of Object.values(f)) assert.ok(v >= 0 && v <= 1);
});

test('ffmpegArgs : rawvideo rgba retourné, audio AAC 320k, yuv420p, faststart', () => {
  const args = ffmpegArgs({ width: 1920, height: 1080, fps: 30, encoder: 'libx264', audio: '/c/audio.wav', output: '/v/x.mp4.part', bottomUp: true });
  const after = (flag: string) => args[args.indexOf(flag) + 1];
  assert.equal(after('-f'), 'rawvideo');
  assert.equal(after('-pix_fmt'), 'rgba');
  assert.equal(after('-s'), '1920x1080');
  assert.equal(after('-framerate'), '30');
  assert.match(after('-vf')!, /^vflip,.*format=yuv420p$/);
  assert.equal(after('-c:v'), 'libx264');
  assert.equal(after('-preset'), 'medium');
  assert.equal(after('-crf'), '16');
  assert.equal(after('-c:a'), 'aac');
  assert.equal(after('-b:a'), '320k');
  assert.equal(after('-movflags'), '+faststart');
  assert.ok(args.includes('yuv420p'));
  assert.equal(args.at(-1), '/v/x.mp4.part');
  assert.equal(args.at(-2), 'mp4');

  const nv = ffmpegArgs({ width: 64, height: 64, fps: 60, encoder: 'h264_nvenc', output: 'o', bottomUp: false });
  assert.equal(nv[nv.indexOf('-c:v') + 1], 'h264_nvenc');
  assert.ok(!nv.includes('-c:a'), 'pas de piste audio sans audio.wav');
  assert.ok(!nv[nv.indexOf('-vf') + 1]!.includes('vflip'));
});

test('resolveFfmpeg : PROJEKT_FFMPEG, puis embarqué, puis PATH', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'projekt-ffmpeg-'));
  try {
    const exe = process.platform === 'win32' ? 'ffmpeg.exe' : 'ffmpeg';
    const forced = join(dir, 'forced', exe), bundled = join(dir, 'bundled', exe), inPath = join(dir, 'path', exe);
    for (const p of [forced, bundled, inPath]) {
      await mkdir(join(p, '..'), { recursive: true });
      await writeFile(p, '');
      await chmod(p, 0o755);
    }
    const PATH = join(dir, 'path');
    assert.deepEqual(resolveFfmpeg([bundled], { PROJEKT_FFMPEG: forced, PATH }), { path: forced, source: 'PROJEKT_FFMPEG' });
    assert.deepEqual(resolveFfmpeg([join(dir, 'absent'), bundled], { PATH }), { path: bundled, source: 'embarqué' });
    assert.deepEqual(resolveFfmpeg([join(dir, 'absent')], { PATH }), { path: inPath, source: 'PATH' });
    assert.throws(() => resolveFfmpeg([], { PATH: join(dir, 'vide') }), /ffmpeg introuvable/);
    assert.throws(() => resolveFfmpeg([], { PROJEKT_FFMPEG: join(dir, 'nope'), PATH }), /PROJEKT_FFMPEG/);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test('embeddedCandidates : ressources du paquet puis cache de développement', () => {
  const c = embeddedCandidates({ resourcesPath: '/opt/Projekt/resources', appPath: '/src/app', platform: 'win32', arch: 'x64' });
  assert.deepEqual(c, [join('/opt/Projekt/resources', 'ffmpeg', 'ffmpeg.exe'), join('/src/app', 'vendor', 'ffmpeg', 'win32-x64', 'ffmpeg.exe')]);
});

test('noms de fichier, tailles et spécification d export', () => {
  assert.equal(exportFileName('Démo - mer au couchant', '2026-11-26_14-30-05'), 'Projekt-Demo-mer-au-couchant-2026-11-26_14-30-05.mp4');
  assert.equal(safeFilePart('***'), 'clip');
  assert.equal(safeFilePart('a/b\\c:d'), 'a-b-c-d');
  assert.deepEqual(exportSize(1921, 1079), { width: 1922, height: 1080 });
  assert.deepEqual(parseExportSpec('1920x1080@30'), { width: 1920, height: 1080, fps: 30 });
  assert.deepEqual(parseExportSpec('3840x2160'), { width: 3840, height: 2160, fps: 60 });
  assert.equal(parseExportSpec(''), null);
  assert.equal(parseExportSpec(undefined), null);
});
