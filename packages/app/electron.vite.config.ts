import { resolve } from 'node:path';
import { defineConfig } from 'electron-vite';

// Les paquets @projekt/* exportent leurs sources TypeScript : ils doivent être
// intégrés au bundle et non laissés en dépendances externes.
const workspace = ['@projekt/core', '@projekt/render', '@projekt/audio'];

export default defineConfig({
  main: {
    build: { externalizeDeps: { exclude: workspace } },
  },
  preload: {
    build: {
      externalizeDeps: { exclude: workspace },
      rollupOptions: {
        // Les preloads en mode sandbox doivent être en CommonJS.
        output: { format: 'cjs', entryFileNames: '[name].cjs' },
      },
    },
  },
  renderer: {
    root: 'src/renderer',
    build: {
      rollupOptions: {
        input: {
          console: resolve(import.meta.dirname, 'src/renderer/console/index.html'),
          projector: resolve(import.meta.dirname, 'src/renderer/projector/index.html'),
        },
      },
    },
  },
});
