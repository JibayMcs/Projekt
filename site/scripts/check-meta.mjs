// Checks the sharing tags of every built page (site/dist, all versions, French and English).
// No network access. Fails when a page lacks a tag, a URL is not absolute https, the share image
// is missing or heavier than 300 KB (WhatsApp), a title/description is empty or shared by two
// pages of the same language, <html lang> is wrong, or an hreflang alternate is missing.
// Usage: node scripts/check-meta.mjs [dist]
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';

const dist = resolve(process.argv[2] ?? join(import.meta.dirname, '..', 'dist'));
const SITE = 'https://projekt.jibaymcs.fr';
const MAX_IMAGE = 300 * 1024;
const errors = [];

function* htmlFiles(dir) {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) yield* htmlFiles(p);
    else if (e.name.endsWith('.html')) yield p;
  }
}

const decode = (s) =>
  s.replace(/&quot;/g, '"').replace(/&#39;|&#x27;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');

/** Attributes of a start tag as an object. */
function attrs(tag) {
  const out = {};
  for (const m of tag.matchAll(/([a-zA-Z:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g)) out[m[1].toLowerCase()] = decode(m[2] ?? m[3]);
  return out;
}

function parse(html) {
  const head = html.match(/<head[\s>][\s\S]*?<\/head>/i)?.[0] ?? '';
  const meta = {}; // key -> values
  const links = [];
  for (const m of head.matchAll(/<meta\b(?:[^>"']|"[^"]*"|'[^']*')*>/gi)) {
    const a = attrs(m[0]);
    const key = a.property ?? a.name;
    if (key !== undefined) (meta[key] ??= []).push(a.content ?? '');
  }
  for (const m of head.matchAll(/<link\b(?:[^>"']|"[^"]*"|'[^']*')*>/gi)) links.push(attrs(m[0]));
  const title = decode(head.match(/<title[^>]*>([\s\S]*?)<\/title>/i)?.[1] ?? '').trim();
  return { meta, links, title };
}

const isHttps = (u) => /^https:\/\/[^\s/]+\/?\S*$/.test(u);
// A build is the root, dev/ or vX.Y.Z/ ; inside it, French is at the top and English under en/.
const BUILD = /^(?:(dev|v\d+\.\d+\.\d+)\/)?(en\/)?/;
const langOf = (rel) => (BUILD.exec(rel)[2] ? 'en' : 'fr');
const OG_LOCALE = { fr: 'fr_FR', en: 'en_US' };
// Pages of a build keep the build's own path, so the URL must be SITE + path of the file.
const REQUIRED = [
  'description', 'theme-color', 'og:type', 'og:site_name', 'og:locale', 'og:title', 'og:description', 'og:url',
  'og:image', 'og:image:secure_url', 'og:image:type', 'og:image:width', 'og:image:height', 'og:image:alt',
  'twitter:card', 'twitter:title', 'twitter:description', 'twitter:image', 'twitter:image:alt',
];

const titles = new Map();
const descriptions = new Map();
let pages = 0;
const checkedImages = new Set();

if (!existsSync(dist)) {
  console.error(`check-meta: ${dist} does not exist, build the site first.`);
  process.exit(1);
}

for (const file of htmlFiles(dist)) {
  const rel = relative(dist, file).split('\\').join('/');
  if (/(^|\/)404\.html$/.test(rel) || /(^|\/)404\/index\.html$/.test(rel)) continue;
  const html = readFileSync(file, 'utf8');
  // Redirect stubs (meta refresh) are not pages.
  if (/<meta[^>]+http-equiv=["']refresh["']/i.test(html)) continue;
  pages++;
  const { meta, links, title } = parse(html);
  const err = (m) => errors.push(`${rel}: ${m}`);
  const first = (k) => meta[k]?.[0];
  const lang = langOf(rel);
  const htmlLang = html.match(/<html\b[^>]*?\slang=["']([^"']*)["']/i)?.[1];
  if (htmlLang !== lang) err(`<html lang> is ${htmlLang}, expected ${lang}`);

  if (!title) err('empty or missing <title>');
  for (const k of REQUIRED) {
    if (!meta[k] || meta[k].every((v) => v.trim() === '')) err(`missing <meta> ${k}`);
  }
  const description = first('description')?.trim();
  if (!description) err('empty description');

  const canonical = links.find((l) => l.rel === 'canonical')?.href;
  if (!canonical) err('missing <link rel="canonical">');
  else if (!isHttps(canonical)) err(`canonical is not an absolute https URL: ${canonical}`);
  else {
    const expected = SITE + '/' + rel.replace(/index\.html$/, '');
    if (canonical !== expected) err(`canonical ${canonical} does not match the page URL ${expected}`);
    if (first('og:url') !== canonical) err(`og:url (${first('og:url')}) differs from the canonical URL`);
  }

  // hreflang: one alternate per language, pointing to a page of the same build.
  const alternates = Object.fromEntries(
    links.filter((l) => l.rel === 'alternate' && l.hreflang).map((l) => [l.hreflang, l.href]),
  );
  for (const k of ['fr', 'en', 'x-default']) {
    const href = alternates[k];
    if (!href) err(`missing hreflang ${k}`);
    else if (!href.startsWith(SITE + '/')) err(`hreflang ${k} is not an absolute URL of the site: ${href}`);
    else if (!existsSync(join(dist, decodeURI(href.slice(SITE.length + 1)), 'index.html'))) err(`hreflang ${k} has no page: ${href}`);
  }
  if (canonical && alternates[lang] !== canonical) err(`hreflang ${lang} differs from the canonical URL`);

  // The home page of a build, in either language.
  const wantType = rel.replace(BUILD, '') === 'index.html' ? 'website' : 'article';
  if (first('og:type') && first('og:type') !== wantType) err(`og:type is ${first('og:type')}, expected ${wantType}`);
  if (first('og:site_name') && first('og:site_name') !== 'Projekt') err('og:site_name must be "Projekt"');
  if (first('og:locale') && first('og:locale') !== OG_LOCALE[lang]) err(`og:locale must be ${OG_LOCALE[lang]}`);
  if (first('twitter:card') && first('twitter:card') !== 'summary_large_image') err('twitter:card must be summary_large_image');
  if (first('theme-color') && first('theme-color').toLowerCase() !== '#0b0b10') err('theme-color must be #0B0B10');
  if (first('og:title') && first('og:title').trim() === '') err('empty og:title');

  for (const k of ['og:url', 'og:image', 'og:image:secure_url', 'twitter:image']) {
    for (const v of meta[k] ?? []) if (!isHttps(v)) err(`${k} is not an absolute https URL: ${v}`);
  }

  // Every declared image must exist in dist and stay under the WhatsApp limit.
  const declared = new Set([...(meta['og:image'] ?? []), ...(meta['og:image:secure_url'] ?? []), ...(meta['twitter:image'] ?? [])]);
  for (const url of declared) {
    if (!url.startsWith(SITE + '/')) continue;
    const path = url.slice(SITE.length + 1);
    const local = join(dist, path);
    if (!existsSync(local) || !statSync(local).isFile()) err(`image not found in dist: ${url}`);
    else if (statSync(local).size > MAX_IMAGE) err(`image over 300 KB (${statSync(local).size} bytes): ${url}`);
    else checkedImages.add(path);
  }
  for (const [k, v] of [['og:image', 'og:image:secure_url']]) {
    if ((meta[k] ?? []).join() !== (meta[v] ?? []).join()) err(`${k} and ${v} differ`);
  }

  for (const [map, value, what] of [[titles, title, 'title'], [descriptions, description, 'description']]) {
    if (!value) continue;
    const list = map.get(value) ?? [];
    list.push(rel);
    map.set(value, list);
  }
}

// Duplicates are checked inside one language of one build (a version folder), not across versions
// or languages: an untranslated English page repeats the French title and description.
function group(rel) {
  const [, build = '/'] = BUILD.exec(rel);
  return `${build} (${langOf(rel)})`;
}
for (const [what, map] of [['title', titles], ['description', descriptions]]) {
  for (const [value, list] of map) {
    const byBuild = new Map();
    for (const rel of list) byBuild.set(group(rel), [...(byBuild.get(group(rel)) ?? []), rel]);
    for (const [build, rels] of byBuild) {
      if (rels.length > 1) errors.push(`duplicate ${what} "${value}" in ${build}: ${rels.slice(0, 4).join(', ')}${rels.length > 4 ? '...' : ''}`);
    }
  }
}

if (pages === 0) errors.push('no HTML page found in dist');

if (errors.length) {
  console.error(`check-meta: ${errors.length} problem(s)`);
  for (const e of errors.slice(0, 80)) console.error(`  - ${e}`);
  if (errors.length > 80) console.error(`  ... and ${errors.length - 80} more`);
  process.exit(1);
}
console.log(`check-meta: ${pages} pages OK, ${checkedImages.size} share image(s) under 300 KB.`);
