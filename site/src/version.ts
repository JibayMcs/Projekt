import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

/** Version affichée : `PROJEKT_DOC_VERSION`, sinon version du workspace Cargo + "-dev". */
export function docVersion(): string {
  if (process.env.PROJEKT_DOC_VERSION) return process.env.PROJEKT_DOC_VERSION;
  try {
    const cargo = readFileSync(resolve(process.cwd(), '../Cargo.toml'), 'utf8');
    const section = cargo.split(/^\[workspace\.package\]/m)[1]?.split(/^\[/m)[0] ?? '';
    const m = section.match(/^version\s*=\s*"([^"]+)"/m);
    if (m) return `${m[1]}-dev`;
  } catch {
    // Cargo.toml absent : on retombe sur "dev".
  }
  return 'dev';
}
