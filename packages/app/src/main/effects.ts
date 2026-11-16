import { watch } from 'node:fs';
import { mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { EffectModuleSchema, setUserEffects, userEffects, type EffectModule } from '@projekt/core';

/**
 * Modules d'effets de l'utilisateur : un fichier JSON par effet dans un dossier.
 * Le dossier est surveillé : modifier un fichier recharge l'effet dans toutes les fenêtres.
 */
export class EffectLibrary {
  errors: string[] = [];
  private timer: NodeJS.Timeout | undefined;
  readonly folder: string;
  private readonly onChange: (modules: EffectModule[]) => void;

  constructor(folder: string, onChange: (modules: EffectModule[]) => void) {
    this.folder = folder;
    this.onChange = onChange;
  }

  async load(): Promise<void> {
    await mkdir(this.folder, { recursive: true });
    const files = (await readdir(this.folder)).filter((f) => f.endsWith('.json')).sort();
    const raw: unknown[] = [];
    const errors: string[] = [];
    for (const f of files) {
      try {
        raw.push(JSON.parse(await readFile(join(this.folder, f), 'utf8')));
      } catch (e) {
        errors.push(`${f} : JSON illisible (${(e as Error).message})`);
      }
    }
    const r = setUserEffects(raw);
    this.errors = [...errors, ...r.errors];
    for (const e of this.errors) console.warn(`Module d'effet ignoré : ${e}`);
    this.onChange(userEffects());
  }

  watch(): void {
    watch(this.folder, () => {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => void this.load(), 300);
    });
  }

  /** Enregistre un module après une vérification (compilation) fournie par l'appelant. */
  async save(module: unknown, check: (candidate: EffectModule[]) => Promise<string | null>): Promise<{ type: string; file: string }> {
    const m = EffectModuleSchema.parse(module);
    const candidate = [...userEffects().filter((x) => x.type !== m.type), m];
    const error = await check(candidate);
    if (error) throw new Error(`Le GLSL ne compile pas :\n${error}`);
    const file = join(this.folder, `${m.type}.json`);
    await writeFile(file, JSON.stringify(m, null, 2));
    await this.load();
    return { type: m.type, file };
  }

  async remove(type: string): Promise<boolean> {
    const file = join(this.folder, `${type}.json`);
    try {
      await rm(file);
    } catch {
      return false;
    }
    await this.load();
    return true;
  }
}
