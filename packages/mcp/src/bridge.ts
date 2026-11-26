import {
  BRIDGE_DEFAULT_PORT,
  type BridgeMethod,
  type BridgeMethods,
  type BridgeResponse,
} from '@projekt/core';

const TIMEOUT_MS = 15_000;

/** Client WebSocket vers l'application Projekt (qui doit être lancée). */
export class BridgeClient {
  private ws: WebSocket | null = null;
  private nextId = 1;
  private pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>();
  private readonly url: string;

  constructor(port = Number(process.env.PROJEKT_PORT ?? BRIDGE_DEFAULT_PORT)) {
    this.url = `ws://127.0.0.1:${port}`;
  }

  async call<M extends BridgeMethod>(
    method: M,
    params: BridgeMethods[M]['params'],
  ): Promise<BridgeMethods[M]['result']> {
    return (await this.callAny(method, params)) as BridgeMethods[M]['result'];
  }

  /** Méthodes hors du protocole typé du cœur (Projekt Link v2 : capture_status, list_captures). */
  async callAny(method: string, params: unknown): Promise<unknown> {
    const ws = await this.connect();
    const id = this.nextId++;
    return new Promise<unknown>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`Pas de réponse de l'application pour "${method}"`));
      }, TIMEOUT_MS);
      this.pending.set(id, {
        resolve: (v) => (clearTimeout(timer), resolve(v)),
        reject: (e) => (clearTimeout(timer), reject(e)),
      });
      ws.send(JSON.stringify({ id, method, params }));
    });
  }

  private connect(): Promise<WebSocket> {
    if (this.ws?.readyState === WebSocket.OPEN) return Promise.resolve(this.ws);
    return new Promise((resolve, reject) => {
      const ws = new WebSocket(this.url);
      ws.addEventListener('open', () => {
        this.ws = ws;
        resolve(ws);
      });
      ws.addEventListener('error', () =>
        reject(new Error(`L'application Projekt ne répond pas sur ${this.url}. Lance-la avec "npm run dev".`)),
      );
      ws.addEventListener('close', () => {
        this.ws = null;
        for (const p of this.pending.values()) p.reject(new Error("Connexion à l'application perdue"));
        this.pending.clear();
      });
      ws.addEventListener('message', (ev) => {
        const msg = JSON.parse(String(ev.data)) as BridgeResponse;
        const p = this.pending.get(msg.id);
        if (!p) return;
        this.pending.delete(msg.id);
        if ('error' in msg) p.reject(new Error(msg.error.message));
        else p.resolve(msg.result);
      });
    });
  }
}
