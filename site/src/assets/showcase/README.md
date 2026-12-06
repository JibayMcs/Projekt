# Images de l'accueil : provenance

Toutes les images de ce dossier sont des rendus ou des captures réels de Projekt (binaire compilé depuis
ce dépôt, `cargo build --release -p projekt-app`), optimisés en WebP. Une seule source par image : les
tailles servies (480 à 2560 px de large) sont produites au build par le composant `<Image>` d'Astro
(`widths` / `sizes` dans `src/pages/index.astro` et `src/components/home/Feature.astro`). Poids total du
dossier : environ 0,6 Mo.

## Médias utilisés

- BEYOND MATTER : `beyond-matter.projekt`, `beyond-matter.wgsl` et `bliss.wav` du projet musical
  (dossier `09-beyond-matter/visuel/projekt`, lecture seule) ont été copiés dans un dossier temporaire
  avant rendu. En mode `--snapshot`, le lecteur audio n'analyse pas `bliss.wav` : les paramètres liés au
  son (p1 à p4) restent à 0 et l'image est noire. Dans la copie, les liaisons (`bindings`) du nœud
  « Beyond Matter (lumière prismatique) » sont retirées et les paramètres figés sur un instant fort :
  - `climax` : p1 1.0, p2 0.8, p3 0.7, p4 0.9, p8 1.0 (rayons et croix ouverts) ;
  - `dechirure` : p1 1.0, p2 0.7, p3 0.6, p4 0.8, p7 0.6, p8 0.5 (plaques verticales du riser).
  - `climax2` : p1 à p4 1.0, p8 1.0, c2 rose (1.0, 0.45, 0.85) ;
  - `double` : p1 1.0, p2 0.6, p3 0.8, p4 0.9, p5 1.0, p8 0.8 (la source se dédouble) ;
  - `violet` : p1 1.0, p2 0.7, p3 0.7, p4 0.8, p7 0.8, p8 0.6, c1 violet (0.62, 0.35, 1.0), c2 rose (1.0, 0.35, 0.7) ;
  - `calme` : p1 0.55, p2 0.3, p3 0.8, p4 0.6, c1 bleu (0.35, 0.6, 1.0).

Le projet Soleil et Deus Ex Solaris ne servent plus d'illustration sur le site (consigne du 02/12/2026) :
toutes les images de rendu viennent de BEYOND MATTER ou d'anciens exemples. `voyage.projekt` et
`glsl.projekt` ont depuis été retirés du dépôt (il ne garde que `examples/v3/demo.projekt`) ;
`retroaction.projekt` est devenu un projet de test, `tests/fixtures/retroaction.projekt`. Les images
restent, mais `rendu-voyage.webp` et `rendu-glsl.webp` ne peuvent plus être refaites depuis le dépôt.

## Rendus (sans fenêtre)

Commande : `projekt --no-mcp --no-update --snapshot <projet> <sortie.png> --snapshot-position <noires>`,
avec `PROJEKT_MCP=0 PROJEKT_UPDATE=0` et des dossiers `XDG_*` temporaires (ni serveur MCP, ni
configuration de l'utilisateur touchés). La résolution (`resolution` du projet) est réglée à 1920x1080 ou
3840x2160 dans une copie du dossier de l'exemple ; le dépôt n'est pas modifié.

| Fichier | Projet | Instant (noires) | Rendu | Traitement |
| --- | --- | --- | --- | --- |
| `rendu-voyage.webp` | `examples/v3/voyage.projekt` (retiré) | 96 | 3840x2160 | réduit à 2560 |
| `rendu-beyond-matter.webp` | copie de `beyond-matter.projekt`, variante `climax` | 133 | 3840x2160 | réduit à 2560 |
| `rendu-beyond-matter-dechirure.webp` | copie de `beyond-matter.projekt`, variante `dechirure` | 133 | 1920x1080 | réduit à 1600 |
| `rendu-beyond-matter-eclats.webp` | copie de `beyond-matter.projekt`, variante `climax2` | 141 | 3840x2160 | réduit à 1920 |
| `rendu-beyond-matter-double.webp` | copie de `beyond-matter.projekt`, variante `double` | 141 | 3840x2160 | réduit à 1600 |
| `rendu-beyond-matter-violet.webp` | copie de `beyond-matter.projekt`, variante `violet` | 141 | 3840x2160 | réduit à 1600 |
| `rendu-beyond-matter-calme.webp` | copie de `beyond-matter.projekt`, variante `calme` | 141 | 3840x2160 | réduit à 1600 |
| `rendu-retroaction.webp` | `examples/v3/retroaction.projekt` (aujourd'hui `tests/fixtures/`) | 48 | 1920x1080 | réduit à 1600 |
| `rendu-glsl.webp` | `examples/v3/glsl.projekt` (retiré) | 120 | 1920x1080 | réduit à 1600 |

Conversion : `convert sortie.png [-gravity center -crop 3000x1688+0+0 +repage] -resize <largeur>x -strip
-quality 80 -define webp:method=6 fichier.webp`.

Écartés : `scene-3d-audio` (tore blanc nu), `systeme-solaire-3d` (Soleil rouge en très grand sans la
vidéo), `demo` (dégradé flou), `pendules-ableton` (presque vide sans Ableton), `soleil` à 200 noires (la
vidéo n'est pas encore décodée, sphère orange nue).

## Captures de l'éditeur (Xvfb, 2560x1440, interface à l'échelle 1.5)

Prises avec une copie locale du banc d'essai `scripts/gui-test.sh` (jamais sur l'écran de l'utilisateur,
ports de test 47920/47921, jamais 47810/47811) modifiée sur trois points : écran Xvfb `2560x1440x24`,
variable `WINIT_X11_SCALE_FACTOR=1.5` (interface à l'échelle 1.5) et `xdotool windowsize "$win" 2560 1440`
après l'ouverture de la fenêtre. Binaire : `PROJEKT_BIN=<binaire compilé>`. Coordonnées en pixels de
l'écran 2560x1440.

| Fichier | Scénario | Recadrage |
| --- | --- | --- |
| `interface-graphe.webp` | copie de BEYOND MATTER (liaisons gardées, `start` du lecteur à 95 s), `wait 4`, `click 348 72` (aperçus « Tous en temps réel »), `wait 4`, `key Home`, `wait 3` | 1560x960+440+420 (graphe entier : départ, traînées, Beyond Matter, projecteur, lecteur Bliss) |
| `interface-noeud-musique.webp` | même capture | 340x480+1242+428 (le nœud Beyond Matter et ses paramètres p1 à p4 liés au lecteur audio) |
| `interface-beyond-matter.webp` | copie `climax` de BEYOND MATTER, `wait 6`, `key Home`, `wait 3`, `click-node Beyond Matter (lumière prismatique)`, `wait 3` | 2160x1080+400+300 (graphe et panneau de paramètres) |

Conversion : `-strip -quality 88` (90 pour le nœud), `-define webp:method=6`.

## Compositions de l'accueil

- « Piloté par la musique » : `rendu-beyond-matter-double.webp` avec `interface-noeud-musique.webp` en
  incrustation (prop `inset` de `Feature.astro`).
- « Construit avec Claude » : `interface-beyond-matter.webp` et une carte de conversation en HTML
  (`slot="overlay"`). Le texte est fictif et court ; les noms d'outils (`create_shader`,
  `bind_modulation`, `snapshot_at`) sont ceux du serveur MCP de Projekt.
- « Prêt pour la scène » : `rendu-beyond-matter.webp` en plein cadre, texte sur un voile.

## Image de partage

L'image de partage (1200x630 et 1200x1200) est générée par `site/scripts/render-brand.mjs` à partir de
`site/design/share/og.html` (qui prend `interface-graphe.webp` en fond) ; elle est dans `site/public/share/`.
