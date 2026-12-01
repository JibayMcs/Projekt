// Final captures (desktop and mobile, light and dark) through Chrome DevTools, no dependency.
// Usage: node scripts/capture.mjs http://localhost:PORT design/captures/final
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const [origin, out] = [process.argv[2], process.argv[3]];
if (!origin || !out) throw new Error('usage: capture.mjs ORIGIN OUTDIR');
mkdirSync(out, { recursive: true });
const port = 9400 + Math.floor(Math.random() * 400);
const profile = mkdtempSync(join(tmpdir(), 'projekt-cap-'));
const chrome = spawn('google-chrome', ['--headless=new', '--no-sandbox', '--disable-gpu', '--hide-scrollbars', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let targets;
for (let i = 0; i < 50 && !targets; i++) {
  try { targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); } catch { await sleep(200); }
}
const ws = new WebSocket(targets.find((t) => t.type === 'page').webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0;
const pending = new Map();
ws.onmessage = (m) => { const d = JSON.parse(m.data); pending.get(d.id)?.(d); };
const send = (method, params = {}) => new Promise((res) => { const n = ++id; pending.set(n, res); ws.send(JSON.stringify({ id: n, method, params })); });

const pages = [['accueil', '/'], ['guide', '/guide/'], ['reference', '/reference/']];
const sizes = [['bureau', 1440, 900, false], ['mobile', 390, 844, true]];
for (const theme of ['dark', 'light']) {
  for (const [sizeName, w, h, mobile] of sizes) {
    await send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile });
    for (const [name, path] of pages) {
      await send('Page.navigate', { url: origin + path });
      await sleep(600);
      await send('Runtime.evaluate', { expression: `localStorage.setItem('starlight-theme','${theme}')` });
      await send('Page.navigate', { url: origin + path + '?shader-still&shader-t=4' });
      await sleep(2500);
      if (mobile && name !== 'accueil') {
        // Open the mobile menu so the switch is visible.
        await send('Runtime.evaluate', { expression: `document.querySelector('.sl-menu-button')?.click()` });
        await sleep(500);
        await send('Runtime.evaluate', { expression: "document.querySelectorAll('#starlight__sidebar, #starlight__sidebar *').forEach((e) => { e.scrollTop = e.scrollHeight; })" });
        await sleep(300);
      }
      const shot = await send('Page.captureScreenshot', { format: 'png' });
      writeFileSync(join(out, `${name}-${sizeName}-${theme}.png`), Buffer.from(shot.result.data, 'base64'));
      if (name === 'accueil' && !mobile) {
        // Whole home page (below the dark hero the page follows the theme).
        await send('Runtime.evaluate', { expression: "document.querySelectorAll('img[loading=lazy]').forEach((i) => (i.loading = 'eager'))" });
        await sleep(1500);
        const dim = await send('Runtime.evaluate', { expression: 'document.documentElement.scrollHeight', returnByValue: true });
        const full = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { x: 0, y: 0, width: w, height: dim.result.result.value, scale: 0.5 } });
        writeFileSync(join(out, `accueil-complet-${theme}.png`), Buffer.from(full.result.data, 'base64'));
      }
    }
  }
}
ws.close();
chrome.kill();
await sleep(800);
rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
