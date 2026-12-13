/*
 * Text of the generated node reference (see content.config.ts), in the two languages.
 * Node names, descriptions, parameter labels and units come from the catalogue of each language
 * (`data/catalogue.json`, `data/catalogue.en.json`).
 */
import type { Lang } from './ui';

const plural = (n: number, word: string): string => `${n} ${word}${n > 1 ? 's' : ''}`;

const fr = {
  /** BCP-47 tag used to sort names. */
  sortLocale: 'fr',
  /** Number as written in the language, rounded to hide float noise (0,1 and not 0,100000001). */
  number: (n: number): string => String(Number(n.toPrecision(6))).replace('.', ','),
  yes: 'oui',
  no: 'non',
  empty: '(vide)',
  between: (min: string, max: string): string => `de ${min} à ${max}`,
  atLeast: (min: string): string => `au moins ${min}`,
  atMost: (max: string): string => `au plus ${max}`,
  /** Keyed by the French category name of the catalogue, which also names the page. */
  categories: {
    Ableton: {
      title: 'Ableton',
      summary: 'Nœuds qui lisent l’état d’un slot Ableton Live, par le plugin Projekt Link.',
    },
    Canaux: {
      title: 'Canaux',
      summary: 'Nœuds qui produisent des canaux, c’est-à-dire des valeurs nommées, pour piloter les paramètres d’autres nœuds.',
    },
    Composant: {
      title: 'Composant',
      summary: 'Nœuds structurels : un composant regroupe un sous-graphe, et ses entrées et sorties en exposent les ports. Ils organisent le graphe et ne sont jamais évalués.',
    },
    Geometrie: {
      title: 'Géométrie',
      summary: 'Nœuds qui produisent des maillages 3D, à rendre avec une scène 3D.',
    },
    Sortie: {
      title: 'Sortie',
      summary: 'Nœuds qui envoient l’image finale vers l’écran.',
    },
    Texture: {
      title: 'Texture',
      summary: 'Nœuds qui produisent et transforment les images (textures), du plus simple au plus élaboré.',
    },
    Valeur: {
      title: 'Valeur',
      summary: 'Nœuds qui produisent une valeur scalaire, comme un oscillateur basse fréquence.',
    },
  } as Record<string, { title: string; summary: string }>,
  portTypes: {
    Texture: 'Texture',
    Channels: 'Canaux',
    Geometry: 'Géométrie',
    Value: 'Valeur',
  } as Record<string, string>,
  paramTypes: {
    Float: 'nombre',
    Int: 'entier',
    Bool: 'booléen',
    Vec2: 'vecteur à 2 composantes',
    Vec3: 'vecteur à 3 composantes',
    Color: 'couleur RGBA',
    Text: 'texte',
    Points: 'liste de points',
  } as Record<string, string>,
  input: 'Entrée',
  output: 'Sortie',
  portHeaders: ['Sens', 'Nom', 'Type', 'Obligatoire'],
  paramHeaders: ['Libellé', 'Identifiant', 'Type', 'Défaut', 'Bornes', 'Unité', 'Choix'],
  noPorts: 'Ce nœud n’a ni entrée ni sortie.',
  noParams: 'Ce nœud n’a pas de paramètre.',
  choiceSeparator: ' ; ',
  channelsTitle: 'Canaux publiés',
  dynamicChannels: 'Les noms des canaux dépendent des paramètres du nœud, ou sont calculés à l’exécution.',
  structuralNote: 'Nœud structurel : il organise le graphe et n’est jamais évalué.',
  identifier: (id: string): string => `Identifiant : \`${id}\`.`,
  portsTitle: 'Ports',
  paramsTitle: 'Paramètres',
  categoryIntro: (n: number): string =>
    `Cette catégorie compte ${plural(n, 'nœud')}. Pour chacun, les tableaux donnent les ports, les paramètres (avec leur défaut et leurs bornes) et les canaux publiés. Le catalogue complet est sur la [page de l’index](../).`,
  nodeCount: (n: number): string => plural(n, 'nœud'),
  indexIntro: (n: number, version: string): string =>
    `Cette référence décrit les ${n} types de nœuds de Projekt ${version}, tels que l’application les déclare : ports, paramètres et canaux publiés. Elle se régénère à chaque version.`,
  searchTitle: 'Rechercher un nœud',
  searchPlaceholder: 'Nom du nœud, par exemple « flou »',
  searchLabel: 'Rechercher un nœud par son nom',
  searchHelp: 'Tapez le nom d’un nœud (ou son identifiant) pour filtrer la liste ci-dessous. La recherche plein texte du site (Pagefind, touche Ctrl+K) trouve aussi les nœuds dans toutes les pages.',
  categoriesTitle: 'Catégories',
  categoryLink: (title: string, link: string, count: string): string => `- [${title}](${link}) : ${count}`,
  allNodesTitle: 'Tous les nœuds',
  indexTitle: 'Référence des nœuds',
  indexDescription: (n: number, version: string): string =>
    `Les ${n} nœuds de Projekt ${version} : ports, paramètres et canaux.`,
  categoryDescription: (n: number, title: string): string => `${plural(n, 'nœud')} de la catégorie ${title}.`,
};

const en: typeof fr = {
  sortLocale: 'en',
  number: (n) => String(Number(n.toPrecision(6))),
  yes: 'yes',
  no: 'no',
  empty: '(empty)',
  between: (min, max) => `${min} to ${max}`,
  atLeast: (min) => `at least ${min}`,
  atMost: (max) => `at most ${max}`,
  categories: {
    Ableton: {
      title: 'Ableton',
      summary: 'Nodes that read the state of an Ableton Live slot, through the Projekt Link plugin.',
    },
    Canaux: {
      title: 'Channels',
      summary: 'Nodes that output channels, which are named values, to drive the parameters of other nodes.',
    },
    Composant: {
      title: 'Component',
      summary: 'Structural nodes: a component groups a subgraph, and its inputs and outputs expose its ports. They organize the graph and are never evaluated.',
    },
    Geometrie: {
      title: 'Geometry',
      summary: 'Nodes that output 3D meshes, to be rendered with a 3D scene.',
    },
    Sortie: {
      title: 'Output',
      summary: 'Nodes that send the final picture to the screen.',
    },
    Texture: {
      title: 'Texture',
      summary: 'Nodes that create and transform images (textures), from the simplest to the most advanced.',
    },
    Valeur: {
      title: 'Value',
      summary: 'Nodes that output a single value, such as a low frequency oscillator.',
    },
  },
  portTypes: { Texture: 'Texture', Channels: 'Channels', Geometry: 'Geometry', Value: 'Value' },
  paramTypes: {
    Float: 'number',
    Int: 'integer',
    Bool: 'boolean',
    Vec2: '2D vector',
    Vec3: '3D vector',
    Color: 'RGBA color',
    Text: 'text',
    Points: 'list of points',
  },
  input: 'Input',
  output: 'Output',
  portHeaders: ['Direction', 'Name', 'Type', 'Required'],
  paramHeaders: ['Label', 'Identifier', 'Type', 'Default', 'Range', 'Unit', 'Choices'],
  noPorts: 'This node has no input and no output.',
  noParams: 'This node has no parameters.',
  choiceSeparator: '; ',
  channelsTitle: 'Output channels',
  dynamicChannels: 'The channel names depend on the node parameters, or are computed at run time.',
  structuralNote: 'Structural node: it organizes the graph and is never evaluated.',
  identifier: (id) => `Identifier: \`${id}\`.`,
  portsTitle: 'Ports',
  paramsTitle: 'Parameters',
  categoryIntro: (n) =>
    `This category has ${plural(n, 'node')}. For each one, the tables list the ports, the parameters (with their default and range) and the output channels. The full list is on the [index page](../).`,
  nodeCount: (n) => plural(n, 'node'),
  indexIntro: (n, version) =>
    `This reference describes the ${n} node types of Projekt ${version}, as the application declares them: ports, parameters and output channels. It is generated again for each version.`,
  searchTitle: 'Find a node',
  searchPlaceholder: 'Node name, for example "blur"',
  searchLabel: 'Find a node by its name',
  searchHelp: 'Type the name of a node (or its identifier) to filter the list below. The site search (Ctrl+K) also finds nodes in every page.',
  categoriesTitle: 'Categories',
  categoryLink: (title, link, count) => `- [${title}](${link}): ${count}`,
  allNodesTitle: 'All nodes',
  indexTitle: 'Node reference',
  indexDescription: (n, version) => `The ${n} nodes of Projekt ${version}: ports, parameters and channels.`,
  categoryDescription: (n, title) => `${plural(n, 'node')} in the ${title} category.`,
};

export const referenceText: Record<Lang, typeof fr> = { fr, en };
