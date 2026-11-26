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
        // Preload des fenêtres de l'app, et celui de la fenêtre cachée de l'export du clip.
        input: {
          index: resolve(import.meta.dirname, 'src/preload/index.ts'),
          export: resolve(import.meta.dirname, 'src/preload/export.ts'),
        },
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
          export: resolve(import.meta.dirname, 'src/renderer/export/index.html'),
        },
      },
    },
  },
});
