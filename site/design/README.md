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
a tilted render (Deus Ex Solaris) with a magenta glow, three feature sections
(`components/home/Feature.astro`, with an optional `inset` picture and an `overlay` slot), a full-bleed
"stage" section, a gallery of six renders, footer with the logo. Components:
`components/home/SiteHeader.astro` (same links as the docs header, no public repository link),
`Feature.astro`, `LiveShader.astro`. Provenance of every picture: `src/assets/showcase/README.md`.

### Home page and theme

The home page is always dark, whatever the theme: it is a stage showcase (black stage, one magenta
light), and the earlier mix (dark hero and header, then a white page) broke that. A dedicated light home
would need its own version of every render (they are dark by nature) and a soft transition, for little
gain. So `<html data-theme="dark" data-theme-lock="dark">`: `ThemeSwitch.astro` still stores the choice
(same key `starlight-theme`) but does not change the scheme of a locked page. On the home page the
switch says so in its tooltips and to screen readers (`note` prop: "l'accueil reste sombre, ce choix
s'applique à la documentation"), and in the mobile menu its label is "Thème de la documentation".

Default theme: "System" everywhere. Nothing is written on a first visit (the old head script that
stored `dark` in the docs is gone), so the home switch and the docs switch both show System, and the
same stored value is shown when going from one to the other.

### Mobile header

Below 860 px the home header shows the logo and a menu button (hamburger icon, `aria-expanded`,
`aria-controls`); it opens a panel with the links and the theme switch, like the Starlight docs. Escape
or a link closes it. Without JS the links simply wrap under the logo. No page is wider than 390 px
(`node scripts/capture.mjs ORIGIN --overflow` checks every built page).

### Hero shader

The source is centred, right behind the title, with a larger magenta bloom and mostly magenta slivers.
Readability comes from a light global veil plus a local veil and a text shadow under the text block.
Measured on still frames at 8 shader times (1440 and 390 px, text hidden, 99th percentile of the
background luminance under the text): white title at least 6.1:1, lead text (`--soft`) at least 6.1:1,
both above AA (4.5:1). `src/assets/home/live-shader-fallback.webp` (no WebGL2 / no JS) is a still of the
new shader (1920x1080). The download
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
  System). Used by `ThemeSelect.astro` (docs header and mobile menu) and the home header. The whole home
  page stays dark in both themes (`data-theme-lock`, see "Home page and theme").
- `public/`: `favicon.svg`, `favicon.ico` (16 to 256), `apple-touch-icon.png`, `icon-192.png`,
  `icon-512.png`, `site.webmanifest`, `share/og-1200x630.png` and `og-1200x1200.png`. Regenerate with
  `node scripts/render-brand.mjs` (source of the share image: `design/share/og.html`).
- `src/components/SeoMeta.astro` (+ `Head.astro` for the docs): canonical, Open Graph, Twitter, theme-color.
  URLs are absolute (`site` = https://projekt.jibaymcs.fr, plus `base`).
- `npm run check` (`scripts/check-meta.mjs`): run it after `sh scripts/build-versions.sh`; CI runs it
  before building the image.
- Final captures: `design/captures/final/`.

## Captures v1 (home and mobile finish)

`design/captures/v1/`: `avant-*` before this pass, `apres-*` after. For each: `accueil-{bureau,mobile}-{dark,light}`
(first screen), `accueil-complet-{bureau,mobile}-{dark,light}` (whole home page down to the footer;
desktop at half scale), `doc-{bureau,mobile}-{dark,light}` (guide page), `accueil-menu-mobile-*` and
`doc-menu-mobile-*` (mobile menus open). Taken with `node scripts/capture.mjs ORIGIN design/captures/v1 apres-`
against `npm run preview -- --port <free port>` (never 47810/47811); the script also prints the switch
state on a first visit (home and docs). The PNG files are then converted to WebP (quality 90) to keep the
folder light (about 1.6 MB).
