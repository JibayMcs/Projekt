import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { defineCollection } from 'astro:content';
import type { LoaderContext } from 'astro/loaders';
import { docsLoader } from '@astrojs/starlight/loaders';
import { docsSchema } from '@astrojs/starlight/schema';

/*
 * Référence des nœuds : les pages `reference/*` ne sont pas écrites à la main. Elles sont
 * produites au build à partir de `src/data/catalogue.json`, que `site/scripts/catalogue.sh`
 * extrait du binaire projekt (`projekt --catalogue-json`). Le loader ajoute à la collection
 * `docs` une entrée par catégorie et une pour l'index ; la barre latérale autogénérée les
 * prend comme les autres pages du dossier `reference/`.
 */

interface Port {
  nom: string;
  type: string;
  optionnel: boolean;
}

interface Parametre {
  id: string;
  libelle: string;
  type: string;
  defaut: Record<string, unknown>;
  min: number | null;
  max: number | null;
  unite: string | null;
  choix?: string[];
}

interface Noeud {
  id: string;
  libelle: string;
  categorie: string;
  description: string;
  entrees: Port[];
  sorties: Port[];
  parametres: Parametre[];
  canaux?: string[];
  structurel?: boolean;
}

interface Catalogue {
  format: number;
  projekt: string;
  types_de_noeuds: Noeud[];
}

const catalogue = JSON.parse(
  readFileSync(new URL('./data/catalogue.json', import.meta.url), 'utf8'),
) as Catalogue;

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
  Canaux: 'Canaux',
  Geometrie: 'Géométrie',
  Valeur: 'Valeur',
};

const TYPES_PARAMETRE: Record<string, string> = {
  Float: 'nombre',
  Int: 'entier',
  Bool: 'booléen',
  Vec2: 'vecteur à 2 composantes',
  Vec3: 'vecteur à 3 composantes',
  Couleur: 'couleur RGBA',
  Texte: 'texte',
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
  const [genre, valeur] = Object.entries(p.defaut)[0] ?? ['', ''];
  if (genre === 'Bool') return oui(Boolean(valeur));
  if (genre === 'Texte') return valeur === '' ? '(vide)' : `\`${String(valeur)}\``;
  if (Array.isArray(valeur)) return `(${valeur.map((x) => nombre(Number(x))).join(', ')})`;
  if (typeof valeur === 'number') {
    const libelle = p.choix?.[valeur];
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
    ...noeud.entrees.map((p) => `| Entrée | \`${cellule(p.nom)}\` | ${TYPES_PORT[p.type] ?? p.type} | ${oui(!p.optionnel)} |`),
    ...noeud.sorties.map((p) => `| Sortie | \`${cellule(p.nom)}\` | ${TYPES_PORT[p.type] ?? p.type} | ${oui(!p.optionnel)} |`),
  ];
  if (lignes.length === 0) return 'Ce nœud n’a ni entrée ni sortie.';
  return ['| Sens | Nom | Type | Obligatoire |', '| --- | --- | --- | --- |', ...lignes].join('\n');
}

function tableauParametres(noeud: Noeud): string {
  if (noeud.parametres.length === 0) return 'Ce nœud n’a pas de paramètre.';
  const lignes = noeud.parametres.map((p) => {
    const choix = p.choix?.length ? p.choix.map((c, i) => `${i} = ${c}`).join(' ; ') : '-';
    return `| ${cellule(p.libelle)} | \`${p.id}\` | ${TYPES_PARAMETRE[p.type] ?? p.type} | ${cellule(valeurParDefaut(p))} | ${bornes(p)} | ${p.unite ? cellule(p.unite) : '-'} | ${cellule(choix)} |`;
  });
  return [
    '| Libellé | Identifiant | Type | Défaut | Bornes | Unité | Choix |',
    '| --- | --- | --- | --- | --- | --- | --- |',
    ...lignes,
  ].join('\n');
}

/** Section des canaux publiés, ou `''` si le nœud n'en publie pas (rien à afficher). */
function sectionCanaux(noeud: Noeud): string {
  if (noeud.canaux?.length) {
    return ['### Canaux publiés', '', ...noeud.canaux.map((c) => `- \`${c}\``)].join('\n');
  }
  if (noeud.categorie === 'Canaux') {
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
  const note = noeud.structurel ? ' Nœud structurel : il organise le graphe et n’est jamais évalué.' : '';
  const canaux = sectionCanaux(noeud);
  return [
    `<a id="${noeud.id}"></a>`,
    '',
    `## ${noeud.libelle}`,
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
  const categories = [...new Set(noeuds.map((n) => n.categorie))].sort((a, b) =>
    titreCategorie(a).localeCompare(titreCategorie(b), 'fr'),
  );
  const liensCategories = categories.map((c) => {
    const nombreNoeuds = noeuds.filter((n) => n.categorie === c).length;
    return `- [${titreCategorie(c)}](${slugCategorie(c)}/) : ${nombreNoeuds} nœud${nombreNoeuds > 1 ? 's' : ''}`;
  });
  const items = [...noeuds]
    .sort((a, b) => a.libelle.localeCompare(b.libelle, 'fr'))
    .map((n) => {
      const cherche = normaliser(`${n.libelle} ${n.id}`).replace(/"/g, '&quot;');
      return `<li data-cherche="${cherche}"><a href="${slugCategorie(n.categorie)}/#${n.id}">${n.libelle}</a> <code>${n.id}</code>, ${titreCategorie(n.categorie)}</li>`;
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
  const noeuds = catalogue.types_de_noeuds;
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

  const categories = [...new Set(noeuds.map((n) => n.categorie))];
  for (const categorie of categories) {
    const du = noeuds.filter((n) => n.categorie === categorie);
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
