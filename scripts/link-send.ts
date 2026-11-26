// Envoie une séquence de messages OSC conformes à docs/projekt-link.md, pour tester sans Ableton.
// Usage : node scripts/link-send.ts [slot] [durée en secondes]   (port : PROJEKT_LINK_PORT, sinon 47810)
//         node scripts/link-send.ts master [durée en secondes]   (simule le plugin Master : commandes, audio, status affichés)
import dgram from 'node:dgram';
import { encodeOsc } from '../packages/app/src/main/osc.ts';

const port = Number(process.env.PROJEKT_LINK_PORT) || 47810;
const seconds = Number(process.argv[3]) || 10;
if (process.argv[2] === 'master') {
  await (await import('./link-send-master.ts')).runMaster(port, seconds);
  process.exit(0);
}
const slot = Number(process.argv[2]) || 1;
const BPM = 120;

const socket = dgram.createSocket('udp4');
const send = (address: string, args: (number | string | { f: number })[]) =>
  socket.send(encodeOsc(address, args), port, '127.0.0.1');

const start = Date.now();
const elapsed = () => (Date.now() - start) / 1000;
let playing = true;
let note = -1;
let lastBeat = -1;

send('/projekt/hello', [slot, 'notes', '0.1.0']);
send('/projekt/hello', [slot, 'fx', '0.1.0']);
send('/projekt/transport', [1, { f: BPM }, { f: 0 }, 4, 4]);
console.log(`Envoi vers 127.0.0.1:${port}, slot ${slot}, ${seconds} s à ${BPM} bpm`);

const timer = setInterval(() => {
  const t = elapsed();
  if (t >= seconds) {
    if (note >= 0) send('/projekt/note', [slot, note, { f: 0 }, 1]);
    send('/projekt/transport', [0, { f: BPM }, { f: t * (BPM / 60) }, 4, 4]);
    clearInterval(timer);
    socket.close();
    console.log('Terminé.');
    return;
  }
  const beats = t * (BPM / 60);
  send('/projekt/transport', [playing ? 1 : 0, { f: BPM }, { f: beats }, 4, 4]);

  // Une note par temps (gamme montante), tenue un demi-temps.
  const beat = Math.floor(beats);
  if (beat !== lastBeat) {
    if (note >= 0) send('/projekt/note', [slot, note, { f: 0 }, 1]);
    note = 48 + (beat % 8) * 2;
    send('/projekt/note', [slot, note, { f: 0.5 + 0.5 * ((beat % 4) / 3) }, 1]);
    lastBeat = beat;
  } else if (note >= 0 && beats - beat > 0.5) {
    send('/projekt/note', [slot, note, { f: 0 }, 1]);
    note = -1;
  }

  // Macros : onde lente, une par index ; resynchronisées à chaque tour.
  for (let i = 1; i <= 8; i++) send('/projekt/macro', [slot, i, { f: 0.5 + 0.5 * Math.sin(t * (0.5 + i * 0.2)) }]);
  // Niveau : pulsation sur chaque temps.
  const rms = 0.6 * Math.exp(-(beats - beat) * 4);
  send('/projekt/level', [slot, { f: rms }, { f: Math.min(1, rms * 1.4) }]);
  if (Math.floor(t) !== Math.floor(t - 1 / 60) && Math.floor(t) % 2 === 0) send('/projekt/hello', [slot, 'notes', '0.1.0']);
}, 1000 / 60);
