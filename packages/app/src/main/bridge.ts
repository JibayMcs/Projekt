import { WebSocketServer } from 'ws';
import {
  BRIDGE_DEFAULT_PORT,
  type BridgeMethod,
  type BridgeMethods,
  type BridgeRequest,
  type BridgeResponse,
} from '@projekt/core';

export type BridgeHandlers = {
  [M in BridgeMethod]: (params: BridgeMethods[M]['params']) => Promise<BridgeMethods[M]['result']>;
} & {
  /** Méthodes de Projekt Link v2 (état de capture, liste des captures), hors du protocole typé du cœur. */
  capture_status: (params: Record<string, never>) => Promise<unknown>;
  list_captures: (params: Record<string, never>) => Promise<unknown>;
};

/**
 * Pont local pour le serveur MCP. N'écoute que sur 127.0.0.1 :
 * aucune machine du réseau ne peut piloter la scène.
 */
export function startBridge(handlers: BridgeHandlers): WebSocketServer {
  const port = Number(process.env.PROJEKT_PORT ?? BRIDGE_DEFAULT_PORT);
  const wss = new WebSocketServer({ host: '127.0.0.1', port });

  wss.on('connection', (ws) => {
    ws.on('message', async (data) => {
      let req: BridgeRequest;
      try {
        req = JSON.parse(String(data)) as BridgeRequest;
      } catch {
        return;
      }
      let res: BridgeResponse;
      try {
        const handler = handlers[req.method] as ((p: unknown) => Promise<unknown>) | undefined;
        if (!handler) throw new Error(`Méthode inconnue : ${req.method}`);
        res = { id: req.id, result: await handler(req.params ?? {}) };
      } catch (e) {
        res = { id: req.id, error: { message: e instanceof Error ? e.message : String(e) } };
      }
      ws.send(JSON.stringify(res));
    });
  });

  wss.on('error', (e) => console.error(`Pont MCP indisponible sur le port ${port} :`, e.message));
  wss.on('listening', () => console.log(`Pont MCP en écoute sur ws://127.0.0.1:${port}`));
  return wss;
}
