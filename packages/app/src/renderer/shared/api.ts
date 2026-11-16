import type { ProjektApi } from '../../preload/index.ts';

declare global {
  interface Window {
    projekt: ProjektApi;
  }
}

export const api = window.projekt;
