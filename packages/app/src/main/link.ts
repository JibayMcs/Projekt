import dgram from 'node:dgram';
import { applyLinkMessage, createLinkState, type LinkMessage, type LinkState } from '@projekt/core';
import { decodeOsc } from './osc.ts';

export const LINK_DEFAULT_PORT = 47810;
/** Au plus 60 envois par seconde vers les fenêtres. */
const SEND_INTERVAL_MS = 1000 / 60;

export interface LinkReceiver {
  /** Port réellement écouté (utile avec le port 0), null si le port n'a pas pu être ouvert. */
  readonly port: number | null;
  readonly state: LinkState;
  /** Envoie un datagramme (réponses au plugin Master). Sans effet si le socket est fermé. */
  send(data: Buffer, port: number, address: string): void;
  close(): void;
}

export interface LinkReceiverOptions {
  /** Défaut : PROJEKT_LINK_PORT, sinon 47810. */
  port?: number;
  host?: string;
  /** Appelé au plus 60 fois par seconde, seulement si l'état a changé. */
  onState: (state: LinkState) => void;
  /**
   * Appelé pour chaque message décodé, juste après l'application à l'état (`state` est l'état à jour),
   * avec l'adresse et le port source. `receivedAt` est l'horloge `now` en secondes.
   */
  onMessage?: (message: LinkMessage, from: { address: string; port: number }, state: LinkState, receivedAt: number) => void;
  /** Horloge en secondes. */
  now?: () => number;
  log?: (message: string) => void;
}

export function linkPort(): number {
  const raw = process.env.PROJEKT_LINK_PORT;
  const n = Number(raw);
  return raw && Number.isInteger(n) && n >= 0 && n <= 65535 ? n : LINK_DEFAULT_PORT;
}

/** Récepteur UDP du plugin Projekt Link. Un port pris ou une erreur réseau sont journalisés, jamais fatals. */
export function startLinkReceiver(opts: LinkReceiverOptions): Promise<LinkReceiver> {
  const log = opts.log ?? ((m: string) => console.warn(m));
  const now = opts.now ?? (() => Date.now() / 1000);
  const host = opts.host ?? '127.0.0.1';
  const wanted = opts.port ?? linkPort();
  const socket = dgram.createSocket('udp4');
  let state = createLinkState();
  let sent = state;
  let timer: NodeJS.Timeout | undefined;
  let boundPort: number | null = null;
  let closed = false;

  const flush = () => {
    timer = undefined;
    if (state === sent || closed) return;
    sent = state;
    try {
      opts.onState(state);
    } catch (e) {
      log(`Projekt Link : envoi aux fenêtres impossible (${(e as Error).message})`);
    }
  };

  socket.on('message', (msg, rinfo) => {
    const m = decodeOsc(msg);
    if (!m) return;
    const at = now();
    // Les blocs audio ne portent rien pour l'état : on évite une copie d'état à 100 messages par seconde.
    if (m.address !== '/projekt/audio') state = applyLinkMessage(state, m, at);
    try {
      opts.onMessage?.(m, { address: rinfo.address, port: rinfo.port }, state, at);
    } catch (e) {
      log(`Projekt Link : traitement d'un message impossible (${(e as Error).message})`);
    }
    if (state !== sent && !timer) timer = setTimeout(flush, SEND_INTERVAL_MS);
  });

  const receiver: LinkReceiver = {
    get port() {
      return boundPort;
    },
    get state() {
      return state;
    },
    send(data, port, address) {
      if (closed || boundPort === null) return;
      socket.send(data, port, address, (err) => {
        if (err) log(`Projekt Link : envoi impossible (${err.message})`);
      });
    },
    close() {
      closed = true;
      clearTimeout(timer);
      try {
        socket.close();
      } catch {
        /* déjà fermé */
      }
    },
  };

  return new Promise((resolve) => {
    socket.on('error', (e: NodeJS.ErrnoException) => {
      if (boundPort === null) {
        log(`Projekt Link désactivé : port UDP ${wanted} indisponible (${e.code ?? e.message})`);
        receiver.close();
        resolve(receiver);
      } else log(`Projekt Link : erreur réseau (${e.message})`);
    });
    socket.bind(wanted, host, () => {
      boundPort = socket.address().port;
      log(`Projekt Link : écoute sur ${host}:${boundPort}`);
      resolve(receiver);
    });
  });
}
