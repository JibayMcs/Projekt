// Scénario « master » de link-send.ts : simule le plugin Projekt Link Master (docs/projekt-link.md, Version 2).
import dgram from 'node:dgram';
import { decodeOsc, encodeOsc } from '../packages/app/src/main/osc.ts';

const SAMPLE_RATE = 48000;
const FRAMES = 512;
const BPM = 120;
/** Position du morceau au départ : pas zéro, pour vérifier que Projekt place l'audio relativement au départ. */
const START_SAMPLE = SAMPLE_RATE * 60;

export async function runMaster(port: number, seconds: number): Promise<void> {
  const socket = dgram.createSocket('udp4');
  // Un seul socket pour envoyer et recevoir : Projekt répond à l'adresse source du hello.
  await new Promise<void>((resolve) => socket.bind(0, '127.0.0.1', resolve));
  const send = (address: string, args: Parameters<typeof encodeOsc>[1]) => socket.send(encodeOsc(address, args), port, '127.0.0.1');

  socket.on('message', (msg) => {
    const m = decodeOsc(msg);
    if (m?.address !== '/projekt/status') return;
    const [connected, scene, capture, progress, message] = m.args;
    console.log(`status : connecté=${connected} scène="${scene}" capture=${capture} export=${progress} message="${message}"`);
  });

  console.log(`Master simulé vers 127.0.0.1:${port} : ${seconds} s d'audio sinus, ${BPM} bpm`);
  send('/projekt/hello', [16, 'master', '0.2.0']);
  send('/projekt/control', ['capture', 1]);
  send('/projekt/control', ['scene', 1]);
  send('/projekt/control', ['black', { f: 0.25 }]);
  await new Promise((r) => setTimeout(r, 300));
  send('/projekt/control', ['black', { f: 0 }]);

  const total = Math.floor((seconds * SAMPLE_RATE) / FRAMES);
  const start = Date.now();
  for (let b = 0; b < total; b++) {
    const frame0 = b * FRAMES;
    const t = frame0 / SAMPLE_RATE;
    const beats = t * (BPM / 60);
    send('/projekt/transport', [1, { f: BPM }, { f: beats }, 4, 4]);
    const pcm = Buffer.alloc(FRAMES * 4);
    for (let i = 0; i < FRAMES; i++) {
      const v = Math.round(Math.sin((2 * Math.PI * 440 * (frame0 + i)) / SAMPLE_RATE) * 0.5 * 32767);
      pcm.writeInt16LE(v, i * 4);
      pcm.writeInt16LE(v, i * 4 + 2);
    }
    send('/projekt/audio', [{ h: START_SAMPLE + frame0 }, { d: beats }, SAMPLE_RATE, 2, new Uint8Array(pcm)]);
    if (b % 100 === 0) send('/projekt/hello', [16, 'master', '0.2.0']);
    // Cadence temps réel.
    const wait = start + (b + 1) * ((FRAMES / SAMPLE_RATE) * 1000) - Date.now();
    if (wait > 0) await new Promise((r) => setTimeout(r, wait));
  }
  send('/projekt/transport', [0, { f: BPM }, { f: seconds * (BPM / 60) }, 4, 4]);
  await new Promise((r) => setTimeout(r, 500));
  send('/projekt/control', ['capture', 0]);
  await new Promise((r) => setTimeout(r, 500));
  socket.close();
  console.log('Terminé.');
}
