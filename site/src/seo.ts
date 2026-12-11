/** Share image shown by social networks and messengers (files live in `public/`). */
export const SITE_URL = 'https://projekt.jibaymcs.fr';
export const SITE_NAME = 'Projekt';
export const THEME_COLOR = '#0B0B10';

/** Absolute https URL of a file of the current build (it follows `base`: /, /dev/, /vX.Y.Z/). */
export function absolute(path: string, site: URL | undefined): string {
  return new URL(path, site ?? SITE_URL).href;
}
