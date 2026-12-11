import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// `PROJEKT_DOC_BASE` est posée par scripts/build-versions.sh ("/dev/", "/v0.4.0/", "/").
const base = process.env.PROJEKT_DOC_BASE || '/';

export default defineConfig({
  site: 'https://projekt.jibaymcs.fr',
  base,
  trailingSlash: 'always',
  integrations: [
    starlight({
      title: 'Projekt',
      description: 'Documentation de Projekt, le graphe de nœuds visuel pour le live avec Ableton.',
      defaultLocale: 'root',
      locales: { root: { label: 'Français', lang: 'fr' } },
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
        { label: 'Bien démarrer', items: [{ autogenerate: { directory: 'guide' } }] },
        // These pages are `sidebar.hidden` so that the group above does not list them twice.
        {
          label: 'Spectacle, pilotage et 3D',
          items: [
            'guide/presets-et-cues',
            'guide/lumieres-dmx',
            'guide/manettes-et-reseau',
            'guide/ombres-environnement-projections-3d',
            'guide/capture-ecran',
            'guide/script',
            'guide/replicator',
          ],
        },
        { label: 'Musique', items: [{ autogenerate: { directory: 'musique' } }] },
        { label: 'Claude et MCP', items: [{ autogenerate: { directory: 'ia' } }] },
        { label: 'Référence des nœuds', items: [{ autogenerate: { directory: 'reference' } }] },
        { label: 'Contribuer', items: [{ autogenerate: { directory: 'developpeurs' } }] },
        { label: 'Téléchargements', slug: 'telechargements' },
        { label: 'Nouveautés', slug: 'nouveautes' },
      ],
    }),
  ],
});
