import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// `PROJEKT_DOC_BASE` est posée par scripts/build-versions.sh ("/dev/", "/v0.4.0/", "/").
const base = process.env.PROJEKT_DOC_BASE || '/';

/** Sidebar group with its French label and its English one. */
const group = (label, en, items) => ({ label, translations: { en }, items });

export default defineConfig({
  site: 'https://projekt.jibaymcs.fr',
  base,
  trailingSlash: 'always',
  integrations: [
    starlight({
      title: 'Projekt',
      description: 'Documentation de Projekt, le graphe de nœuds visuel pour le live avec Ableton.',
      // French stays at the root (its URLs never change), English lives under /en/. A page
      // without a file in src/content/docs/en/ shows the French one with a notice.
      defaultLocale: 'root',
      locales: {
        root: { label: 'Français', lang: 'fr' },
        en: { label: 'English', lang: 'en' },
      },
      logo: {
        light: './src/assets/brand/projekt-light.svg',
        dark: './src/assets/brand/projekt-dark.svg',
        alt: 'Projekt',
        replacesTitle: true,
      },
      favicon: '/favicon.svg',
      // Recherche Pagefind : activée par défaut dans Starlight.
      pagefind: true,
      // Default theme: "System" everywhere (key absent or '' in `starlight-theme`), the same as
      // the home page switch. No head script forces a value on a first visit any more.
      customCss: [
        './src/styles/tokens.css',
        './src/styles/fonts.css',
        './src/styles/starlight-map.css',
        './src/styles/theme.css',
      ],
      // Code blocks: dark and light themes, colours driven by the Starlight variables.
      expressiveCode: {
        themes: ['vitesse-dark', 'vitesse-light'],
        styleOverrides: {
          borderRadius: '0.625rem',
          codeFontFamily: "'JetBrains Mono Variable', ui-monospace, Menlo, Consolas, monospace",
          codeFontSize: '0.86rem',
        },
      },
      components: {
        ThemeSelect: './src/components/ThemeSelect.astro',
        SocialIcons: './src/components/SocialIcons.astro',
        Footer: './src/components/Footer.astro',
        Head: './src/components/Head.astro',
      },
      sidebar: [
        group('Bien démarrer', 'Get started', [{ autogenerate: { directory: 'guide' } }]),
        // These pages are `sidebar.hidden` so that the group above does not list them twice.
        // Their labels are the page titles, translated with the pages.
        group('Spectacle, pilotage et 3D', 'Shows, control and 3D', [
          'guide/presets-et-cues',
          'guide/jouer-en-live',
          'guide/lumieres-dmx',
          'guide/manettes-et-reseau',
          'guide/ombres-environnement-projections-3d',
          'guide/capture-ecran',
          'guide/script',
          'guide/replicator',
          'guide/expressions',
          'guide/simulations',
          'guide/particules-3d',
          'guide/camera-de-profondeur',
          'guide/profondeur-ia',
          'guide/calibrage-camera',
          'guide/calage-3d',
        ]),
        group('Musique', 'Music', [{ autogenerate: { directory: 'musique' } }]),
        group('Claude et MCP', 'Claude and MCP', [{ autogenerate: { directory: 'ia' } }]),
        group('Référence des nœuds', 'Node reference', [{ autogenerate: { directory: 'reference' } }]),
        group('Contribuer', 'Contribute', [{ autogenerate: { directory: 'developpeurs' } }]),
        { label: 'Téléchargements', translations: { en: 'Downloads' }, slug: 'telechargements' },
        { label: 'Nouveautés', translations: { en: "What's new" }, slug: 'nouveautes' },
      ],
    }),
  ],
});
