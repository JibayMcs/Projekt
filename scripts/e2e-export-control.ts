// Pilote l'export du clip comme le plugin Master (docs/projekt-link.md, Version 2), pour scripts/e2e-export.sh.
// Usage : node scripts/e2e-export-control.ts wait                       attend que Projekt réponde
//         node scripts/e2e-export-control.ts export W H FPS [--cancel]   (--cancel : annule d'abord un export en cours de route)
// Port : PROJEKT_LINK_PORT, sinon 47810. Affiche les status reçus ; la dernière ligne « FICHIER <chemin> » donne le clip.
import dgram from 'node:dgram';
import { existsSync, readdirSync } from 'node:fs';
import { decodeOsc, encodeOsc } from '../packages/app/src/main/osc.ts';

const port = Number(process.env.PROJEKT_LINK_PORT) || 47810;
const [mode, w, h, f] = process.argv.slice(2);
const cancelFirst = process.argv.includes('--cancel');
const exportDir = process.env.PROJEKT_EXPORT_DIR;

interface Status {
  capture: number;
  progress: number;
  message: string;
}

const socket = dgram.createSocket('udp4');
await new Promise<void>((resolve) => socket.bind(0, '127.0.0.1', resolve));
const send = (address: string, args: Parameters<typeof encodeOsc>[1]) => socket.send(encodeOsc(address, args), port, '127.0.0.1');
const hello = () => send('/projekt/hello', [16, 'master', 'e2e']);

let waiters: ((s: Status) => boolean)[] = [];
let lastLine = '';
socket.on('message', (msg) => {
  const m = decodeOsc(msg);
  if (m?.address !== '/projekt/status') return;
  const [, , capture, progress, message] = m.args;
  const s: Status = { capture: Number(capture), progress: Number(progress), message: String(message) };
  const line = `status : capture=${s.capture} export=${s.progress.toFixed(3)} message="${s.message}"`;
  if (line !== lastLine) console.log(line);
  lastLine = line;
  waiters = waiters.filter((cb) => !cb(s));
});

/** Attend un status qui vérifie `ok` (hello répété toutes les secondes, comme le plugin). */
function until(ok: (s: Status) => boolean, timeoutMs: number, what: string): Promise<Status> {
  return new Promise((resolve, reject) => {
    const timer = setInterval(hello, 1000);
    const limit = setTimeout(() => {
      clearInterval(timer);
      reject(new Error(`Délai dépassé : ${what}`));
    }, timeoutMs);
    waiters.push((s) => {
      if (!ok(s)) return false;
      clearInterval(timer);
      clearTimeout(limit);
      resolve(s);
      return true;
    });
    hello();
  });
}

const fail = (message: string): never => {
  console.error(`ÉCHEC : ${message}`);
  process.exit(1);
};

try {
  if (mode === 'wait') {
    await until(() => true, 60_000, 'Projekt ne répond pas');
  } else if (mode === 'export') {
    const args = [Number(w) || 3840, Number(h) || 2160, Number(f) || 60];
    // Pas d'export pendant l'écriture de la capture.
    await until((s) => s.capture === 0, 30_000, 'capture toujours en cours');
    if (cancelFirst) {
      send('/projekt/control', ['export', ...args]);
      await until((s) => s.progress >= 0.05, 120_000, "l'export ne démarre pas");
      send('/projekt/control', ['export_cancel']);
      await until((s) => s.progress < 0 && s.message === 'Export annulé', 30_000, "l'annulation n'aboutit pas");
      const left = exportDir && existsSync(exportDir) ? readdirSync(exportDir) : [];
      if (left.length) fail(`fichiers restés après annulation : ${left.join(', ')}`);
      console.log('Annulation : ffmpeg arrêté, aucun fichier partiel.');
    }
    send('/projekt/control', ['export', ...args]);
    const end = await until((s) => s.progress < 0 && /^(Clip exporté|Export impossible)/.test(s.message), 15 * 60_000, "l'export ne se termine pas");
    if (!end.message.startsWith('Clip exporté : ')) fail(end.message);
    console.log(`FICHIER ${end.message.slice('Clip exporté : '.length)}`);
  } else {
    fail('mode inconnu (wait ou export)');
  }
} catch (e) {
  fail((e as Error).message);
}
socket.close();
