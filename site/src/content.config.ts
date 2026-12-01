import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { defineCollection } from 'astro:content';
import type { LoaderContext } from 'astro/loaders';
import { docsLoader } from '@astrojs/starlight/loaders';
import { docsSchema } from '@astrojs/starlight/schema';

/*
 * Référence des nœuds : les pages `reference/*` ne sont pas écrites à la main. Elles sont
 * produites au build à partir de `src/data/catalogue.json`, que `site/scripts/catalogue.sh`
 * extrait du binaire projekt (`projekt --catalog-json`). Le loader ajoute à la collection
 * `docs` une entrée par catégorie et une pour l'index ; la barre latérale autogénérée les
 * prend comme les autres pages du dossier `reference/`.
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

const catalogue = lireCatalogue(
  JSON.parse(readFileSync(new URL('./data/catalogue.json', import.meta.url), 'utf8')) as Brut,
);

function lireCatalogue(brut: Brut): { projekt: string; node_types: Noeud[] } {
  const liste: Brut[] = brut.node_types ?? brut.types_de_noeuds ?? [];
  return { projekt: String(brut.projekt ?? ''), node_types: liste.map(lireNoeud) };
}

/** Catégories affichées : le nom du catalogue, son titre, et un court résumé pour la page. */
const CATEGORIES: Record<string, { titre: string; resume: string }> = {
  Ableton: {
    titre: 'Ableton',
    resume: 'Nœuds qui lisent l’état d’un slot Ableton Live, par le plugin Projekt Link.',
  },
  Canaux: {
    titre: 'Canaux',
    resume: 'Nœuds qui produisent des canaux, c’est-à-dire des valeurs nommées, pour piloter les paramètres d’autres nœuds.',
  },
  Composant: {
    titre: 'Composant',
    resume: 'Nœuds structurels : un composant regroupe un sous-graphe, et ses entrées et sorties en exposent les ports. Ils organisent le graphe et ne sont jamais évalués.',
  },
  Geometrie: {
    titre: 'Géométrie',
    resume: 'Nœuds qui produisent des maillages 3D, à rendre avec une scène 3D.',
  },
  Sortie: {
    titre: 'Sortie',
    resume: 'Nœuds qui envoient l’image finale vers l’écran.',
  },
  Texture: {
    titre: 'Texture',
    resume: 'Nœuds qui produisent et transforment les images (textures), du plus simple au plus élaboré.',
  },
  Valeur: {
    titre: 'Valeur',
    resume: 'Nœuds qui produisent une valeur scalaire, comme un oscillateur basse fréquence.',
  },
};

const TYPES_PORT: Record<string, string> = {
  Texture: 'Texture',
  Channels: 'Canaux',
  Geometry: 'Géométrie',
  Value: 'Valeur',
};

const TYPES_PARAMETRE: Record<string, string> = {
  Float: 'nombre',
  Int: 'entier',
  Bool: 'booléen',
  Vec2: 'vecteur à 2 composantes',
  Vec3: 'vecteur à 3 composantes',
  Color: 'couleur RGBA',
  Text: 'texte',
};

const normaliser = (s: string): string => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();

/** Nom de fichier et d'URL d'une catégorie : `Géométrie` devient `geometrie`. */
const slugCategorie = (categorie: string): string => normaliser(categorie).replace(/[^a-z0-9]+/g, '-');

const titreCategorie = (categorie: string): string => CATEGORIES[categorie]?.titre ?? categorie;

/** Nombre à la française, arrondi pour effacer le bruit des flottants (0,1 et non 0,100000001). */
const nombre = (n: number): string => String(Number(n.toPrecision(6))).replace('.', ',');

/** Texte d'une cellule de tableau : les barres verticales sont échappées, les retours retirés. */
const cellule = (texte: string): string => texte.replace(/\|/g, '\\|').replace(/\r?\n/g, ' ');

const oui = (b: boolean): string => (b ? 'oui' : 'non');

function valeurParDefaut(p: Parametre): string {
  const [genre, valeur] = Object.entries(p.default)[0] ?? ['', ''];
  if (genre === 'Bool') return oui(Boolean(valeur));
  if (genre === 'Text') return valeur === '' ? '(vide)' : `\`${String(valeur)}\``;
  if (Array.isArray(valeur)) return `(${valeur.map((x) => nombre(Number(x))).join(', ')})`;
  if (typeof valeur === 'number') {
    const libelle = p.choices?.[valeur];
    return libelle ?? nombre(valeur);
  }
  return String(valeur);
}

function bornes(p: Parametre): string {
  if (p.min !== null && p.max !== null) return `de ${nombre(p.min)} à ${nombre(p.max)}`;
  if (p.min !== null) return `au moins ${nombre(p.min)}`;
  if (p.max !== null) return `au plus ${nombre(p.max)}`;
  return '-';
}

function tableauPorts(noeud: Noeud): string {
  const lignes = [
    ...noeud.inputs.map((p) => `| Entrée | \`${cellule(p.name)}\` | ${TYPES_PORT[p.type] ?? p.type} | ${oui(!p.optional)} |`),
    ...noeud.outputs.map((p) => `| Sortie | \`${cellule(p.name)}\` | ${TYPES_PORT[p.type] ?? p.type} | ${oui(!p.optional)} |`),
  ];
  if (lignes.length === 0) return 'Ce nœud n’a ni entrée ni sortie.';
  return ['| Sens | Nom | Type | Obligatoire |', '| --- | --- | --- | --- |', ...lignes].join('\n');
}

function tableauParametres(noeud: Noeud): string {
  if (noeud.params.length === 0) return 'Ce nœud n’a pas de paramètre.';
  const lignes = noeud.params.map((p) => {
    const choix = p.choices?.length ? p.choices.map((c, i) => `${i} = ${c}`).join(' ; ') : '-';
    return `| ${cellule(p.label)} | \`${p.id}\` | ${TYPES_PARAMETRE[p.type] ?? p.type} | ${cellule(valeurParDefaut(p))} | ${bornes(p)} | ${p.unit ? cellule(p.unit) : '-'} | ${cellule(choix)} |`;
  });
  return [
    '| Libellé | Identifiant | Type | Défaut | Bornes | Unité | Choix |',
    '| --- | --- | --- | --- | --- | --- | --- |',
    ...lignes,
  ].join('\n');
}

/** Section des canaux publiés, ou `''` si le nœud n'en publie pas (rien à afficher). */
function sectionCanaux(noeud: Noeud): string {
  if (noeud.channels?.length) {
    return ['### Canaux publiés', '', ...noeud.channels.map((c) => `- \`${c}\``)].join('\n');
  }
  if (noeud.category === 'Canaux') {
    return [
      '### Canaux publiés',
      '',
      'Les noms des canaux dépendent des paramètres du nœud, ou sont calculés à l’exécution.',
    ].join('\n');
  }
  return '';
}

/** Section Markdown d'un nœud : une ancre (pour les liens de l'index), puis ports, paramètres et canaux. */
function sectionNoeud(noeud: Noeud): string {
  const note = noeud.structural ? ' Nœud structurel : il organise le graphe et n’est jamais évalué.' : '';
  const canaux = sectionCanaux(noeud);
  return [
    `<a id="${noeud.id}"></a>`,
    '',
    `## ${noeud.label}`,
    '',
    `${noeud.description}${note}`,
    '',
    `Identifiant : \`${noeud.id}\`.`,
    '',
    '### Ports',
    '',
    tableauPorts(noeud),
    '',
    '### Paramètres',
    '',
    tableauParametres(noeud),
    ...(canaux ? ['', canaux] : []),
  ].join('\n');
}

function pageCategorie(categorie: string, noeuds: Noeud[]): string {
  const resume = CATEGORIES[categorie]?.resume ?? '';
  return [
    resume,
    '',
    `Cette catégorie compte ${noeuds.length} nœud${noeuds.length > 1 ? 's' : ''}. Pour chacun, les tableaux donnent les ports, les paramètres (avec leur défaut et leurs bornes) et les canaux publiés. Le catalogue complet est sur la [page de l’index](../).`,
    '',
    noeuds.map(sectionNoeud).join('\n\n'),
    '',
  ].join('\n');
}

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

function pageIndex(noeuds: Noeud[]): string {
  const categories = [...new Set(noeuds.map((n) => n.category))].sort((a, b) =>
    titreCategorie(a).localeCompare(titreCategorie(b), 'fr'),
  );
  const liensCategories = categories.map((c) => {
    const nombreNoeuds = noeuds.filter((n) => n.category === c).length;
    return `- [${titreCategorie(c)}](${slugCategorie(c)}/) : ${nombreNoeuds} nœud${nombreNoeuds > 1 ? 's' : ''}`;
  });
  const items = [...noeuds]
    .sort((a, b) => a.label.localeCompare(b.label, 'fr'))
    .map((n) => {
      const cherche = normaliser(`${n.label} ${n.id}`).replace(/"/g, '&quot;');
      return `<li data-cherche="${cherche}"><a href="${slugCategorie(n.category)}/#${n.id}">${n.label}</a> <code>${n.id}</code>, ${titreCategorie(n.category)}</li>`;
    });
  return [
    `Cette référence décrit les ${noeuds.length} types de nœuds de Projekt ${catalogue.projekt}, tels que l’application les déclare : ports, paramètres et canaux publiés. Elle se régénère à chaque version.`,
    '',
    '## Rechercher un nœud',
    '',
    '<input type="search" id="recherche-noeuds" placeholder="Nom du nœud, par exemple « flou »" aria-label="Rechercher un nœud par son nom" />',
    '',
    'Tapez le nom d’un nœud (ou son identifiant) pour filtrer la liste ci-dessous. La recherche plein texte du site (Pagefind, touche Ctrl+K) trouve aussi les nœuds dans toutes les pages.',
    '',
    '## Catégories',
    '',
    liensCategories.join('\n'),
    '',
    '## Tous les nœuds',
    '',
    `<ul id="liste-noeuds">`,
    ...items,
    '</ul>',
    '',
    SCRIPT_RECHERCHE,
    '',
  ].join('\n');
}

/** Ajoute à la collection `docs` les pages de la référence, rendues avec le Markdown du site. */
async function chargerReference(ctx: LoaderContext): Promise<void> {
  const noeuds = catalogue.node_types;
  // Version sans catalogue (tag ancien) : pas de référence, donc pas de page.
  if (noeuds.length === 0) return;
  const ecrire = async (id: string, titre: string, description: string, markdown: string) => {
    const rendu = await ctx.renderMarkdown(markdown);
    ctx.store.set({
      id,
      // Chemin virtuel (la page n'existe pas en fichier) : il place la page dans son dossier
      // pour la barre latérale autogénérée.
      filePath: `src/content/docs/${id === 'reference' ? 'reference/index' : id}.md`,
      data: await ctx.parseData({ id, data: { title: titre, description } }),
      digest: createHash('sha256').update(markdown).digest('hex'),
      rendered: rendu,
    });
  };

  await ecrire(
    'reference',
    'Référence des nœuds',
    `Les ${noeuds.length} nœuds de Projekt ${catalogue.projekt} : ports, paramètres et canaux.`,
    pageIndex(noeuds),
  );

  const categories = [...new Set(noeuds.map((n) => n.category))];
  for (const categorie of categories) {
    const du = noeuds.filter((n) => n.category === categorie);
    await ecrire(
      `reference/${slugCategorie(categorie)}`,
      titreCategorie(categorie),
      `${du.length} nœud${du.length > 1 ? 's' : ''} de la catégorie ${titreCategorie(categorie)}.`,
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
