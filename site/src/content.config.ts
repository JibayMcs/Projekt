import { existsSync, readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { defineCollection } from 'astro:content';
import type { LoaderContext } from 'astro/loaders';
import { docsLoader } from '@astrojs/starlight/loaders';
import { docsSchema } from '@astrojs/starlight/schema';
import { referenceText } from './i18n/reference';
import type { Lang } from './i18n/ui';

/*
 * Référence des nœuds : les pages `reference/*` ne sont pas écrites à la main. Elles sont
 * produites au build à partir de `src/data/catalogue.json`, que `site/scripts/catalogue.sh`
 * extrait du binaire projekt (`projekt --catalog-json`). Le loader ajoute à la collection
 * `docs` une entrée par catégorie et une pour l'index ; la barre latérale autogénérée les
 * prend comme les autres pages du dossier `reference/`.
 *
 * En anglais, les pages `en/reference/*` viennent de `src/data/catalogue.en.json`. Sans ce
 * fichier, elles ne sont pas produites et Starlight affiche les françaises sous `/en/`.
 * Les textes générés sont dans `src/i18n/reference.ts`.
 */

interface Port {
  name: string;
  type: string;
  optional: boolean;
}

interface Parametre {
  id: string;
  label: string;
  type: string;
  default: Record<string, unknown>;
  min: number | null;
  max: number | null;
  unit: string | null;
  choices?: string[];
}

interface Noeud {
  id: string;
  label: string;
  category: string;
  description: string;
  inputs: Port[];
  outputs: Port[];
  params: Parametre[];
  channels?: string[];
  structural?: boolean;
}

/*
 * Les tags anciens (ex. v0.3.1) écrivent le catalogue avec des clés françaises
 * (`types_de_noeuds`, `libelle`, `entrees`...). Le site construit par build-versions.sh lit
 * leur contenu avec ce schéma : on accepte les deux formes et on ramène tout à la forme actuelle.
 */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Brut = Record<string, any>;

const lirePort = (p: Brut): Port => ({
  name: p.name ?? p.nom,
  type: p.type,
  optional: p.optional ?? p.optionnel ?? false,
});

const lireParametre = (p: Brut): Parametre => ({
  id: p.id,
  label: p.label ?? p.libelle,
  type: p.type,
  default: p.default ?? p.defaut ?? {},
  min: p.min ?? null,
  max: p.max ?? null,
  unit: p.unit ?? p.unite ?? null,
  choices: p.choices ?? p.choix,
});

const lireNoeud = (n: Brut): Noeud => ({
  id: n.id,
  label: n.label ?? n.libelle,
  category: n.category ?? n.categorie,
  description: n.description,
  inputs: (n.inputs ?? n.entrees ?? []).map(lirePort),
  outputs: (n.outputs ?? n.sorties ?? []).map(lirePort),
  params: (n.params ?? n.parametres ?? []).map(lireParametre),
  channels: n.channels ?? n.canaux,
  structural: n.structural ?? n.structurel,
});

type Catalogue = { projekt: string; node_types: Noeud[] };

/** Catalogue d'un fichier de `data/`, ou `null` s'il n'existe pas. */
function chargerCatalogue(fichier: string): Catalogue | null {
  // Depuis la racine du site : ce module est déplacé par Vite avant d'être exécuté.
  const url = new URL(`./data/${fichier}`, import.meta.url);
  if (!existsSync(url)) return null;
  return lireCatalogue(JSON.parse(readFileSync(url, 'utf8')) as Brut);
}

function lireCatalogue(brut: Brut): Catalogue {
  const liste: Brut[] = brut.node_types ?? brut.types_de_noeuds ?? [];
  return { projekt: String(brut.projekt ?? ''), node_types: liste.map(lireNoeud) };
}

const normaliser = (s: string): string => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();

/** Nom de fichier et d'URL d'une catégorie : `Géométrie` devient `geometrie`. */
const slugCategorie = (categorie: string): string => normaliser(categorie).replace(/[^a-z0-9]+/g, '-');

/** Texte d'une cellule de tableau : les barres verticales sont échappées, les retours retirés. */
const cellule = (texte: string): string => texte.replace(/\|/g, '\\|').replace(/\r?\n/g, ' ');

const SCRIPT_RECHERCHE = [
  '<script>',
  '(() => {',
  '  const champ = document.getElementById("recherche-noeuds");',
  '  if (!champ) return;',
  '  const items = Array.from(document.querySelectorAll("#liste-noeuds li"));',
  '  const norm = (s) => s.normalize("NFD").replace(/[\\u0300-\\u036f]/g, "").toLowerCase();',
  '  champ.addEventListener("input", () => {',
  '    const q = norm(champ.value.trim());',
  '    for (const li of items) li.hidden = q !== "" && !norm(li.dataset.cherche || "").includes(q);',
  '  });',
  '})();',
  '</script>',
].join('\n');

/**
 * Pages d'une langue. `cleCategorie` rend la catégorie française d'un nœud (le catalogue
 * anglais traduit les noms de catégorie) : les deux langues ont ainsi les mêmes adresses.
 */
function reference(lang: Lang, version: string, cleCategorie: (n: Noeud) => string) {
  const t = referenceText[lang];
  const titreCategorie = (cle: string): string => t.categories[cle]?.title ?? cle;
  const oui = (b: boolean): string => (b ? t.yes : t.no);
  const entete = (colonnes: string[]): string[] => [
    `| ${colonnes.join(' | ')} |`,
    `| ${colonnes.map(() => '---').join(' | ')} |`,
  ];

  function valeurParDefaut(p: Parametre): string {
    const [genre, valeur] = Object.entries(p.default)[0] ?? ['', ''];
    if (genre === 'Bool') return oui(Boolean(valeur));
    if (genre === 'Text') return valeur === '' ? t.empty : `\`${String(valeur)}\``;
    if (Array.isArray(valeur)) return `(${valeur.map((x) => t.number(Number(x))).join(', ')})`;
    if (typeof valeur === 'number') {
      const libelle = p.choices?.[valeur];
      return libelle ?? t.number(valeur);
    }
    return String(valeur);
  }

  function bornes(p: Parametre): string {
    if (p.min !== null && p.max !== null) return t.between(t.number(p.min), t.number(p.max));
    if (p.min !== null) return t.atLeast(t.number(p.min));
    if (p.max !== null) return t.atMost(t.number(p.max));
    return '-';
  }

  function tableauPorts(noeud: Noeud): string {
    const ligne = (sens: string) => (p: Port) =>
      `| ${sens} | \`${cellule(p.name)}\` | ${t.portTypes[p.type] ?? p.type} | ${oui(!p.optional)} |`;
    const lignes = [...noeud.inputs.map(ligne(t.input)), ...noeud.outputs.map(ligne(t.output))];
    if (lignes.length === 0) return t.noPorts;
    return [...entete(t.portHeaders), ...lignes].join('\n');
  }

  function tableauParametres(noeud: Noeud): string {
    if (noeud.params.length === 0) return t.noParams;
    const lignes = noeud.params.map((p) => {
      const choix = p.choices?.length ? p.choices.map((c, i) => `${i} = ${c}`).join(t.choiceSeparator) : '-';
      return `| ${cellule(p.label)} | \`${p.id}\` | ${t.paramTypes[p.type] ?? p.type} | ${cellule(valeurParDefaut(p))} | ${bornes(p)} | ${p.unit ? cellule(p.unit) : '-'} | ${cellule(choix)} |`;
    });
    return [...entete(t.paramHeaders), ...lignes].join('\n');
  }

  /** Section des canaux publiés, ou `''` si le nœud n'en publie pas (rien à afficher). */
  function sectionCanaux(noeud: Noeud): string {
    if (noeud.channels?.length) {
      return [`### ${t.channelsTitle}`, '', ...noeud.channels.map((c) => `- \`${c}\``)].join('\n');
    }
    if (cleCategorie(noeud) === 'Canaux') {
      return [`### ${t.channelsTitle}`, '', t.dynamicChannels].join('\n');
    }
    return '';
  }

  /** Section Markdown d'un nœud : une ancre (pour les liens de l'index), puis ports, paramètres et canaux. */
  function sectionNoeud(noeud: Noeud): string {
    const note = noeud.structural ? ` ${t.structuralNote}` : '';
    const canaux = sectionCanaux(noeud);
    return [
      `<a id="${noeud.id}"></a>`,
      '',
      `## ${noeud.label}`,
      '',
      `${noeud.description}${note}`,
      '',
      t.identifier(noeud.id),
      '',
      `### ${t.portsTitle}`,
      '',
      tableauPorts(noeud),
      '',
      `### ${t.paramsTitle}`,
      '',
      tableauParametres(noeud),
      ...(canaux ? ['', canaux] : []),
    ].join('\n');
  }

  function pageCategorie(cle: string, noeuds: Noeud[]): string {
    return [
      t.categories[cle]?.summary ?? '',
      '',
      t.categoryIntro(noeuds.length),
      '',
      noeuds.map(sectionNoeud).join('\n\n'),
      '',
    ].join('\n');
  }

  function pageIndex(noeuds: Noeud[]): string {
    const categories = [...new Set(noeuds.map(cleCategorie))].sort((a, b) =>
      titreCategorie(a).localeCompare(titreCategorie(b), t.sortLocale),
    );
    const liensCategories = categories.map((c) => {
      const nombreNoeuds = noeuds.filter((n) => cleCategorie(n) === c).length;
      return t.categoryLink(titreCategorie(c), `${slugCategorie(c)}/`, t.nodeCount(nombreNoeuds));
    });
    const items = [...noeuds]
      .sort((a, b) => a.label.localeCompare(b.label, t.sortLocale))
      .map((n) => {
        const cherche = normaliser(`${n.label} ${n.id}`).replace(/"/g, '&quot;');
        const cle = cleCategorie(n);
        return `<li data-cherche="${cherche}"><a href="${slugCategorie(cle)}/#${n.id}">${n.label}</a> <code>${n.id}</code>, ${titreCategorie(cle)}</li>`;
      });
    return [
      t.indexIntro(noeuds.length, version),
      '',
      `## ${t.searchTitle}`,
      '',
      `<input type="search" id="recherche-noeuds" placeholder="${t.searchPlaceholder.replace(/"/g, '&quot;')}" aria-label="${t.searchLabel}" />`,
      '',
      t.searchHelp,
      '',
      `## ${t.categoriesTitle}`,
      '',
      liensCategories.join('\n'),
      '',
      `## ${t.allNodesTitle}`,
      '',
      `<ul id="liste-noeuds">`,
      ...items,
      '</ul>',
      '',
      SCRIPT_RECHERCHE,
      '',
    ].join('\n');
  }

  return { t, titreCategorie, pageCategorie, pageIndex };
}

/** Ajoute à la collection `docs` les pages de la référence, rendues avec le Markdown du site. */
async function chargerReference(ctx: LoaderContext): Promise<void> {
  const francais = chargerCatalogue('catalogue.json');
  const anglais = chargerCatalogue('catalogue.en.json');
  const categorieFr = new Map(francais?.node_types.map((n) => [n.id, n.category]));
  // Nœud absent du catalogue français : on retrouve la catégorie par son nom anglais.
  const parNomAnglais = new Map(
    Object.entries(referenceText.en.categories).map(([cle, c]) => [c.title, cle]),
  );
  const cleCategorie = (n: Noeud): string =>
    categorieFr.get(n.id) ?? parNomAnglais.get(n.category) ?? n.category;

  if (francais) await ecrireReference(ctx, 'fr', francais, (n) => n.category);
  if (anglais) await ecrireReference(ctx, 'en', anglais, cleCategorie);
}

async function ecrireReference(
  ctx: LoaderContext,
  lang: Lang,
  catalogue: Catalogue,
  cleCategorie: (n: Noeud) => string,
): Promise<void> {
  const noeuds = catalogue.node_types;
  // Version sans catalogue (tag ancien) : pas de référence, donc pas de page.
  if (noeuds.length === 0) return;
  const { t, titreCategorie, pageCategorie, pageIndex } = reference(lang, catalogue.projekt, cleCategorie);
  const prefixe = lang === 'en' ? 'en/' : '';
  const ecrire = async (page: string, titre: string, description: string, markdown: string) => {
    const id = prefixe + page;
    const rendu = await ctx.renderMarkdown(markdown);
    ctx.store.set({
      id,
      // Chemin virtuel (la page n'existe pas en fichier) : il place la page dans son dossier
      // pour la barre latérale autogénérée.
      filePath: `src/content/docs/${page === 'reference' ? `${id}/index` : id}.md`,
      data: await ctx.parseData({ id, data: { title: titre, description } }),
      digest: createHash('sha256').update(markdown).digest('hex'),
      rendered: rendu,
    });
  };

  await ecrire(
    'reference',
    t.indexTitle,
    t.indexDescription(noeuds.length, catalogue.projekt),
    pageIndex(noeuds),
  );

  const categories = [...new Set(noeuds.map(cleCategorie))];
  for (const categorie of categories) {
    const du = noeuds.filter((n) => cleCategorie(n) === categorie);
    await ecrire(
      `reference/${slugCategorie(categorie)}`,
      titreCategorie(categorie),
      t.categoryDescription(du.length, titreCategorie(categorie)),
      pageCategorie(categorie, du),
    );
  }
}

const documentation = defineCollection({
  loader: {
    name: 'projekt-docs',
    load: async (ctx) => {
      await docsLoader().load(ctx);
      await chargerReference(ctx);
    },
  },
  schema: docsSchema(),
});

export const collections = {
  docs: documentation,
};
