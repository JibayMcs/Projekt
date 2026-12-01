// Regenerates the raster brand files in public/ from the official SVGs and design/share/og.html.
// Usage: node scripts/render-brand.mjs   (needs sharp, from Astro, and google-chrome)
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import sharp from 'sharp';

const site = resolve(import.meta.dirname, '..');
const brand = join(site, 'src/assets/brand');
const pub = join(site, 'public');
mkdirSync(join(pub, 'share'), { recursive: true });

// Icons: the SVG favicon and the ICO (16, 24, 32, 48, 64, 128, 256) are the supplied files.
copyFileSync(join(brand, 'favicon.svg'), join(pub, 'favicon.svg'));
copyFileSync(join(brand, 'projekt.ico'), join(pub, 'favicon.ico'));

const icon = join(brand, 'projekt-icon.svg');
const render = (size) => sharp(icon, { density: (72 * size) / 256 * 2 }).resize(size, size);
// iOS does not support transparency: flatten on graphite.
await render(180).flatten({ background: '#0B0B10' }).png({ compressionLevel: 9 }).toFile(join(pub, 'apple-touch-icon.png'));
await render(192).png({ compressionLevel: 9 }).toFile(join(pub, 'icon-192.png'));
await render(512).png({ compressionLevel: 9 }).toFile(join(pub, 'icon-512.png'));

// Share images: Chrome renders the HTML, sharp quantizes to stay well under 300 KB (WhatsApp).
const tmp = mkdtempSync(join(tmpdir(), 'projekt-og-'));
try {
  for (const [name, hash, h] of [['og-1200x630', '', 630], ['og-1200x1200', '#square', 1200]]) {
    const raw = join(tmp, `${name}.png`);
    execFileSync('google-chrome', [
      '--headless=new', '--no-sandbox', '--disable-gpu', '--hide-scrollbars',
      `--window-size=1200,${h}`, '--force-device-scale-factor=1', '--virtual-time-budget=4000',
      `--screenshot=${raw}`, `file://${join(site, 'design/share/og.html')}${hash}`,
    ], { stdio: 'ignore' });
    await sharp(raw).resize(1200, h).png({ palette: true, quality: h === 630 ? 80 : 60, dither: 0.6, compressionLevel: 9, effort: 10 }).toFile(join(pub, 'share', `${name}.png`));
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
console.log('Brand files written to public/.');
