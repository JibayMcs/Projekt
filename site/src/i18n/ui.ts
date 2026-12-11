/*
 * Strings of the home-made components, in the two languages of the site.
 * French lives at the root, English under `en/` (see site/README.md, "Deux langues").
 * The docs pages themselves are translated in `src/content/docs/en/`, and Starlight brings its
 * own interface strings. The home page text is in `home.ts`, the node reference in `reference.ts`.
 */
export type Lang = 'fr' | 'en';

/** Language of a page, read from its path (works for docs pages and custom pages alike). */
export function langOf(url: URL): Lang {
  const base = import.meta.env.BASE_URL.replace(/\/$/, '');
  const path = url.pathname.startsWith(base) ? url.pathname.slice(base.length) : url.pathname;
  return /^\/en(\/|$)/.test(path) ? 'en' : 'fr';
}

/** Root of a language inside the current build: `/`, `/en/`, `/dev/en/`... */
export function langRoot(lang: Lang): string {
  const base = import.meta.env.BASE_URL.replace(/\/?$/, '/');
  return lang === 'en' ? `${base}en/` : base;
}

/** Path of the same page in another language. */
export function pathIn(url: URL, lang: Lang): string {
  const rest = url.pathname.slice(langRoot(langOf(url)).length);
  return langRoot(lang) + rest;
}

const fr = {
  ogLocale: 'fr_FR',
  numberLocale: 'fr-FR',
  thousands: ' k',
  shareAlt: 'Projekt : des visuels temps réel, pilotés par la musique. Logo et rendu d’un graphe de nœuds sur fond noir.',
  footerTagline: 'Documentation du logiciel de visuels temps réel en nœuds.',
  version: {
    label: 'Version de la documentation',
    latest: 'dernière',
  },
  theme: {
    label: 'Thème de l’interface',
    light: ['Clair', 'Thème clair'],
    dark: ['Sombre', 'Thème sombre'],
    auto: ['Système', 'Thème du système'],
    /** Joins an option title and the note of the switch. */
    separator: ' : ',
  },
  github: {
    title: 'Code source sur GitHub',
    /** `{n}` is replaced by the star count. */
    withStars: 'Code source sur GitHub, {n} étoiles',
  },
  header: {
    home: 'Projekt, accueil',
    menu: 'Menu',
    nav: 'Navigation principale',
    themeLabel: 'Thème de la documentation',
    themeNote: 'l’accueil reste sombre, ce choix s’applique à la documentation',
    links: [
      ['Bien démarrer', 'guide/'],
      ['Musique', 'musique/'],
      ['Claude et MCP', 'ia/'],
      ['Référence', 'reference/'],
      ['Nouveautés', 'nouveautes/'],
      ['Téléchargements', 'telechargements/'],
    ],
    /** Link to the other language, written in that language. */
    otherLanguage: { lang: 'en' as Lang, label: 'English' },
  },
};

const en: typeof fr = {
  ogLocale: 'en_US',
  numberLocale: 'en-US',
  thousands: 'k',
  shareAlt: 'Projekt: real-time visuals, driven by music. Logo and render of a node graph on a black background.',
  footerTagline: 'Documentation for the node-based real-time visuals software.',
  version: {
    label: 'Documentation version',
    latest: 'latest',
  },
  theme: {
    label: 'Interface theme',
    light: ['Light', 'Light theme'],
    dark: ['Dark', 'Dark theme'],
    auto: ['System', 'System theme'],
    separator: ': ',
  },
  github: {
    title: 'Source code on GitHub',
    withStars: 'Source code on GitHub, {n} stars',
  },
  header: {
    home: 'Projekt, home',
    menu: 'Menu',
    nav: 'Main navigation',
    themeLabel: 'Documentation theme',
    themeNote: 'the home page stays dark, this choice applies to the documentation',
    links: [
      ['Get started', 'guide/'],
      ['Music', 'musique/'],
      ['Claude and MCP', 'ia/'],
      ['Reference', 'reference/'],
      ["What's new", 'nouveautes/'],
      ['Downloads', 'telechargements/'],
    ],
    otherLanguage: { lang: 'fr', label: 'Français' },
  },
};

export const ui: Record<Lang, typeof fr> = { fr, en };
