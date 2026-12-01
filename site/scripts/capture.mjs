// Screenshots of the site through Chrome DevTools (headless, no dependency).
// Usage:
//   node scripts/capture.mjs ORIGIN OUTDIR [PREFIX]   home (full page), a docs page, mobile menus,
//                                                      desktop 1440 / mobile 390, dark and light
//   node scripts/capture.mjs ORIGIN --overflow        lists the pages wider than 390 px (all pages
//                                                      of dist/, run after `npm run build`)
// Never point it at the user's screen: Chrome runs headless with a throwaway profile.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';

const [origin, out, prefix = ''] = process.argv.slice(2);
if (!origin || !out) throw new Error('usage: capture.mjs ORIGIN (OUTDIR [PREFIX] | --overflow)');
const overflowMode = out === '--overflow';
if (!overflowMode) mkdirSync(out, { recursive: true });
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
const evaluate = async (expression) => (await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true })).result?.result?.value;
const save = (name, shot) => writeFileSync(join(out, `${prefix}${name}.png`), Buffer.from(shot.result.data, 'base64'));

/** Sets the stored theme ('light' | 'dark' | null for a first visit) then loads the page. */
async function open(path, theme, query = '') {
  await send('Page.navigate', { url: origin + '/' });
  await sleep(500);
  await evaluate(theme === null ? "localStorage.removeItem('starlight-theme')" : `localStorage.setItem('starlight-theme','${theme}')`);
  await send('Page.navigate', { url: origin + path + query });
  await sleep(2500);
}

async function fullPage(name, w, scale) {
  await evaluate("document.querySelectorAll('img[loading=lazy]').forEach((i) => (i.loading = 'eager'))");
  // Scroll through the page so lazy images and observers fire, then back to the top.
  await evaluate('(async () => { for (let y = 0; y < document.documentElement.scrollHeight; y += 600) { scrollTo(0, y); await new Promise((r) => setTimeout(r, 60)); } scrollTo(0, 0); })()');
  await sleep(1500);
  const height = await evaluate('document.documentElement.scrollHeight');
  save(name, await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { x: 0, y: 0, width: w, height, scale } }));
}

if (overflowMode) {
  // Every built page, at 390 px: report those whose document is wider than the viewport.
  const dist = join(process.cwd(), 'dist');
  const pages = [];
  const walk = (dir) => readdirSync(dir).forEach((f) => {
    const p = join(dir, f);
    if (statSync(p).isDirectory()) walk(p);
    else if (f === 'index.html') pages.push('/' + relative(dist, dir).replace(/\\/g, '/') + (dir === dist ? '' : '/'));
  });
  walk(dist);
  await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  let bad = 0;
  for (const path of pages.map((p) => p.replace('//', '/'))) {
    await send('Page.navigate', { url: origin + path + '?shader-still' });
    await sleep(900);
    const w = await evaluate('document.documentElement.scrollWidth');
    if (w > 390) { bad++; console.log(`overflow ${w}px ${path}`); }
  }
  console.log(`${pages.length} pages checked at 390 px, ${bad} overflowing`);
} else {
  const sizes = [['bureau', 1440, 900, false], ['mobile', 390, 844, true]];
  for (const theme of ['dark', 'light']) {
    await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
    for (const [size, w, h, mobile] of sizes) {
      await send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile });
      // Home, first screen and whole page down to the footer.
      await open('/', theme, '?shader-still&shader-t=4');
      save(`accueil-${size}-${theme}`, await send('Page.captureScreenshot', { format: 'png' }));
      await fullPage(`accueil-complet-${size}-${theme}`, w, mobile ? 1 : 0.5);
      // A docs page.
      await open('/guide/', theme);
      save(`doc-${size}-${theme}`, await send('Page.captureScreenshot', { format: 'png' }));
      if (mobile) {
        await open('/', theme, '?shader-still&shader-t=4');
        await evaluate("document.querySelector('.site-header__menu-button')?.click()");
        await sleep(500);
        save(`accueil-menu-${size}-${theme}`, await send('Page.captureScreenshot', { format: 'png' }));
        await open('/guide/', theme);
        await evaluate("document.querySelector('.sl-menu-button')?.click()");
        await sleep(500);
        await evaluate("document.querySelectorAll('#starlight__sidebar, #starlight__sidebar *').forEach((e) => { e.scrollTop = e.scrollHeight; })");
        await sleep(300);
        save(`doc-menu-${size}-${theme}`, await send('Page.captureScreenshot', { format: 'png' }));
      }
    }
  }
  // First visit (nothing stored): the switch state shown on the home page then on the docs.
  await send('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await open('/', null, '?shader-still');
  const home = await evaluate("document.querySelector('.theme-switch')?.dataset.value");
  await send('Page.navigate', { url: origin + '/guide/' });
  await sleep(1500);
  const docs = await evaluate("document.querySelector('.theme-switch')?.dataset.value");
  const stored = await evaluate("localStorage.getItem('starlight-theme')");
  console.log(`first visit: home switch=${home}, docs switch=${docs}, stored=${JSON.stringify(stored)}`);
}
ws.close();
chrome.kill();
await sleep(800);
rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
