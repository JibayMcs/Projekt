# Banc d'essai visuel de l'éditeur

`scripts/essai-gui.sh` lance Projekt sous un serveur X privé (Xvfb), joue un scénario avec
xdotool et enregistre une capture PNG après chaque étape. Il sert à vérifier l'éditeur de nœuds
sans toucher à l'écran de l'utilisateur ni à sa session réelle.

## Utilisation

```sh
sh scripts/essai-gui.sh scripts/essai-gui/composant.essai
sh scripts/essai-gui.sh scripts/essai-gui/zoom.essai /tmp/zoom
```

Le second argument est le dossier de sortie (par défaut `target/essai-gui/<nom du scénario>`).
Il reçoit :

- une capture par étape, `NN-<étape>.png` (`00-initial.png` avant la première action) ;
- `rapport.txt` : une ligne par étape, avec les nœuds relevés et les échecs ;
- `projekt.log` : la sortie de Projekt.

Le script se termine par le code 0 si toutes les vérifications passent, 1 sinon, 2 si
l'environnement ou le scénario est incorrect. Les captures sont prises même après un échec, pour
diagnostiquer.

### Prérequis

- `xvfb-run` et `xdotool` (paquets `xvfb` et `xdotool`), `import` (ImageMagick), `python3`.
- Le binaire : `cargo build --release -p projekt-app`. Le script cherche
  `$CARGO_TARGET_DIR/release/projekt`, puis `target/release/projekt`. `PROJEKT_BIN` le remplace.

## Sécurité

- Le script se relance lui-même sous `xvfb-run -a -s "-screen 0 1600x900x24"` : la fenêtre
  s'ouvre sur un serveur X privé, jamais sur l'écran courant. `WAYLAND_DISPLAY` est retiré et
  `WINIT_UNIX_BACKEND=x11` impose X11.
- Le scénario travaille sur une **copie** du dossier du projet (dans un dossier temporaire). Le
  projet d'origine n'est jamais modifié.
- L'enregistrement automatique (autosave) écrit dans le dossier temporaire : `XDG_CONFIG_HOME`,
  `XDG_DATA_HOME` et `XDG_CACHE_HOME` pointent vers `$TMPDIR`. La session réelle de l'utilisateur
  (`~/.config/projekt/autosave.projekt`) n'est pas touchée.
- `PROJEKT_MCP=0` et `--sans-mcp` : aucun serveur MCP n'est démarré.
- Le dossier temporaire est supprimé à la fin, y compris après une interruption.

## Format du scénario

Un fichier texte, une action par ligne. Les lignes vides et celles commençant par `#` sont
ignorées. La première action doit être la directive `projet` (chemin relatif à la racine du dépôt).
Les noms de nœuds s'écrivent en clair, espaces et parenthèses compris.

| Action | Effet |
| --- | --- |
| `projet <chemin>` | Projet ouvert (copié dans le dossier temporaire). Obligatoire, en premier |
| `attendre <secondes>` | Pause |
| `deplacer <x> <y>` | Déplace la souris (coordonnées dans la fenêtre, en pixels) |
| `clic <x> <y>` / `double-clic <x> <y>` | Clic gauche, simple ou double |
| `clic-noeud <nom>` / `double-clic-noeud <nom>` | Idem, au centre de l'en-tête du nœud |
| `clic-maj-noeud <nom>` | Maj+clic au centre de l'en-tête du nœud : le sélectionne (un clic simple ne sélectionne pas, c'est Maj+clic ou Maj+glisser dans l'éditeur) |
| `glisser-maj <x1> <y1> <x2> <y2>` | Maj+glisser du point 1 au point 2 : sélection par rectangle (les nœuds touchés sont sélectionnés) |
| `clic-droit <x> <y>` | Clic droit (menu d'ajout de l'éditeur) |
| `zoom-vers <zoom> <x> <y>` | Ctrl+molette à `x,y` jusqu'à ce que le zoom de la vue (champ `zoom` du fichier de positions) soit à 25 % de la valeur donnée. Un cran de molette change le zoom d'un facteur d'environ 1,5 : la valeur atteinte est notée au rapport |
| `molette <x> <y> <n>` | Ctrl+molette à `x,y`, `n` crans (positif : zoom avant, négatif : arrière) |
| `zoomer-noeud <nom> \| <facteur>` | Zoome (ou dézoome si facteur < 1) sur le nœud, à la molette, jusqu'à ce que sa largeur atteigne `facteur` fois sa largeur au début de l'étape. Limite : 40 crans |
| `touche <combinaison>` | Touche ou combinaison xdotool (`ctrl+a`, `Home`, `F`) |
| `attendre-noeud <nom>` | Attend (20 s au plus) que le nœud soit relevé dans l'éditeur |
| `verifier-noeud <nom>` | Échec si le nœud est absent de l'éditeur ou hors de sa zone visible. Sinon, note sa position et sa largeur |

Le zoom de l'éditeur se fait à la molette avec Ctrl (sans Ctrl, la molette fait défiler la vue).
Le script donne le focus clavier à la fenêtre d'essai, faute de gestionnaire de fenêtres.

### Variables du script

| Variable | Défaut | Rôle |
| --- | --- | --- |
| `PROJEKT_BIN` | `$CARGO_TARGET_DIR/release/projekt` | Binaire à lancer |
| `PROJEKT_ESSAI_PAUSE` | `0.6` | Pause (s) après chaque action, avant la capture |
| `PROJEKT_ESSAI_DELAI` | `20` | Délai (s) d'attente de la fenêtre, des positions et d'un nœud |

## Aides d'essai de l'application

Les aides sont dans `crates/projekt-app/src/essai.rs`. Elles ne sont actives que si la variable
`PROJEKT_ESSAI` vaut `1`. Sans elle, rien n'est écrit et l'éditeur se comporte comme d'habitude.

- `PROJEKT_ESSAI=1` : active les aides.
- `PROJEKT_ESSAI_POSITIONS=<fichier>` : fichier JSON réécrit (écriture atomique) à chaque image
  où son contenu change, pendant que l'onglet Éditeur est affiché :

```json
{
  "echelle": 1.0,
  "zoom": 1.0,
  "zone": { "x": 8.0, "y": 56.0, "largeur": 1144.0, "hauteur": 771.0 },
  "noeuds": [
    { "id": 5, "nom": "Bruit de repli", "rect": { "x": 40.0, "y": 240.0, "largeur": 84.0, "hauteur": 18.0 } }
  ]
}
```

`zoom` est le zoom de la vue (pixels d'écran par unité du graphe, entre 0,2 et 3). Les rectangles sont en points egui, relatifs à la fenêtre (`echelle` donne les pixels par point).
`noeuds` ne liste que les nœuds du niveau affiché (le composant courant). `rect` est la barre de
titre du nœud : c'est elle qui sert de cible aux actions `…-noeud`.

Pour lister les nœuds relevés à la main : `python3 -I scripts/essai-gui/noeud.py <fichier>`.

## Scénarios fournis

Tous les scénarios utilisent `examples/v3/soleil.projekt`.

- `scripts/essai-gui/composant.essai` : entre dans le composant « Source (Soleil ou repli) » par
  un double-clic sur son en-tête, puis vérifie que ses nœuds (Bruit de repli, Repli orangé,
  Soleil (vidéo), Vidéo sur le repli, mouvement) sont visibles dans l'éditeur. C'est la
  régression de l'éditeur noir, corrigée par 3e8d809. Le fil d'Ariane affiche « Projet › Source
  (Soleil ou repli) ». Le nœud « Soleil (vidéo) » porte une erreur ffmpeg (« No such file ») :
  c'est normal, le dossier `examples/v3/media/` n'est pas dans le dépôt.
- `scripts/essai-gui/zoom-net.essai` : captures à zoom 0,5, 1 (atteints à 25 % près) et 3, puis
  `Home`. C'est le scénario de netteté du texte (voir « Zoom net »).
- `scripts/essai-gui/mesure.essai`, `mesure-molette.essai`, `mesure-branches.essai` : zooms
  répétés pendant qu'on relève le coût par image (voir « Mesures »). `mesure-molette.essai`
  n'utilise que des actions connues des anciennes versions du banc, pour comparer avant/après.
  `branches.projekt` est `soleil.projekt` plus 12 nœuds Bruit hors cadre et hors des sorties.
- `scripts/essai-gui/zoom.essai` : zoom x3 sur le nœud « Soleil en relief 3D » (largeur mesurée
  x3,1 après 5 crans).
- `scripts/essai-gui/dezoom.essai` : zoom x3, puis dézoom jusqu'à environ la taille d'origine
  (x0,3 par rapport au zoom précédent).

Exemple de sortie du scénario composant : `target/essai-gui/composant/09-verifier-noeud-mouvement.png`
montre le composant ouvert avec ses nœuds.

## Limites

- Le zoom se mesure sur la largeur de la barre de titre : la mesure est fiable pour comparer deux
  instants, pas pour une valeur de zoom absolue.
- Les captures couvrent tout l'écran Xvfb (1600x900), la fenêtre de Projekt occupe 1400x860 en haut
  à gauche.
- Le rendu passe par le GPU de la machine (Vulkan) si le pilote est disponible sous Xvfb, sinon
  par le logiciel. Les résultats de rendu peuvent différer d'une machine à l'autre.

## Zoom net et fluide

### Texte net à tous les zooms

egui-snarl zoomait avec `set_transform_layer` : texte et nœuds étaient rastérisés à l'échelle 1
puis agrandis, donc pixellisés dès que le zoom dépassait 1. L'éditeur active maintenant
`SnarlStyle::crisp_magnified_text` (`vue::style_editeur`) : le style (polices, marges, épaisseurs)
est mis à l'échelle maximale (3) puis la scène est réduite, si bien que le texte est rastérisé à la
taille du zoom maximal et seulement réduit en deçà. La plage de zoom est de 0,2 à 3.

Conséquence : les nœuds sont dessinés 3 fois plus grands dans le repère interne de l'éditeur. Pour
garder des positions cohérentes :

- `sync::ECHELLE_EDITEUR` (3) : les positions de nœuds du miroir egui-snarl valent 3 fois celles du
  graphe (`reconcilier` multiplie, `deplacements` divise) ; le graphe, les commandes, le fichier
  projet, le presse-papiers et le MCP restent dans les unités du graphe.
- `Vue::current_transform` absorbe le facteur : `Vue::transform` (donc `App::transform`) va du
  repère du graphe vers l'écran, avec le zoom affiché comme échelle. Cadrage (F, Home), cible de
  vue, commentaires et cadres (`commentaires.rs`), position de la souris pour le menu d'ajout, la
  recherche Tab, le collage et l'import n'ont pas changé : ils n'ont pas à connaître le facteur.
- Le menu d'ajout reçoit une position dans le repère interne : elle est divisée par 3 avant de
  créer le nœud ou le commentaire.
- Les tailles fixes dessinées dans les corps de nœud (miniatures, courbes, contours d'erreur) sont
  multipliées par 3 (`MINIATURE * ECHELLE_EDITEUR`).

Captures (`scripts/essai-gui/zoom-net.essai`, projet `examples/v3/soleil.projekt`) : le texte et les
broches sont nets à 3 (`docs/essai-gui/zoom-3.png`) et à 0,85 (`zoom-1.png`) ; à 0,54
(`zoom-0.5.png`) le texte est réduit, donc petit, sans flou d'agrandissement. Le cadre créé par le
menu « Ajouter un cadre » à zoom 2 apparaît exactement à l'emplacement du menu : le menu d'ajout
est aligné.

### Zoom animé

`vue::AnimationVue` : la molette et le pavé tactile (pincement) fixent une vue cible ; la vue
affichée s'en approche de façon exponentielle (échelle géométrique, point sous le curseur fixe), et
les crans successifs s'additionnent sur la cible. Le glisser (déplacement de la vue) n'est jamais
retardé. Le cadrage (F, Home) est animé de la même façon. La sensibilité de la molette est
ramenée de 1/200 à 1/350 (un cran vaut environ x1,5). Voir les tests `vue::tests_animation`.

### Aperçus

- Les aperçus des nœuds de l'éditeur ne montrent plus la texture pleine résolution : une passe GPU
  de réduction (filtre en boîte, jusqu'à 8x8 échantillons) la ramène à une largeur en puissance de
  deux, au moins égale à la largeur affichée à l'écran (`Apercus::reduire`). Aucune lecture GPU vers
  CPU. La visionneuse, le panneau de paramètres et les fenêtres de sortie gardent la texture
  d'origine.
- Seuls sont évalués à chaque image : les nœuds `sortie.ecran` (avec leurs dépendances, donc la
  sortie projecteur reste à pleine cadence) et les nœuds sans sortie Texture (valeurs, canaux). Les
  autres nœuds ne sont évalués, et leur miniature réduite, que s'ils sont visibles dans l'éditeur
  (ou sélectionnés), à 30 i/s au plus, sauf changement du graphe, de la zone visible ou de la
  taille de miniature (mise à jour immédiate).

## Mesures

`PROJEKT_PROFIL=1` : une ligne par seconde sur la sortie d'erreur (`projekt.log` sous le banc) avec
la cadence, le coût CPU moyen par image de l'évaluation du moteur, des aperçus et de l'éditeur de
nœuds, l'image entière, et le nombre de nœuds recalculés par image. `PROJEKT_PROFIL=gpu` attend en
plus la fin du travail GPU avant et après l'évaluation (le coût GPU est alors compté dans
l'évaluation). `PROJEKT_APERCUS=tout` rétablit l'ancien comportement d'évaluation (tout évaluer à
chaque image, textures pleine résolution) pour comparer.

Conditions : Xvfb 1600x900, GPU NVIDIA RTX 4070 Laptop (Vulkan), machine partagée avec d'autres
agents (mesures bruitées), cadence plafonnée vers 20 à 26 i/s dans ce banc : la cadence affichée
n'y est pas comparable à celle d'une vraie fenêtre (270 i/s au repos). Médianes sur 2 passages.

| Scénario | Version | Éditeur (ms CPU) | Évaluation (ms CPU) | Image (ms CPU) | Nœuds recalculés/image |
| --- | --- | --- | --- | --- | --- |
| `mesure-molette.essai` (soleil, zooms molette) | avant (commit c410b0c + mesure) | 0,33 | 0,62 | 1,08 | 27 |
| idem | après | 0,33 | 0,77 | 1,19 | 18 |
| `mesure-branches.essai` (+12 nœuds hors cadre, `PROJEKT_PROFIL=gpu`) | `PROJEKT_APERCUS=tout` | 0,89 | 24,9 (GPU compris) | 26,2 | 30 |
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
`scripts/essai-gui/apparence-{soleil,demo,pendules-ableton}.essai` (vue cadrée puis zoom 1),
`apparence-panneau.essai` (panneau d'un nœud modulé) et `apparence-composant.essai` (fil
d'Ariane, nœud en erreur). Captures avant / après dans `docs/captures/apparence/`.
