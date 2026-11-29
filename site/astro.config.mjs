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
      logo: { src: './src/assets/logo.svg', alt: 'Projekt' },
      favicon: '/favicon.svg',
      // Recherche Pagefind : activée par défaut dans Starlight.
      pagefind: true,
      // Thème sombre par défaut tant que l'utilisateur n'a pas choisi.
      head: [
        {
          tag: 'script',
          content:
            "try{if(!localStorage.getItem('starlight-theme'))localStorage.setItem('starlight-theme','dark')}catch(e){}",
        },
      ],
      customCss: ['./src/styles/custom.css'],
      components: {
        ThemeSelect: './src/components/ThemeSelect.astro',
      },
      sidebar: [
        { label: 'Bien démarrer', items: [{ autogenerate: { directory: 'guide' } }] },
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
