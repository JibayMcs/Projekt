# Design system of the Projekt doc site

Direction: "stage / VJ", a deep black page, one luminous magenta accent, strong geometric
headings, discreet pixel squares borrowed from the logo. Not published (outside `src/` and `public/`).

## Official palette

| Color | Hex | Usage |
|---|---|---|
| Magenta SIGNAL | #E64DB3 | main identity (accent in dark mode) |
| Graphite black | #0B0B10 | background |
| White | #FFFFFF | audio signal and typography |
| Deep magenta | #AF2384 | variant on light backgrounds (accent in light mode) |

Everything else (three background levels, soft and muted text, the cool secondary `--cool`, the
aside colours and port badge colours) is derived from these four and stays discreet: magenta is
the only strong colour.

## Files

- `src/styles/tokens.css`: the four official variables (`--signal-magenta`, `--graphite`,
  `--white`, `--deep-magenta`), then derived tokens per scheme (`--bg-0..3`, `--text`, `--soft`,
  `--muted`, `--cool`, `--line`), type scale, spacing, radii, shadows and magenta glows. The
  accent is the single variable `--accent` (dark: signal magenta, light: deep magenta).
- `src/styles/fonts.css`: self-hosted variable fonts, `font-display: swap`, latin + latin-ext.
- `src/styles/starlight-map.css`: maps the tokens onto the `--sl-*` properties of Starlight.
- `src/styles/theme.css`: component level restyle (header, sidebar, table of contents, headings,
  steps, asides, tabs, cards, buttons, tables, port badges, code frames, footer, search).
- `src/components/Footer.astro`: footer with the pixel motif, plus the script that turns port
  type cells (Texture, Canaux, Géométrie, Valeur) into badges.
- `src/fonts/`: woff2 files and their licences (SIL OFL 1.1).
- `astro.config.mjs`: logo (dark and light variants), CSS order, Expressive Code themes.

## Fonts

| Role | Font |
|---|---|
| Titles | Space Grotesk (geometric grotesque, matches the "Projekt" wordmark) |
| Text | Inter |
| Code | JetBrains Mono |

## Accessibility

Text and accent contrasts are AA in both schemes (accent on graphite about 6.4:1, deep magenta on
white about 6.6:1). Focus is always visible (2px accent outline). Transitions only run under
`prefers-reduced-motion: no-preference`; with `reduce`, animations and transitions are cut.

## Captures

`design/captures/s1/` holds 16 screenshots (4 pages x desktop 1440 px / mobile 390 px x dark /
light): guide page, external sound card, node reference (Texture), MCP tools list. Taken with
`google-chrome --headless=new --screenshot` against a local `npm run preview`.

## Home page (custom, `src/pages/index.astro`)

Outside the Starlight template (it replaces `content/docs/index.mdx`): live shader hero, big logo,
tilted editor capture with a magenta glow, four feature sections (`components/home/Feature.astro`),
gallery of renders, footer with the logo. Components: `components/home/SiteHeader.astro` (same links
as the docs header, no public repository link), `Feature.astro`, `LiveShader.astro`. The download
button reads version and platforms from `public/mises-a-jour/latest.json` (like the Downloads page);
without that file it points to the Downloads page. A small inline script picks the visitor's platform.

Captures in `design/captures/s5/`: `accueil-bureau.png` (1440 px, full page), `accueil-bureau-haut.png`
(1440x900, first screen), `accueil-mobile.png` (390 px, full page). Chrome headless against
`astro preview` on port 4391 (taken with a sample `latest.json`, not committed).

Lighthouse (desktop preset, headless Chrome without GPU, `npx lighthouse`):

| Page | Performance | Accessibility |
|---|---|---|
| Home, live shader running (software WebGL, heavy on CPU) | 0.69 | 1.00 |
| Home with `?shader-still` (still render) | 0.99 | 1.00 |

The performance gap comes from the shader running on a CPU-emulated WebGL in headless Chrome
(total blocking time 6 s); on a real GPU the shader does not block the main thread.

## Identity finish (theme switch, icons, sharing)

- `src/components/ThemeSwitch.astro`: Light / Dark / System radio group (arrow keys, sliding magenta
  pill, `prefers-reduced-motion` respected). Same storage as Starlight (`starlight-theme`, `''` is
  System). Used by `ThemeSelect.astro` (docs header and mobile menu) and the home header. The home hero
  and its header stay dark in both themes (`.theme-dark-scope`).
- `public/`: `favicon.svg`, `favicon.ico` (16 to 256), `apple-touch-icon.png`, `icon-192.png`,
  `icon-512.png`, `site.webmanifest`, `share/og-1200x630.png` and `og-1200x1200.png`. Regenerate with
  `node scripts/render-brand.mjs` (source of the share image: `design/share/og.html`).
- `src/components/SeoMeta.astro` (+ `Head.astro` for the docs): canonical, Open Graph, Twitter, theme-color.
  URLs are absolute (`site` = https://projekt.jibaymcs.fr, plus `base`).
- `npm run check` (`scripts/check-meta.mjs`): run it after `sh scripts/build-versions.sh`; CI runs it
  before building the image.
- Final captures: `design/captures/final/` (`node scripts/capture.mjs ORIGIN OUTDIR`).
