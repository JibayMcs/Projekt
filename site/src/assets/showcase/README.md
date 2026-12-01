# Images de l'accueil : provenance

Toutes les images de ce dossier sont des rendus ou des captures réels de Projekt (binaire compilé depuis
ce dépôt, `cargo build --release -p projekt-app`), optimisés en WebP. Une seule source par image : les
tailles servies (480 à 2560 px de large) sont produites au build par le composant `<Image>` d'Astro
(`widths` / `sizes` dans `src/pages/index.astro` et `src/components/home/Feature.astro`). Poids total du
dossier : environ 0,6 Mo.

## Médias utilisés

- Vidéo du Soleil : `examples/v3/media/soleil.mp4` n'est pas versionné. Pour ces rendus, il est lié depuis
  le cache local (lecture seule) : `ln -s ~/.cache/projekt/media/soleil.mp4 examples/v3/media/soleil.mp4`
  (le dossier `media/` est ignoré par git, voir `examples/v3/media/LISEZMOI.md`). Aucun rendu ne repose
  sur le fond de repli orangé.
- BEYOND MATTER : `beyond-matter.projekt`, `beyond-matter.wgsl` et `bliss.wav` du projet musical
  (dossier `09-beyond-matter/visuel/projekt`, lecture seule) ont été copiés dans un dossier temporaire
  avant rendu. En mode `--snapshot`, le lecteur audio n'analyse pas `bliss.wav` : les paramètres liés au
  son (p1 à p4) restent à 0 et l'image est noire. Dans la copie, les liaisons (`bindings`) du nœud
  « Beyond Matter (lumière prismatique) » sont retirées et les paramètres figés sur un instant fort :
  - `climax` : p1 1.0, p2 0.8, p3 0.7, p4 0.9, p8 1.0 (rayons et croix ouverts) ;
  - `dechirure` : p1 1.0, p2 0.7, p3 0.6, p4 0.8, p7 0.6, p8 0.5 (plaques verticales du riser).

## Rendus (sans fenêtre)

Commande : `projekt --no-mcp --no-update --snapshot <projet> <sortie.png> --snapshot-position <noires>`,
avec `PROJEKT_MCP=0 PROJEKT_UPDATE=0` et des dossiers `XDG_*` temporaires (ni serveur MCP, ni
configuration de l'utilisateur touchés). La résolution (`resolution` du projet) est réglée à 1920x1080 ou
3840x2160 dans une copie du dossier de l'exemple ; le dépôt n'est pas modifié.

| Fichier | Projet | Instant (noires) | Rendu | Traitement |
| --- | --- | --- | --- | --- |
| `rendu-deus-ex-solaris-crane.webp` | `examples/v3/deus-ex-solaris.projekt` | 128 | 3840x2160 | recadré au centre 3000x1688 (bords du cadre penché retirés), réduit à 1920 |
| `rendu-deus-ex-solaris-32.webp` | `examples/v3/deus-ex-solaris.projekt` | 32 | 3840x2160 | idem, réduit à 1600 |
| `rendu-deus-ex-solaris-live.webp` | `examples/v3/deus-ex-solaris-live.projekt` | 128 | 3840x2160 | réduit à 1600 |
| `rendu-soleil.webp` | `examples/v3/soleil.projekt` | 16 | 3840x2160 | réduit à 1600 |
| `rendu-voyage.webp` | `examples/v3/voyage.projekt` | 96 | 3840x2160 | réduit à 2560 |
| `rendu-beyond-matter.webp` | copie de `beyond-matter.projekt`, variante `climax` | 133 | 3840x2160 | réduit à 2560 |
| `rendu-beyond-matter-dechirure.webp` | copie de `beyond-matter.projekt`, variante `dechirure` | 133 | 1920x1080 | réduit à 1600 |
| `rendu-retroaction.webp` | `examples/v3/retroaction.projekt` | 48 | 1920x1080 | réduit à 1600 |
| `rendu-glsl.webp` | `examples/v3/glsl.projekt` | 120 | 1920x1080 | réduit à 1600 |

Le crâne de Deus Ex Solaris est visible à plusieurs instants (32, 96, 128) ; 128 est le plus net.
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
| `interface-graphe.webp` | `project examples/v3/deus-ex-solaris.projekt`, `wait 6`, `key Home`, `wait 3`, `zoom-to 0.8 500 900`, `wait 2` | 1500x900+390+320 (partie gauche du graphe : sources, analyses audio, Deus Ex Solaris) |
| `interface-noeud-musique.webp` | même projet, `wait 6`, `key Home`, `wait 3`, `zoom-to 1.1 1000 760`, `wait 3` | 330x560+528+432 (le nœud Deus Ex Solaris et ses paramètres liés à la musique) |
| `interface-beyond-matter.webp` | copie `climax` de BEYOND MATTER, `wait 6`, `key Home`, `wait 3`, `click-node Beyond Matter (lumière prismatique)`, `wait 3` | 2160x1080+400+300 (graphe et panneau de paramètres) |

Conversion : `-strip -quality 88` (90 pour le nœud), `-define webp:method=6`.

## Compositions de l'accueil

- « Piloté par la musique » : `rendu-deus-ex-solaris-32.webp` avec `interface-noeud-musique.webp` en
  incrustation (prop `inset` de `Feature.astro`).
- « Construit avec Claude » : `interface-beyond-matter.webp` et une carte de conversation en HTML
  (`slot="overlay"`). Le texte est fictif et court ; les noms d'outils (`create_shader`,
  `bind_modulation`, `snapshot_at`) sont ceux du serveur MCP de Projekt.
- « Prêt pour la scène » : `rendu-beyond-matter.webp` en plein cadre, texte sur un voile.

## Image de partage

L'image de partage (1200x630 et 1200x1200) est générée par `site/scripts/render-brand.mjs` à partir de
`site/design/share/og.html` (qui prend `interface-graphe.webp` en fond) ; elle est dans `site/public/share/`.
