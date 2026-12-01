# Images de la documentation : provenance

Toutes les images de ce dossier viennent des exemples `examples/v3` du dépôt, rendues ou capturées avec la
version de Projekt de ce commit (le binaire de l'archive `0.3.1` installée ne lit plus les exemples : les
paramètres texte s'écrivent `Text` dans le format actuel). Elles sont optimisées en WebP, sauf `og-draft.png`.

## Rendus (sans fenêtre)

Commande de base : `projekt --snapshot <projet> <sortie.png> --snapshot-position <noires>`
(`--snapshot-position` arrête le transport Ableton simulé à cette position, en noires). Le rendu prend la
résolution du projet (champ `resolution`). Pour les images 1920x1080 et 3840x2160, cette résolution a été
réglée dans une copie du dossier de l'exemple (le dépôt n'est pas modifié). Lancer avec
`PROJEKT_MCP=0 PROJEKT_MISE_A_JOUR=0` et des dossiers `XDG_*` temporaires, pour ne toucher ni au serveur MCP
ni à la configuration de l'utilisateur.

| Fichier | Projet (`examples/v3/`) | Instant (noires) | Résolution |
| --- | --- | --- | --- |
| `rendu-deus-ex-solaris-crane.webp` (`-960`) | `deus-ex-solaris.projekt` | 128 | 1920x1080 |
| `rendu-deus-ex-solaris-24.webp` (`-960`) | `deus-ex-solaris.projekt` | 24 | 1920x1080 |
| `rendu-voyage.webp` (`-960`) | `voyage.projekt` | 32 | 1920x1080 |
| `rendu-systeme-solaire-3d.webp` (`-960`) | `systeme-solaire-3d.projekt` | 320 | 1920x1080 |
| `rendu-systeme-solaire-3d-2.webp` (`-960`) | `systeme-solaire-3d.projekt` | 640 | 1920x1080 |
| `rendu-scene-3d-audio.webp` (`-960`) | `scene-3d-audio.projekt` | 0 | 1920x1080 |
| `rendu-retroaction.webp` (`-960`) | `retroaction.projekt` | 16 | 1920x1080 |
| `rendu-glsl.webp` (`-960`) | `glsl.projekt` | 120 | 1920x1080 |
| `rendu-4k-deus-ex-solaris-crane.webp` (`-1920`) | `deus-ex-solaris.projekt` | 128 | 3840x2160 |
| `rendu-4k-systeme-solaire-3d.webp` (`-1920`) | `systeme-solaire-3d.projekt` | 320 | 3840x2160 |
| `rendu-4k-glsl.webp` (`-1920`) | `glsl.projekt` | 120 | 3840x2160 |

Les versions `-960` et `-1920` sont les versions réduites (largeur en pixels). Les images 4K servent d'accroche.

L'exemple `soleil.projekt` (et les exemples `deus-ex-solaris`, `voyage`, `systeme-solaire-3d` qui lisent la
vidéo du Soleil) n'a pas été rendu avec sa vidéo : `examples/v3/media/soleil.mp4` n'est pas dans le dépôt.
Les images tirées de ces projets reposent sur le repli sans vidéo (le nœud « Soleil (vidéo) » est en erreur,
cela n'apparaît pas dans le rendu). `systeme-solaire-3d` lit aussi `media/musique.mp3`, absent, sans effet sur
ces instants.

## Captures de l'interface (Xvfb, 2560x1440)

Les captures sont prises sur un serveur X privé (Xvfb), jamais sur l'écran de l'utilisateur, avec le banc
d'essai (`docs/gui-test.md`) : `xvfb-run -a -s "-screen 0 2560x1440x24"` au lieu du 1600x900 du script, et la
fenêtre redimensionnée à 2560x1440 (`xdotool windowsize`) après son ouverture. Le projet est copié dans un
dossier temporaire par le banc. Chaque image est la capture de l'étape indiquée.

| Fichier | Projet | Étapes du scénario |
| --- | --- | --- |
| `interface-editeur-voyage.webp` (`-1280`) | `voyage.projekt` | attendre 4 s, `key Home` (tout cadrer), attendre 2 s |
| `interface-panneau-modulation.webp` (`-1280`) | `voyage.projekt` | comme ci-dessus, puis clic sur le nœud « Voyage (système solaire) », attendre 2 s |
| `interface-visionneuse.webp` (`-1280`) | `voyage.projekt` | comme ci-dessus, clic sur le nœud « Voyage (système solaire) », puis clic sur l'onglet « Visionneuse » (371, 93), attendre 3 s |
| `interface-performance.webp` (`-1280`) | `voyage.projekt` | comme ci-dessus, puis clic sur la barre d'état « GPU … · sortie … » (640, 1426), attendre 3 s |
| `interface-son-a-analyser.webp` (`-1280`) | `scripts/gui-test/params-audio-source.projekt` | scénario `scripts/gui-test/params-audio-source.scenario`, étape « Son à analyser » ouverte sur « Analyse audio (sortie système) » |

Les coordonnées (en pixels de l'écran 2560x1440) sont celles de la fenêtre maximisée, sans barre de titre.

## Image de partage

`og-draft.png` (1200x630) : provisoire, sans logo (il viendra plus tard). C'est le rendu
`rendu-4k-deus-ex-solaris-crane` (projet `deus-ex-solaris.projekt`, instant 128) recadré au centre
(`convert ... -resize 1200x630^ -gravity center -extent 1200x630`).

## Refaire une image

1. Compiler le binaire du dépôt : `cargo build --release -p projekt-app`.
2. Rendu : `projekt --snapshot examples/v3/<projet>.projekt sortie.png --snapshot-position <instant>`.
   Pour une autre résolution, régler `resolution` dans une copie du dossier de l'exemple.
3. Conversion : `convert sortie.png -strip -quality 82 -define webp:method=6 sortie.webp`
   (4K : qualité 80 ; version réduite : `-resize 960x` ou `-resize 1920x`).
4. Capture : `xvfb-run -a -s "-screen 0 2560x1440x24" env PROJEKT_GUI_TEST_XVFB=1 sh scripts/gui-test.sh <scénario>`
   avec un scénario qui commence par `project examples/v3/voyage.projekt` (la fenêtre reste à 1400x860 sans
   le `xdotool windowsize`, à ajouter après l'ouverture de la fenêtre pour retrouver le format ci-dessus).
