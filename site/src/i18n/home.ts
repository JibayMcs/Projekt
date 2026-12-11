/* Text of the home page, in the two languages. Layout and images: components/home/HomePage.astro. */
import type { Lang } from './ui';

const fr = {
  title: 'Projekt : des visuels temps réel, pilotés par la musique',
  description: 'Projekt est un graphe de nœuds visuel pour le live : shaders sur le GPU, 3D, vidéo UHD, piloté par la musique et Ableton.',
  skip: 'Aller au contenu',
  download: 'Télécharger',
  /** Between the version and the platform on the download button. */
  downloadFor: ' pour ',
  and: ' et ',
  start: 'Bien démarrer',
  hero: {
    title: 'Des visuels temps réel, pilotés par la musique',
    lead: "Assemblez des nœuds et des shaders, laissez le son animer l'image, projetez en plein écran. Un seul outil, du premier essai à la scène.",
  },
  showcase: {
    label: 'Un rendu de Projekt',
    alt: 'Rendu de Beyond Matter en 4K : une lumière blanche au centre, ses rayons longs et ses franges irisées sarcelle et rose',
  },
  graph: {
    kicker: 'Le graphe',
    title: 'Un graphe de nœuds, sur le GPU',
    alt: "L'éditeur de nœuds de Projekt : une couleur de départ, des traînées, le shader Beyond Matter piloté par le lecteur audio, puis la sortie projecteur ; chaque nœud montre son aperçu",
    text: "Chaque effet est un nœud. Vous voyez le résultat à chaque étape, vous changez un lien et l'image suit, sans attendre.",
    points: [
      'Reliez des nœuds : textures, géométrie, canaux, valeurs.',
      'Écrivez vos propres shaders en WGSL ou en GLSL.',
      "Scènes 3D, vidéo jusqu'à l'UHD, tout est calculé sur la carte graphique.",
    ],
    link: 'Voir la référence des nœuds',
  },
  music: {
    kicker: 'La musique',
    title: 'Piloté par la musique',
    alt: 'Rendu de Beyond Matter : la source se dédouble sur les notes du morceau',
    insetAlt: "Le nœud Beyond Matter dans l'éditeur : ses paramètres p1 à p4 suivent les graves, les aigus, les médiums et le niveau du morceau",
    text: 'Le son entre, les visuels bougent avec lui. Pas besoin de réglages compliqués : vous choisissez une source et vous reliez.',
    points: [
      'Analyse audio en direct : graves, médiums, aigus, rythme.',
      'Synchronisation avec Ableton Live par le plugin Projekt Link.',
      'Chaque paramètre peut suivre un canal du son.',
    ],
    link: 'Brancher le son',
  },
  claude: {
    kicker: "L'IA",
    title: 'Construit avec Claude',
    alt: "L'éditeur de Projekt avec le shader Beyond Matter, une lumière prismatique, et ses paramètres",
    text: "Décrivez ce que vous imaginez. L'IA ajoute les nœuds, règle les liens et vérifie le rendu, vous gardez la main à tout moment.",
    points: [
      'Un serveur MCP intégré : Claude lit et modifie votre graphe.',
      'Demandez un effet en une phrase, regardez-le apparaître.',
      "Claude voit des captures de l'image pour corriger ses choix.",
    ],
    link: 'Claude et MCP',
    chatLabel: 'Exemple de conversation avec Claude',
    chatUser: 'Une lumière blanche au centre, qui grossit sur les graves.',
    chatClaude: "C'est fait : le paramètre 1 suit les graves. Sur la capture, les rayons sont un peu courts, je les allonge.",
  },
  stage: {
    alt: 'Rendu de Beyond Matter en 4K : une source de lumière blanche, ses rayons et ses franges irisées dans le noir',
    kicker: 'Le live',
    title: 'Prêt pour la scène',
    text: "Projekt est écrit en Rust pour tenir la cadence. La sortie est séparée de l'éditeur : vous préparez sur un écran, le public voit l'autre.",
    points: [
      'Sortie plein écran sur le projecteur de votre choix.',
      'Mesures de performance visibles pendant que vous jouez.',
      'Mises à jour automatiques, pour toujours jouer la dernière version.',
    ],
    link: 'Sortie et performance',
  },
  gallery: {
    title: 'Quelques rendus',
    alts: [
      'Rendu de Beyond Matter : une source blanche, ses rayons et des plaques violettes et roses',
      'Rendu de Beyond Matter au calme : une petite étoile seule dans le noir',
      'Rendu de Beyond Matter : une lumière blanche déchirée en plaques irisées',
      "Rendu : voyage vers le Soleil à travers un champ d'étoiles",
      'Rendu : une traînée de lumière rose et orangée en boucle de rétroaction',
      'Rendu : une spirale de polygones colorés écrite en GLSL',
    ],
  },
  cta: 'À vous de jouer',
  footer: {
    label: 'Pied de page',
    links: [
      ['Documentation', 'guide/'],
      ['Référence des nœuds', 'reference/'],
      ['Nouveautés', 'nouveautes/'],
      ['Téléchargements', 'telechargements/'],
    ],
  },
};

const en: typeof fr = {
  title: 'Projekt: real-time visuals, driven by music',
  description: 'Projekt is a visual node graph for live shows: GPU shaders, 3D and UHD video, driven by music and Ableton.',
  skip: 'Skip to content',
  download: 'Download',
  downloadFor: ' for ',
  and: ' and ',
  start: 'Get started',
  hero: {
    title: 'Real-time visuals, driven by music',
    lead: 'Connect nodes and shaders, let the sound move the picture, project it fullscreen. One tool, from your first try to the stage.',
  },
  showcase: {
    label: 'A Projekt render',
    alt: 'Beyond Matter render in 4K: a white light in the center, with long rays and iridescent teal and pink fringes',
  },
  graph: {
    kicker: 'The graph',
    title: 'A node graph, on the GPU',
    alt: 'The Projekt node editor: a starting color, trails, the Beyond Matter shader driven by the audio player, then the projector output. Each node shows its preview',
    text: 'Every effect is a node. You see the result at each step. Change a link and the picture follows right away.',
    points: [
      'Connect nodes: textures, geometry, channels, values.',
      'Write your own shaders in WGSL or GLSL.',
      '3D scenes and video up to UHD, all computed on the graphics card.',
    ],
    link: 'See the node reference',
  },
  music: {
    kicker: 'The music',
    title: 'Driven by music',
    alt: 'Beyond Matter render: the light source splits in two on the notes of the track',
    insetAlt: 'The Beyond Matter node in the editor: its parameters p1 to p4 follow the bass, treble, mids and level of the track',
    text: 'Sound goes in, the visuals move with it. No complex setup: pick a source and connect it.',
    points: [
      'Live audio analysis: bass, mids, treble, rhythm.',
      'Sync with Ableton Live through the Projekt Link plugin.',
      'Any parameter can follow a channel from the sound.',
    ],
    link: 'Connect your sound',
  },
  claude: {
    kicker: 'AI',
    title: 'Build with Claude',
    alt: 'The Projekt editor with the Beyond Matter shader, a prismatic light, and its parameters',
    text: 'Describe what you have in mind. The AI adds the nodes, sets up the links and checks the render. You stay in control.',
    points: [
      'A built-in MCP server: Claude reads and edits your graph.',
      'Ask for an effect in one sentence and watch it appear.',
      'Claude sees snapshots of the picture and fixes its own choices.',
    ],
    link: 'Claude and MCP',
    chatLabel: 'Example conversation with Claude',
    chatUser: 'A white light in the center that grows with the bass.',
    chatClaude: 'Done: parameter 1 follows the bass. The rays look a bit short in the snapshot, so I am making them longer.',
  },
  stage: {
    alt: 'Beyond Matter render in 4K: a white light source with its rays and iridescent fringes in the dark',
    kicker: 'Live',
    title: 'Ready for the stage',
    text: 'Projekt is written in Rust to keep up the frame rate. The output is separate from the editor: you work on one screen, the audience sees the other.',
    points: [
      'Fullscreen output on the projector of your choice.',
      'Performance figures visible while you play.',
      'Automatic updates, so you always play the latest version.',
    ],
    link: 'Output and performance',
  },
  gallery: {
    title: 'Some renders',
    alts: [
      'Beyond Matter render: a white source, its rays and purple and pink plates',
      'Calm Beyond Matter render: a single small star in the dark',
      'Beyond Matter render: a white light torn into iridescent plates',
      'Render: a journey to the Sun through a field of stars',
      'Render: a pink and orange light trail in a feedback loop',
      'Render: a spiral of colored polygons written in GLSL',
    ],
  },
  cta: 'Your turn',
  footer: {
    label: 'Footer',
    links: [
      ['Documentation', 'guide/'],
      ['Node reference', 'reference/'],
      ["What's new", 'nouveautes/'],
      ['Downloads', 'telechargements/'],
    ],
  },
};

export const home: Record<Lang, typeof fr> = { fr, en };
