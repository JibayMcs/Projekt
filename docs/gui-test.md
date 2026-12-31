# Banc d'essai visuel de l'éditeur

`scripts/gui-test.sh` lance Projekt sous un serveur X privé (Xvfb), joue un scénario avec
xdotool et enregistre une capture PNG après chaque étape. Il sert à vérifier l'éditeur de nœuds
sans toucher à l'écran de l'utilisateur ni à sa session réelle.

## Utilisation

```sh
sh scripts/gui-test.sh scripts/gui-test/component.scenario
sh scripts/gui-test.sh scripts/gui-test/zoom.scenario /tmp/zoom
```

Le second argument est le dossier de sortie (par défaut `target/gui-test/<nom du scénario>`).
Il reçoit :

- une capture par étape, `NN-<étape>.png` (`00-initial.png` avant la première action) ;
- à côté de chaque capture, `NN-<étape>.defects.json` (défauts relevés par le détecteur dans
  l'image capturée, voir « Détecteur ») et `NN-<étape>.texts.json` (textes visibles : de quoi
  écrire un scénario, `python3 -I scripts/gui-test/painted.py list <fichier>`) ;
- `report.txt` : une ligne par étape, avec les nœuds relevés, les échecs et le résumé du
  détecteur (nombre de défauts, puis une ligne par défaut) ;
- `projekt.log` : la sortie de Projekt.

Le script se termine par le code 0 si toutes les vérifications passent, 1 sinon, 2 si
l'environnement ou le scénario est incorrect. Les défauts du détecteur ne changent pas ce code
(ils sont au rapport) : c'est `scripts/ui-audit.sh` qui les compte. Les captures sont prises même après un échec, pour
diagnostiquer.

### Prérequis

- `xvfb-run` et `xdotool` (paquets `xvfb` et `xdotool`), `import` (ImageMagick), `python3`.
- Le binaire : `cargo build --release -p projekt-app`. Le script cherche
  `$CARGO_TARGET_DIR/release/projekt`, puis `target/release/projekt`. `PROJEKT_BIN` le remplace.

## Sécurité

- Le script se relance lui-même sous `xvfb-run -a -s "-screen 0 <L>x<H>x24"` (taille donnée par
  `PROJEKT_GUI_TEST_SCREEN`, 1600x900 par défaut) : la fenêtre s'ouvre sur un serveur X privé,
  jamais sur l'écran courant. La fenêtre de Projekt est placée en 0,0 et redimensionnée à la
  taille de l'écran d'essai (`xdotool windowsize`) : elle le remplit entièrement. `WAYLAND_DISPLAY` est retiré et
  `WINIT_UNIX_BACKEND=x11` impose X11.
- Le scénario travaille sur une **copie** du dossier du projet (dans un dossier temporaire). Le
  projet d'origine n'est jamais modifié.
- L'enregistrement automatique (autosave) écrit dans le dossier temporaire : `XDG_CONFIG_HOME`,
  `XDG_DATA_HOME` et `XDG_CACHE_HOME` pointent vers `$TMPDIR`. La session réelle de l'utilisateur
  (`~/.config/projekt/autosave.projekt`) n'est pas touchée.
- `PROJEKT_MCP=0` et `--no-mcp` : aucun serveur MCP n'est démarré. Le banc fixe en plus
  `PROJEKT_MCP_PORT=47921` et `PROJEKT_LINK_PORT=47920` : les ports 47810 (Projekt Link) et 47811
  (MCP) de la session réelle ne sont jamais utilisés.
- Le dossier temporaire est supprimé à la fin, y compris après une interruption.

## Format du scénario

Un fichier texte d'extension `.scenario`, une action par ligne. Les lignes vides et celles commençant par `#` sont
ignorées. La première ligne utile doit être la directive `project` (chemin relatif à la racine du dépôt).
Les noms de nœuds s'écrivent en clair, espaces et parenthèses compris.

| Action | Effet |
| --- | --- |
| `project <chemin>` | Projet ouvert (copié dans le dossier temporaire). Obligatoire, en premier |
| `wait <secondes>` | Pause |
| `move <x> <y>` | Déplace la souris (coordonnées dans la fenêtre, en pixels ; voir « Coordonnées ») |
| `click <x> <y>` / `double-click <x> <y>` | Clic gauche, simple ou double |
| `click-node <nom>` / `double-click-node <nom>` | Idem, au centre de l'en-tête du nœud |
| `shift-click-node <nom>` | Maj+clic au centre de l'en-tête du nœud : le sélectionne (un clic simple ne sélectionne pas, c'est Maj+clic ou Maj+glisser dans l'éditeur) |
| `shift-drag <x1> <y1> <x2> <y2>` | Maj+glisser du point 1 au point 2 : sélection par rectangle (les nœuds touchés sont sélectionnés) |
| `right-click <x> <y>` | Clic droit (sur le fond, un clic seul ne fait rien ; un glissé trace un rectangle de sélection) |
| `zoom-to <zoom> <x> <y>` | Ctrl+molette à `x,y` jusqu'à ce que le zoom de la vue (champ `zoom` du fichier de positions) soit à 25 % de la valeur donnée. Un cran de molette change le zoom d'un facteur d'environ 1,5 : la valeur atteinte est notée au rapport |
| `wheel <x> <y> <n>` | Ctrl+molette à `x,y`, `n` crans (positif : zoom avant, négatif : arrière) |
| `zoom-node <nom> \| <facteur>` | Zoome (ou dézoome si facteur < 1) sur le nœud, à la molette, jusqu'à ce que sa largeur atteigne `facteur` fois sa largeur au début de l'étape. Limite : 40 crans |
| `drag <x1> <y1> <x2> <y2>` | Glisser (bouton gauche) du point 1 au point 2, par exemple d'une ligne de la bibliothèque vers l'éditeur |
| `drop <chemin...>` | Dépôt de fichiers (chemins relatifs à la racine du dépôt) au point où se trouve la souris : le serveur X privé ne sait pas simuler un glisser-déposer du gestionnaire de fichiers, l'application lit `<positions>.json.drop` (voir `Positions::drop_request`) |
| `key <combinaison>` | Touche ou combinaison xdotool (`ctrl+a`, `Home`, `F`) |
| `type <texte>` | Tape le texte tel quel (champ de recherche, recherche Tab) |
| `scroll <x> <y> <n>` | Molette sans Ctrl à `x,y`, `n` crans vers le bas (négatif : vers le haut) : fait défiler un panneau |
| `click-text <texte>` | Clic au centre d'un texte visible (fichier des textes du détecteur), attendu 20 s au plus. Correspondance exacte, sinon début du texte, sinon texte contenu ; parmi plusieurs, celui de la couche du dessus. `<texte> \| N` prend le N-ième en partant d'en haut à gauche (`\| 1` : la barre de menus plutôt qu'un nœud du même nom), `\| -1` le dernier (en bas à droite). `U+E3B4` désigne ce caractère (icône Phosphor d'un bouton) |
| `double-click-text` / `right-click-text` / `move-text <texte>` | Idem : double-clic, clic droit, survol |
| `wait-text <texte>` / `check-text <texte>` | Attend le texte (20 s au plus), ou le vérifie (2 s) : échec s'il n'est pas visible. Sert à prouver qu'un scénario a atteint son écran |
| `check-no-text <texte>` | Échec si le texte est visible |
| `click-audio-source` | Clic au centre de la liste « Son à analyser » du panneau (nœud `audio.analysis`), relevée par l'aide d'essai (attend 20 s au plus). Ouvre la liste, qui se capture |
| `wait-node <nom>` | Attend (20 s au plus) que le nœud soit relevé dans l'éditeur |
| `click-body <nom>` / `click-tree <nom>` | Clic dans le corps (aperçu) du nœud, ou sur sa ligne de l'arborescence |
| `click-up` | Clic sur le bouton flottant « Remonter » |
| `click-ableton` | Clic sur l'état Ableton de la barre d'outils, repéré par son rectangle (son texte suit l'état de Projekt Link : « en attente », « port occupé »...) |
| `check-panel <nom>` / `check-level <nom>` | Échec si le panneau de paramètres ne montre pas ce nœud, ou si l'éditeur n'affiche pas ce composant (« Projet » pour la racine) |
| `check-node <nom>` | Échec si le nœud est absent de l'éditeur ou hors de sa zone visible. Sinon, note sa position et sa largeur |

### Coordonnées

Une coordonnée est un nombre de pixels ou une expression arithmétique de `W` et `H`, la taille de
l'écran d'essai, sans espace : `click W-60 H/2`, `move W/2 H-40`. Un même scénario reste ainsi
valable à 1600x900 et à 1280x720. Mieux encore : viser un texte (`click-text`) ou un nœud
(`click-node`) plutôt qu'une position.

Le zoom de l'éditeur se fait à la molette avec Ctrl (sans Ctrl, la molette fait défiler la vue).
Le script donne le focus clavier à la fenêtre d'essai, faute de gestionnaire de fenêtres.

### Variables du script

| Variable | Défaut | Rôle |
| --- | --- | --- |
| `PROJEKT_BIN` | `$CARGO_TARGET_DIR/release/projekt` | Binaire à lancer |
| `PROJEKT_GUI_TEST_SCREEN` | `1600x900` | Taille de l'écran Xvfb (`LxH`), donc de la fenêtre de Projekt |
| `PROJEKT_GUI_TEST_PAUSE` | `0.6` | Pause (s) après chaque action, avant la capture |
| `PROJEKT_GUI_TEST_DELAY` | `20` | Délai (s) d'attente de la fenêtre, des positions et d'un nœud |

## Aides d'essai de l'application

Les aides sont dans `crates/projekt-app/src/gui_test.rs`. Elles ne sont actives que si la variable
`PROJEKT_GUI_TEST` vaut `1`. Sans elle, rien n'est écrit et l'éditeur se comporte comme d'habitude.

- `PROJEKT_GUI_TEST=1` : active les aides.
- `PROJEKT_GUI_TEST_POSITIONS=<fichier>` : fichier JSON réécrit (écriture atomique) à chaque image
  où son contenu change, pendant que l'onglet Éditeur est affiché :

```json
{
  "scale": 1.0,
  "zoom": 1.0,
  "area": { "x": 8.0, "y": 56.0, "width": 1144.0, "height": 771.0 },
  "nodes": [
    { "id": 5, "name": "Bruit de repli", "rect": { "x": 40.0, "y": 240.0, "width": 84.0, "height": 18.0 } }
  ]
}
```

`zoom` est le zoom de la vue (pixels d'écran par unité du graphe, entre 0,2 et 3). Les rectangles sont en points egui, relatifs à la fenêtre (`scale` donne les pixels par point).
`nodes` ne liste que les nœuds du niveau affiché (le composant courant). `rect` est la barre de
titre du nœud : c'est elle qui sert de cible aux actions `…-node`. Le fichier porte aussi `frames` (cadres
entiers des nœuds, cible de `click-body`), `tree` (lignes de l'arborescence, cible de `click-tree`), `panel`
(nœud affiché dans le panneau de paramètres), `level` (composant ouvert), `up_button` et `audio_source`
(rectangles du bouton « Remonter » et de la liste « Son à analyser »), tous au même format.

Pour lister les nœuds relevés à la main : `python3 -I scripts/gui-test/node.py <fichier>`.

### Détecteur de défauts d'affichage

Avec les mêmes variables, `gui_test::install_detector` (appelé au lancement, dans `app::launch`)
ajoute à egui un greffon (`egui::Plugin`) qui, à la fin de chaque image de la fenêtre principale,
lit toutes les formes peintes sur toutes les couches (`Context::graphics`, ordre des couches de
`Memory::layer_ids`, transformations de couche appliquées) et relève :

| Type | Défaut |
| --- | --- |
| `clipped` | un texte dont la boîte d'encre dépasse son rectangle de découpe : texte rogné |
| `overlap` | deux textes de la même couche dont les parties visibles se chevauchent de plus de 2 points sur les deux axes (deux lignes d'un même texte, ou un même texte peint deux fois au même endroit, ne comptent pas) |
| `offscreen` | un texte, ou des rectangles peints (un défaut par couche : leur union), qui sortent de la fenêtre là où leur découpe atteint le bord de la fenêtre |

Certains défauts sont **marqués** (`mark`) : probablement voulus, ils sont listés « check » au
rapport, à regarder, sans compter comme défauts :

- `scroll?` : texte coupé seulement en haut ou en bas, ce que fait une zone de défilement à ses
  lignes à moitié visibles. Le détecteur ne sait pas distinguer une `ScrollArea` d'une découpe
  fautive : il marque, il ne trie pas ;
- `canvas` : texte coupé par le bord d'un canevas déplaçable (l'éditeur de nœuds : couche de fond
  propre, ou couche transformée). Les chevauchements dans un canevas, eux, comptent ;
- `elided` : texte raccourci par sa mise en page (« … »).

Fichiers écrits à côté du fichier de positions `<nom>.json` (écriture atomique, seulement quand
le contenu change) :

- `<nom>.defects.json` : `{ "screen": rect, "defects": [ { "kind", "text", "other", "rect",
  "clip", "layer", "mark" } ] }`, défauts de la dernière image ;
- `<nom>.texts.json` : `{ "scale", "texts": [ { "text", "rect", "layer", "order" } ] }`, textes
  visibles (partie visible de chaque ligne), réécrit au plus 5 fois par seconde. Cible des actions
  `…-text`.

Les fonctions de détection (`clip_cut`, `overlap`, `leaves`, `cut_by_window`, `detect`) sont
pures et testées (`cargo test -p projekt-app --lib gui_test`). `scripts/gui-test/painted.py`
lit ces fichiers (`find`, `list`, `summary`, `audit`).

## Scénarios fournis

Sauf mention contraire, les scénarios utilisent `tests/fixtures/soleil.projekt`.

- `scripts/gui-test/points-render.scenario` (projet `points/points.projekt`) : importe un petit nuage
  de points PLY (`points/cloud.ply`) et un petit PLY 3DGS (`points/splats.ply`), chacun passé par
  décimation, bruit, coloration, balayage lidar (front fixe à 92 %) et placement, puis rendu 3D (caméra
  par défaut), écran CRT et sortie. Les captures de la visionneuse montrent le « Rendu 3D » (nœud
  torique en points à gauche, sphère de splats à droite, liseré du front de balayage en haut) puis le
  « CRT » (lignes de balayage, masque de phosphore). Ni l'un ni l'autre ne doit être noir. Les
  miniatures des nœuds de géométrie restent vides : leur aperçu ne dessine que des triangles.
  Les deux PLY sont régénérés par `python3 -I scripts/gui-test/points/generate.py`.
- `scripts/gui-test/hands.scenario` (projet `hands/hands.projekt`) : un **Leap Motion** en mode
  démonstration (aucun capteur ni service Ultraleap nécessaire), dont la sortie `skeleton` (fond
  noir opaque) alimente un **Flou** au rayon lié au canal `l_pinch`, puis un **Composite** en
  addition (le squelette net sur son halo) et la sortie écran. La dernière capture,
  `18-wait-2.png`, montre dans la visionneuse le squelette des deux mains (gauche bleue, droite
  orange) ; exemple dans `docs/gui-test/hands/squelette.png`. La pose dépend de l'instant de la
  boucle de démonstration (la main droite disparaît 0,5 s toutes les 8 s). Le scénario n'a pas de
  nœud **Sortie MIDI** : il créerait un vrai port ALSA sur la machine.
- `scripts/gui-test/points-drop.scenario` (projet vide) : dépose les deux PLY ; l'en-tête du fichier
  choisit « Import nuage de points » ou « Import Gaussian splats » (les nœuds portent le nom du
  fichier).

- `scripts/gui-test/component.scenario` : entre dans le composant « Source (Soleil ou repli) » par
  un double-clic sur son en-tête, puis vérifie que ses nœuds (Bruit de repli, Repli orangé,
  Soleil (vidéo), Vidéo sur le repli, mouvement) sont visibles dans l'éditeur. C'est la
  régression de l'éditeur noir, corrigée par 3e8d809. Le fil d'Ariane affiche « Projet › Source
  (Soleil ou repli) ». Le nœud « Soleil (vidéo) » porte une erreur ffmpeg (« No such file ») :
  c'est normal tant que la vidéo `tests/fixtures/media/soleil.mp4` manque (dossier ignoré par git).
- `scripts/gui-test/zoom-sharp.scenario` : captures à zoom 0,5, 1 (atteints à 25 % près) et 3, puis
  `Home`. C'est le scénario de netteté du texte (voir « Zoom net »).
- `scripts/gui-test/measure.scenario`, `measure-wheel.scenario`, `measure-branches.scenario` : zooms
  répétés pendant qu'on relève le coût par image (voir « Mesures »). `measure-wheel.scenario`
  n'utilise que des actions connues des anciennes versions du banc, pour comparer avant/après.
  `branches.projekt` est `soleil.projekt` plus 12 nœuds Bruit hors cadre et hors des sorties.
- `scripts/gui-test/zoom.scenario` : zoom x3 sur le nœud « Soleil en relief 3D » (largeur mesurée
  x3,1 après 5 crans).
- `scripts/gui-test/zoom-out.scenario` : zoom x3, puis dézoom jusqu'à environ la taille d'origine
  (x0,3 par rapport au zoom précédent).
- `scripts/gui-test/params-audio-source.scenario` (projet minimal `params-audio-source.projekt`,
  deux nœuds `audio.analysis`) : clique le nœud « Analyse audio (sortie système) », vérifie qu'il est
  dans le panneau, ouvre la liste « Son à analyser » (capture : groupes « Son joué par la machine »
  et « Entrées », mode Fichier, texte d'aide, vumètre). Puis le nœud « Analyse audio (carte externe) »,
  dont la sortie n'existe pas sur cette machine : la liste l'affiche « (indisponible) », et le nœud
  signale « aucun son capté » après quelques secondes sans son.

Exemple de sortie du scénario `component.scenario` : `target/gui-test/component/09-check-node-mouvement.png`
montre le composant ouvert avec ses nœuds.

## Limites

- Le zoom se mesure sur la largeur de la barre de titre : la mesure est fiable pour comparer deux
  instants, pas pour une valeur de zoom absolue.
- Les captures couvrent tout l'écran Xvfb (1600x900 par défaut), que la fenêtre de Projekt remplit.
- Le détecteur ne voit que la fenêtre principale : les fenêtres détachées (sortie projecteur,
  panneaux détachés, code détaché) sont d'autres viewports, non inspectés. Il ne voit pas non plus
  les défauts qui ne sont pas des textes (double bordure, mauvais alignement) : les captures se
  regardent.
- Le rendu passe par le GPU de la machine (Vulkan) si le pilote est disponible sous Xvfb, sinon
  par le logiciel. Les résultats de rendu peuvent différer d'une machine à l'autre.

## Audit de l'interface

`scripts/ui-audit.sh` joue tous les scénarios d'audit, zone par zone, à 1600x900 puis à 1280x720,
et compte les défauts du détecteur. Règles et jetons : `docs/dev/ui-audit/CHARTE.md` ; état de
départ : `docs/dev/ui-audit/ETAT-INITIAL.md`.

```sh
cargo build --release -p projekt-app
sh scripts/ui-audit.sh                 # toutes les zones
sh scripts/ui-audit.sh panels bars     # certaines zones
```

- Scénarios : `scripts/gui-test/audit/<zone>/*.scenario`, zones `panels`, `bars`, `node-editor`,
  `params`, `windows`, `viewer`.
- Captures : `target/ui-audit/<taille>/<zone>/<scénario>/` (mêmes fichiers que `gui-test.sh`, plus
  `run.log` et `status`, le code de sortie). Les dossiers des zones auditées sont vidés avant.
- Rapport : `target/ui-audit/report.txt` : un tableau par zone et taille (défauts, marqués,
  scénarios en échec), puis une ligne par scénario (étapes, échecs de vérification, défauts
  uniques sur toutes les étapes) et le détail de chaque défaut avec son étape.
- Code de sortie : 0 si aucun scénario n'échoue et si le détecteur ne trouve aucun défaut non
  marqué, 1 sinon, 2 si l'environnement ou les arguments sont faux.
- `PROJEKT_UI_AUDIT_SIZES` (`"1600x900 1280x720"`) et `PROJEKT_UI_AUDIT_OUTPUT`
  (`target/ui-audit`) remplacent les tailles et le dossier de sortie.

Les projets des scénarios : `tests/fixtures/*.projekt`, `examples/v3/*.projekt`, et dans
`scripts/gui-test/audit/fixtures/` des copies de `~/projekt-tests/test-0.15-live.projekt` et
`test-0.15-mapping.projekt`, plus `windows.projekt` (la démo et un nœud Sous-titres sur
`paroles.srt`).

| Zone | Scénario | Écrans |
| --- | --- | --- |
| panels | `panels-window` | fenêtre Panneaux (menu Vue) en jeu puis en édition (crayon) |
| panels | `performance-view` | vue de performance (F10) avec panneau, premier GO, pendant le fondu du second GO, retour |
| panels | `performance-empty` | vue de performance d'un projet sans panneau, confirmation, panneau de jeu créé |
| bars | `menus` | chaque menu ouvert, sous-menu Langue |
| bars | `toolbar-transport` | barre d'outils : transport Ableton, puis Lecteur audio, modes d'aperçu, pause |
| bars | `status-warnings` | barre d'état avec avertissements (nœud en erreur, Ableton en attente), panneau Performance |
| node-editor | `demo-zooms` | démo au zoom de départ, après F, zoom 0,5 et 2, Accueil |
| node-editor | `component-open` | soleil, composant ouvert depuis l'arborescence (fil d'Ariane, Remonter), retour |
| node-editor | `comments` | projet avec cadre et notes, note ajoutée |
| node-editor | `pendulums` | projet Ableton large, zoom sur un nœud à nombreux ports |
| params | `families` | 3D, matériau, audio, canaux, sortie |
| params | `texture-component` | texture modulée, transport Ableton, analyse audio (depuis l'arborescence), sélection multiple (Tout sélectionner) |
| params | `component-multi` | composant, texture, sélection multiple |
| params | `demo-shader` | textures de la démo, shader (paramètre de code) |
| params | `library-tree-search` | recherche de la bibliothèque, arborescence, clic sur une ligne |
| windows | `help-search` | aide (F1), recherche Tab avec une requête |
| windows | `cues-export` | Presets et cues, export vidéo |
| windows | `code-subtitles` | fenêtre de code d'un shader, éditeur de sous-titres |
| windows | `projectors-confirm-toasts` | assistant multi-projecteurs, toasts, confirmation de modifications non enregistrées |
| windows | `closing-question` | fermeture (Ctrl+Q) avec une scène modifiée, Annuler, puis scène et projet principal modifiés (projets dans `windows/closing/`) |
| windows | `depth-install` | nœud « Profondeur par IA » relié à une image, sans modèle : erreur, bouton « Installer le modèle » visible sous elle sans défiler, clic, fenêtre d'accord ouverte (rien n'est téléchargé ; projet dans `windows/depth-install/`) |
| windows | `calibration-camera` | calibrage par caméra de bout en bout, avec la caméra simulée du mode d'essai (`calibration/bench.rs`) : cadrage, Échap, mesure, mire, fichier, relecture |
| windows | `calibration-phone` | calibrage par téléphone : QR code, avertissement de clignotement, arrêt par Échap. Le réseau de la machine n'est jamais modifié |
| windows | `calibration-file` | calibrage par fichier vidéo simulé (`windows/calibration/film-1280x720.mp4`) : réussi à 1280x720, incomplet avec conseils à 1600x900, l'écran choisi n'étant pas celui du film |
| viewer | `viewer-modes` | visionneuse vide puis avec la sortie, chaque mode d'aperçu |
| viewer | `mapping` | mode mapping sur la visionneuse, mire (G), surface suivante (Tab) |
| viewer | `framing` | fenêtre Cadrage d'un rendu 3D |
| viewer | `projector-align` | calage 3D d'un cube de bout en bout : sommets, croix, erreur, fil de fer, point suspect, annulation |

Chaque scénario vérifie qu'il atteint son écran (`check-panel`, `check-level`, `check-text`) ; les
captures le montrent.

## Zoom net et fluide

### Texte net à tous les zooms

egui-snarl zoomait avec `set_transform_layer` : texte et nœuds étaient rastérisés à l'échelle 1
puis agrandis, donc pixellisés dès que le zoom dépassait 1. L'éditeur active maintenant
`SnarlStyle::crisp_magnified_text` (`view::style_editor`) : le style (polices, marges, épaisseurs)
est mis à l'échelle maximale (3) puis la scène est réduite, si bien que le texte est rastérisé à la
taille du zoom maximal et seulement réduit en deçà. La plage de zoom est de 0,2 à 3.

Conséquence : les nœuds sont dessinés 3 fois plus grands dans le repère interne de l'éditeur. Pour
garder des positions cohérentes :

- `sync::SCALE_EDITOR` (3) : les positions de nœuds du miroir egui-snarl valent 3 fois celles du
  graphe (`reconcilier` multiplie, `deplacements` divise) ; le graphe, les commandes, le fichier
  projet, le presse-papiers et le MCP restent dans les unités du graphe.
- `Vue::current_transform` absorbe le facteur : `Vue::transform` (donc `App::transform`) va du
  repère du graphe vers l'écran, avec le zoom affiché comme échelle. Cadrage (F, Home), cible de
  vue, commentaires et cadres (`comments.rs`), position de la souris pour le menu d'ajout, la
  recherche Tab, le collage et l'import n'ont pas changé : ils n'ont pas à connaître le facteur.
- Le menu d'ajout reçoit une position dans le repère interne : elle est divisée par 3 avant de
  créer le nœud ou le commentaire.
- Les tailles fixes dessinées dans les corps de nœud (miniatures, courbes, contours d'erreur) sont
  multipliées par 3 (`THUMBNAIL * SCALE_EDITOR`).

Captures (`scripts/gui-test/zoom-sharp.scenario`, projet `tests/fixtures/soleil.projekt`) : le texte et les
broches sont nets à 3 (`docs/gui-test/zoom-3.png`) et à 0,85 (`zoom-1.png`) ; à 0,54
(`zoom-0.5.png`) le texte est réduit, donc petit, sans flou d'agrandissement. Le cadre créé par le
menu « Ajouter un cadre » à zoom 2 apparaît exactement à l'emplacement du menu : le menu d'ajout
est aligné.

### Zoom animé

`view::AnimationView` : la molette et le pavé tactile (pincement) fixent une vue cible ; la vue
affichée s'en approche de façon exponentielle (échelle géométrique, point sous le curseur fixe), et
les crans successifs s'additionnent sur la cible. Le glisser (déplacement de la vue) n'est jamais
retardé. Le cadrage (F, Home) est animé de la même façon. La sensibilité de la molette est
ramenée de 1/200 à 1/350 (un cran vaut environ x1,5). Voir les tests `view::tests_animation`.

### Aperçus

- Les aperçus des nœuds de l'éditeur ne montrent plus la texture pleine résolution : une passe GPU
  de réduction (filtre en boîte, jusqu'à 8x8 échantillons) la ramène à une largeur en puissance de
  deux, au moins égale à la largeur affichée à l'écran (`Previews::reduce`). Aucune lecture GPU vers
  CPU. La visionneuse, le panneau de paramètres et les fenêtres de sortie gardent la texture
  d'origine.
- Seuls sont évalués à chaque image : les nœuds `output.screen` (avec leurs dépendances, donc la
  sortie projecteur reste à pleine cadence) et les nœuds sans sortie Texture (valeurs, canaux). Les
  autres nœuds ne sont évalués, et leur miniature réduite, que s'ils sont visibles dans l'éditeur
  (ou sélectionnés), à 30 i/s au plus, sauf changement du graphe, de la zone visible ou de la
  taille de miniature (mise à jour immédiate).

## Mesures

`PROJEKT_PROFILE=1` : une ligne par seconde sur la sortie d'erreur (`projekt.log` sous le banc) avec
la cadence, le coût CPU moyen par image de l'évaluation du moteur, des aperçus et de l'éditeur de
nœuds, l'image entière, et le nombre de nœuds recalculés par image. `PROJEKT_PROFILE=gpu` attend en
plus la fin du travail GPU avant et après l'évaluation (le coût GPU est alors compté dans
l'évaluation). `PROJEKT_PREVIEWS=all` rétablit l'ancien comportement d'évaluation (tout évaluer à
chaque image, textures pleine résolution) pour comparer.

Conditions : Xvfb 1600x900, GPU NVIDIA RTX 4070 Laptop (Vulkan), machine partagée avec d'autres
agents (mesures bruitées), cadence plafonnée vers 20 à 26 i/s dans ce banc : la cadence affichée
n'y est pas comparable à celle d'une vraie fenêtre (270 i/s au repos). Médianes sur 2 passages.

| Scénario | Version | Éditeur (ms CPU) | Évaluation (ms CPU) | Image (ms CPU) | Nœuds recalculés/image |
| --- | --- | --- | --- | --- | --- |
| `measure-wheel.scenario` (soleil, zooms molette) | avant (commit c410b0c + mesure) | 0,33 | 0,62 | 1,08 | 27 |
| idem | après | 0,33 | 0,77 | 1,19 | 18 |
| `measure-branches.scenario` (+12 nœuds hors cadre, `PROJEKT_PROFILE=gpu`) | `PROJEKT_PREVIEWS=all` | 0,89 | 24,9 (GPU compris) | 26,2 | 30 |
| idem | après | 0,95 | 24,6 (GPU compris) | 25,8 | 18 |

Lecture :

- Dans `soleil.projekt`, tous les nœuds Texture alimentent la sortie projecteur : ils doivent être
  évalués à chaque image, il n'y a rien à retirer. Les nœuds comptés passent de 27 à 18 parce que
  les nœuds structurels (composants, ports) ne sont plus demandés. Le coût CPU de l'éditeur est
  inchangé malgré le dessin à l'échelle 3 (0,33 ms). L'évaluation coûte un peu plus de CPU (0,15
  ms) à ce rythme de 26 i/s, car chaque image est alors « due » pour les aperçus (période de 33 ms
  dépassée à chaque image) : la passe de réduction est encodée à chaque image. À 270 i/s elle ne l'est
  qu'une image sur neuf.
- Dans un graphe avec des branches hors des sorties, les nœuds hors de la zone visible ne sont plus
  recalculés (30 contre 18 par image). Leur coût GPU n'apparaît pas dans cette mesure car le
  nœud Bruit est très léger devant la chaîne du soleil (relief 3D, particules, datamosh), qui
  représente à elle seule environ 23 ms GPU dans ce banc.
- Je n'ai pas pu reproduire la chute de 270 à 70 i/s à l'interaction : sous Xvfb la cadence est
  plafonnée par la présentation, et le coût CPU de l'éditeur reste sous 1 ms. Ce qui reste coûteux
  est le calcul GPU de la chaîne de sortie, à pleine cadence par exigence (sortie projecteur), et,
  côté CPU du moteur, le calcul de la signature de chaque nœud à chaque image
  (`format!("{:?}", params)` dans `Engine::evaluate`, hors du périmètre de cette tâche).

## Apparence de l'éditeur (palette, catégories, ports)

La palette et les réglages visuels sont définis dans `crates/projekt-app/src/theme.rs` (couleurs de
catégorie et de type de port, visuels egui, tailles de police). Scénarios de capture :
`scripts/gui-test/look-{sun,demo,ableton-pendulums}.scenario` (vue cadrée puis zoom 1),
`look-panel.scenario` (panneau d'un nœud modulé) et `look-component.scenario` (fil
d'Ariane, nœud en erreur). Captures avant / après dans `docs/captures/apparence/`.

## Modes d'aperçu et pause de l'animation

La barre sous les onglets règle le mode d'aperçu des nœuds ; le choix est mémorisé dans la
configuration (`apercu.txt` dans le dossier de configuration de Projekt). Par défaut : « Au survol ».

| Mode | Calculé à chaque image | Aperçus animés (cadence 30 i/s) |
| --- | --- | --- |
| Tous en temps réel (`tous`) | tous les nœuds | tous les aperçus visibles |
| Sortie seule (`sortie`) | sorties (et leurs dépendances), visionneuse | sorties, nœuds épinglés |
| Au survol (`survol`) | sorties | sorties, nœud survolé, sélection, épinglés |
| Figés (`fige`) | sorties | épinglés |

- Un aperçu non animé garde sa dernière image. Un aperçu sans image encore (premier affichage) est
  calculé jusqu'à l'avoir (10 s au plus s'il attend des données), puis plus tant que le graphe ne
  change pas. En Figés, aucune miniature ne bouge hors des épinglées, y compris celles des sorties.
- Épingle : la case « Aperçu en temps réel » du panneau de paramètres garde un nœud animé dans les
  modes Sortie seule et Figés (session seulement, non sauvegardée).
- Pause (bouton « Pause » ou Espace) : le temps du projet est gelé ; les nœuds temporels ne changent
  plus et la sortie reste affichée. Le temps repart là où il s'était arrêté à la reprise.
- Variable `PROJEKT_PREVIEW=all|output|hover|frozen` : mode de la session, sans rien mémoriser.
- MCP : outil `set_preview_mode` (`mode`, `pause`, les deux facultatifs ; sans paramètre, il lit le réglage).

Le moteur ne calcule que la fermeture des nœuds demandés (`Engine::evaluate`) : un nœud qui ne tire
aucune sortie, n'est pas visionné et n'est pas animé n'est pas calculé.

### Captures

`scripts/gui-test/preview-modes.scenario` (soleil, un clic par mode, puis pause). Captures dans
`docs/gui-test/preview-modes/` : `tous.png`, `sortie.png`, `fige.png`, `survol.png`, `pause.png`, et
`barre-outils.png` (les cinq états de la barre, recadrés).

### Mesure du coût par image

Mesure avec `PROJEKT_PROFILE=1` (médiane des images après les deux premières secondes), scénario sans
interaction de 12 s, Xvfb, machine partagée (mesures bruitées, les écarts de quelques dixièmes de
ms ne sont pas significatifs).

`tests/fixtures/soleil.projekt` (deux passages par mode) :

| Mode | Évaluation (ms CPU) | Image (ms CPU) | Nœuds recalculés/image |
| --- | --- | --- | --- |
| Tous | 0,93 à 0,96 | 1,44 à 1,48 | 18 |
| Sortie seule | 0,84 à 0,90 | 1,41 à 1,45 | 18 |
| Au survol (rien survolé) | 0,78 à 0,94 | 1,27 à 1,49 | 18 |
| Figés | 0,76 à 0,83 | 1,23 à 1,34 | 18 |
| Ancien (`PROJEKT_PREVIEWS=all`) | 0,68 à 0,80 | 1,19 à 1,35 | 18 |
| Pause (mode Tous) | 0,43 à 0,55 | 0,92 à 1,06 | 0 |

Lecture : dans `soleil.projekt` la sortie projecteur tire les 18 nœuds Texture, donc les modes ne
retirent rien au calcul : l'écart est dans le bruit. Le gain porte sur les graphes avec des branches
hors des sorties.

`scripts/gui-test/branches.projekt` (soleil plus 12 nœuds Bruit hors sorties), `PROJEKT_PROFILE=gpu`
(le coût GPU est compté dans l'évaluation), un passage par mode :

| Mode | Évaluation GPU compris (ms) | Image (ms) | Nœuds recalculés/image |
| --- | --- | --- | --- |
| Tous | 97,8 | 98,6 | 30 |
| Sortie seule | 79,4 | 80,4 | 18 |
| Figés | 62,5 | 63,8 | 18 |
| Ancien (`PROJEKT_PREVIEWS=all`) | 65,0 | 66,4 | 30 |

Lecture : Sortie seule et Figés ne calculent plus les 12 branches (18 au lieu de 30) : environ 20 %
de coût en moins en Sortie seule, environ 35 % en Figés, par rapport à Tous. Le mode Tous n'est pas
plus lent que l'ancien comportement sur ce scénario, en revanche : l'écart Tous/ancien est attribué
au bruit de la machine partagée, non vérifié.

Pause : avec le mode Tous, la pause ramène le calcul à 0 nœud par image (0,45 ms au lieu de 0,95 ms
d'évaluation). Limite : quand une liaison Projekt Link est active, l'état Ableton est envoyé à chaque
image et les nœuds temporels sont recalculés malgré la pause (l'état lui-même évolue).

## Coût GPU réel : total et par nœud

Projekt mesure le vrai temps GPU avec les requêtes de temps de wgpu (`Features::TIMESTAMP_QUERY`, et `TIMESTAMP_QUERY_INSIDE_ENCODERS` quand le GPU la propose). Les fonctionnalités sont demandées à la création du périphérique seulement si l'adaptateur les a. Avec `TIMESTAMP_QUERY` seule, les marqueurs sont des passes de calcul vides qui écrivent leur début ; sans aucune des deux, la mesure est absente et tout l'affichage le dit (`GPU n/d`), sans erreur.

Principe : un marqueur de temps avant le premier nœud de l'image, puis un après chaque nœud recalculé. Le coût GPU d'un nœud est l'écart entre ses deux marqueurs. Un nœud réutilisé (inchangé) garde sa dernière mesure.

**Lecture non bloquante** : les résultats sont copiés dans un anneau de 3 tampons et relus plus tard par un simple `poll` sans attente. Les valeurs affichées ont donc une ou deux images de retard (image n-2). Si les 3 tampons sont encore en vol, l'image n'est pas mesurée plutôt que d'attendre le GPU.

Ce qui s'affiche :

- **Barre d'état** : `GPU 1.23 ms · sortie 60 i/s`. Le premier nombre est le temps GPU des nœuds recalculés (dernière image qui en a recalculé, la valeur est gardée quand une image est entièrement réutilisée) plus la réduction des aperçus ; la présentation egui n'est pas comptée. Le second nombre est la cadence réelle de la sortie : nombre de nouvelles images produites par les nœuds `output.screen` pendant la dernière seconde. Elle diffère de la cadence de l'interface (indicateur `i/s` à droite) : une sortie qui ne change pas ne produit pas d'image. Couleur selon la part du budget de 16,7 ms (60 i/s) : vert sous 10 %, orange sous 30 %, rouge au-delà. Un clic ouvre le panneau Performance.
- **Badge de coût sur chaque nœud** : `GPU 0.42 ms`, même code de couleur. Activable dans le menu **Vue > Coût GPU sur les nœuds** (actif par défaut).
- **Panneau Performance** (menu **Vue > Panneau Performance**) : total par image, cadence de la sortie, mode de mesure et tous les nœuds triés par coût décroissant, avec la part du budget, et le coût CPU (évaluation, image complète, moyenne et maximum par nœud). Un clic sur un nœud le sélectionne.
- **MCP** : l'outil `get_performance` renvoie `available`, `mode`, `frame_budget_ms`, `gpu_frame_ms`, `output_fps` et `nodes` (`node`, `name`, `type`, `gpu_ms`, `budget_share`) triés du plus coûteux au moins coûteux, plus `cpu` (coûts CPU, voir `docs/mcp-v3.md`).

Test : `le_noeud_lourd_ressort_premier_du_cout_gpu` (projekt-engine) construit un graphe avec un shader volontairement lourd et un nœud couleur : le shader sort premier. Le test est sauté si le GPU n'a pas les requêtes de temps.
