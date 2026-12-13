# État initial de l'interface (audit du 13/12/2026)

Audit complet `sh scripts/ui-audit.sh` (Projekt 0.14.0, build release de la branche du socle),
toutes zones, à 1600x900 et 1280x720, fenêtre plein écran. Tous les scénarios atteignent leur
écran (0 scénario en échec). Les captures se régénèrent avec la même commande
(`target/ui-audit/<taille>/<zone>/<scénario>/`) ; les numéros d'étape ci-dessous renvoient aux
captures `NN-*.png`.

Lire avec `CHARTE.md` : les règles citées (R1 à R8) sont celles de la charte.

## Compte du détecteur

Défauts uniques (toutes étapes confondues, compteurs chiffrés ramenés à un seul défaut) /
défauts marqués à regarder.

| Zone | 1600x900 | 1280x720 |
| --- | --- | --- |
| panels | 0 / 0 | 8 / 0 |
| bars | 1 / 9 | 7 / 8 |
| node-editor | 1 / 13 | 9 / 13 |
| params | 3 / 24 | 12 / 28 |
| windows | 11 / 2 | 16 / 1 |
| viewer | 1 / 4 | 6 / 2 |
| **Total** | | **75 défauts, 104 marqués** |

Attention : à 1280x720, **chaque** scénario compte deux défauts qui appartiennent à la zone
**bars** (barre d'outils qui sort de la fenêtre, compteur `i/s` sur le texte Ableton, voir plus
bas). Ils disparaîtront de toutes les zones quand la zone bars les aura corrigés. Les défauts
marqués `elided` des nœuds du projet soleil (liaisons `… <- …` raccourcies) reviennent dans tous
les scénarios qui ouvrent ce projet : ils sont à la zone node-editor.

Le détecteur ne voit pas les doubles bordures, les alignements ni la hiérarchie : la liste
ci-dessous vient aussi de la lecture des captures.

## panels

Détecteur : 0 à 1600x900 ; à 1280x720, 2 défauts de la barre (zone bars) par scénario, plus
2 chevauchements propres à la vue de performance.

Vue de performance (`performance-view`, étapes 03 à 11) :

- **Pads en double surface (R1)** : chaque pad (Rose, Bleu, Vert, RETOUR, GO) est une case
  encadrée (fond gris, bordure) qui contient une face colorée arrondie, elle-même encadrée quand
  elle est active (Bleu : contour bleu de la case ET de la face). Même défaut pour les widgets
  « Plein » (face rose dans une case) et « FLASH » (contour blanc dans une case grise).
- RETOUR et GO : contour rose ou vert à l'intérieur de la case, troisième niveau de cadre ;
  « RETOUR » en capitales collé aux bords à 1280x720, sous-texte « Ouverture 2 / 4 » serré.
- **Barre fine, 1280x720, étape 09-10 (R3)** : le compteur `60 i/s` est peint par-dessus le
  champ de durée de fondu `2.0 s` (lu « 260si/s ») ; détecté (`overlap '2.0' / '60 i/s'`).
- Grille du panneau qui ne remplit pas la largeur : une colonne vide d'environ 85 px à droite
  (1280x720) et de plus de 60 px (1600x900) ; gouttières inégales entre la grille et le bord
  (R2).
- Widget « Vitesse fond » : libellé en haut à gauche, valeur en haut à droite, curseur au milieu :
  alignements différents des autres widgets où le libellé est centré (Taille X, Rotation,
  Position) (R6).
- Titre « Projekt 0.15 : panneau de test » en rose sur fond noir, d'une taille différente des
  en-têtes (hors hiérarchie, R4).
- Liste des cues : la cue suivante est encadrée en bleu et la cue courante surlignée en bleu :
  deux états voisins presque identiques (R8).
- Pendant le fondu, la barre de progression de « Courante : Montée » est minuscule (environ
  60 px) et sans durée restante.

Fenêtre Panneaux (`panels-window`) :

- Étape 04 (jeu) : la fenêtre s'ouvre à environ 620x310 dans l'éditeur, beaucoup trop petite :
  les widgets du bas sont coupés par le bas de la fenêtre (Taille X, Rotation, Position, le
  widget sous « FLASH ») ; le titre du panneau occupe toute une rangée de cases.
- Étape 06 (édition) : grille de cases vides visibles autour du titre et des widgets, le titre
  déborde sur les cases voisines ; le cadre « Scène » de l'éditeur (rose) se voit à travers et
  par-dessus la fenêtre (bordure rose qui traverse « Set » et la grille) : fond de fenêtre
  transparent ou ordre de couche (R1).
- « Taille X » : libellé tronqué à gauche dans une case trop étroite à 1280x720.
- Bouton crayon (édition) et bouton détacher : icônes seules dans des cases bordées, alignées à
  droite loin des onglets ; l'onglet « Set » et « + » à gauche.

Vue de performance sans panneau (`performance-empty`) :

- Étape 03 : la question de confirmation et ses boutons « Créer » / « Annuler » sont posés en
  haut à gauche de la zone, sans cadre de dialogue, sous un texte d'intro en petit gris.
- Étape 07 : le panneau « Jeu » créé n'affiche qu'une phrase en rose (« Pour ajouter des
  widgets, quittez la vue… ») sur une très grande surface vide ; couleur d'accent rose pour un
  texte d'aide (R8).
- « Aucun nœud Sortie écran à montrer » dans un grand rectangle noir ; « Cues » suivi d'un texte
  d'aide en petit : mêmes réglages de texte que les valeurs.

## bars

Détecteur : 1 / 9 à 1600x900, 7 / 8 à 1280x720 (dont les 2 défauts répétés partout).

- **Barre d'outils hors fenêtre à 1280x720 (R5)** : son contenu mesure 1349 px (1431 px en
  transport Lecteur audio) pour 1280 px : l'indicateur de sortie, le compteur `i/s` et sa jauge
  sortent à droite. Détecté (`offscreen '(shape)' [0,29 1349x44]`).
- **Chevauchement (R3)** : à 1280x720 le compteur `NN i/s` et son point vert sont peints sur la
  fin de « Ableton : en attente de Projekt Link » (« Pr●63 Li/s »). Détecté.
- Information en double (R7) : « Ableton : en attente de Projekt Link » est dans la barre
  d'outils ET dans la barre d'état ; le transport (Ableton / Lecteur audio) aussi (« Transport :
  lecteur audio » en bas).
- Barre d'outils : groupes séparés par des filets mais libellés gris de groupe (« Aperçus »,
  « Cadence », « Transport ») de même taille que les boutons ; boutons segmentés « Tous en temps
  réel / Sortie seule / Au survol / Figés » sans séparation visuelle entre eux.
- En transport Lecteur audio (`toolbar-transport`, étapes 04-05) : boutons retour et pause, une
  longue glissière de position et « 0:02 / 0:08 » ; à 1280x720 la glissière pousse le reste
  hors de l'écran.
- Menus (`menus`) : les raccourcis sont écrits dans le libellé avec deux espaces (« Annuler
  (Ctrl+Z) ») au lieu d'une colonne alignée à droite ; le menu Fichier n'affiche aucun raccourci
  alors que Ctrl+N/O/S existent ; Édition et Composant mêlent entrées actives et grisées sans
  regroupement clair ; le menu Composant affiche un en-tête « Bibliothèque » puis une entrée
  grisée « Vide (Enregistrer dans la bibliothèque) » ; le menu Aide se termine par « Projekt
  0.14.0 » (doublon de la barre d'état) ; le menu Vue mélange cases à cocher (Coût GPU,
  Panneau Performance, Presets et cues, Panneaux) et actions.
- Barre d'état (`status-warnings`) : « NVIDIA GeForce RTX 4070 Laptop GPU (Vulkan) » prend
  280 px ; « GPU 5.89 ms · sortie 43 i/s » en mono vert/orange, la seule zone en mono avec
  « Révision 0 » ; le nœud en erreur de soleil (Soleil (vidéo)) n'est signalé nulle part dans la
  barre d'état (aucun avertissement global).
- Fenêtre Performance (ouverte par la barre d'état, étape 05) : à 1280x720 elle s'ouvre sous la
  barre de menus et la recouvre (titre « Performance » sur « Fichier Édition… ») ; tableau des
  nœuds coupé en bas sans indication de défilement.
- Toast (`projectors-confirm-toasts`, étape 12) : titre « Fait » puis le message
  « Enregistré : /tmp/…/multi-projecteurs.projekt » sur deux lignes, chemin complet non raccourci.

## node-editor

Détecteur : 1 / 13 à 1600x900, 9 / 13 à 1280x720 (dont 2 de la zone bars par scénario).

- **Zoom de départ illisible à 1280x720 (R3)** : dans la démo (`demo-zooms`, étape 02) comme dans
  soleil, le texte des nœuds fait 3 à 5 px de haut (titres, ports, « GPU 0.13 ms ») ; à 1600x900,
  soleil est aussi illisible (le cadrage initial fait tout tenir). Les marques `elided` en sont
  la conséquence (« Analyse audio (sortie système) », « Particules des zones brillantes »).
- **Chevauchement (R3)** : dans soleil, au départ, l'en-tête « Analyse audio (sortie système) »
  est peint sur le texte « output » d'un nœud voisin (nœuds superposés dans la colonne de gauche,
  Transport Ableton sur le composant Source). Détecté.
- Liaisons de modulation dans les nœuds : « offset <- Transport Ableton.bar », « explosion <-
  Analyse audio (sortie système).bass_attack » raccourcies en « factor <- Macr… » ; « brightness »
  coupé par le bord du canevas (pendulums, étape 05).
- Ports et canaux en anglais technique (« input », « output », « bottom », « top », « a (opt.) »,
  « azimuth », « bass_a… ») au milieu d'une interface en français.
- Canaux d'un nœud en deux colonnes tronquées (« distan…3.40 », « target… 0 ») : valeurs
  collées aux noms (R6).
- Commentaires (`comments`) : le cadre « Scène » rose couvre tous les nœuds avec un en-tête de
  10 px ; la note existante sous le cadre a un texte de 5 px illisible dans un grand rectangle ;
  la note ajoutée (étape 09) se pose sur le nœud « Flash » et cache ses ports (aucun décalage).
- Nœud « Disque sur fond » posé par-dessus un autre nœud (« Blanc ») : nœuds superposés dans le
  projet perfview-live.
- Composant ouvert (`component-open`, étape 07) : fil d'Ariane « ▣ Source (Soleil ou repli) »
  et bouton « Remonter » dans une carte flottante en haut à gauche, sans « Projet › » ; le nœud
  en erreur « Soleil (vidéo) » affiche son erreur (« ffmpeg : No such file or directory ») en
  petit texte rouge sur fond rouge.
- Sélection depuis l'arborescence : l'éditeur saute à un zoom très fort (texte de nœud
  géant, `texture-component` étape 09) ; aucune transition.
- Une note ajoutée (Édition > Ajouter une note) ne rend pas le projet « modifié » : Fichier >
  Nouveau le remplace sans confirmation et la note est perdue (constaté en écrivant
  `projectors-confirm-toasts`).

## params

Détecteur : 3 / 24 à 1600x900, 12 / 28 à 1280x720 (dont 2 de la zone bars par scénario, et les
défauts de soleil de la zone node-editor).

- **En-tête de nœud en double (R7)** : carte colorée « Texture  Shader (texture.shader) », champ
  du nom, bouton « Épingler le nœud dans le panneau » ; le titre « Paramètres » du panneau est
  répété par la section repliable « ▾ Paramètres » juste en dessous.
- **« Lier à un canal » répété (R7)** : un bouton pleine largeur sous chaque réglage, et quatre
  pour une couleur (R, G, B, A) : la moitié de la hauteur du panneau (Matière chaude, Couleurs du
  Soleil, Rendu 3D).
- Shader (`demo-shader`, Ondes) : « Paramètre 1 » à « Paramètre 7 » génériques, valeurs dans des
  boîtes pleine largeur sans curseur, alors que les autres réels ont un curseur et une boîte de
  valeur (R8) ; le bouton d'ouverture du code est hors de vue, sous les 7 paramètres.
- Curseurs et boîtes de valeur non alignés : largeurs de boîte variables selon la valeur (« 48 »
  étroite, « 0.300 » large), curseurs de longueurs différentes d'un réglage à l'autre (R6).
- Unités incohérentes : « 180.00 ° », « 25.0 ° », « 20.00 ° » (décimales variables, espace avant
  le degré), « 0.250 s », « 120.0 bpm » et « 120.0 BPM » selon le nœud.
- Couleurs : pastilles sans contour (« Couleur 1 » noire invisible sur le fond, « Couleur de
  fond » vide), suivies de R/G/B/A.
- Lecteur audio : ligne d'info « 8.0 s, 8000 Hz, sortie audio » isolée, libellé « Position de
  départ (aller à : changer la valeur) » long et cryptique.
- Caméra 3D / Rendu 3D : bouton « Cadrage » en haut, entre « Aperçu en temps réel » et les
  infos, différent des autres boutons d'action.
- Sélection multiple (`component-multi`, `texture-component` dernière étape) : « 14 nœuds
  sélectionnés » puis « Aucun paramètre commun à ces nœuds. » et rien d'autre (pas de liste des
  nœuds, pas d'action commune).
- Composant Projecteurs : « 8 nœud(s), 0 paramètre(s) exposé(s) » au pluriel entre parenthèses.
- Défilement du panneau : à 1280x720 la dernière ligne visible est coupée à mi-hauteur
  (« Lier à un canal », « Aperçu », valeurs ; marques `scroll?`), sans ombre ni indication de
  suite.
- Bibliothèque (`library-tree-search`) : la recherche « ableton » liste aussi « Sortie MIDI »,
  « Mapping de pixels », « Tempo », « Script », « Onde » (catégorie Canaux) : résultats qui ne
  contiennent pas le mot ; texte d'aide « Glissez un nœud vers l'éditeur, ou double-cliquez » en
  petit sur deux lignes sous le champ ; compteurs de catégorie (52, 6, 3) collés au bord droit.
- Arborescence : lignes sélectionnées en pastilles de largeurs différentes (largeur du texte)
  au lieu de lignes pleine largeur ; une icône de composant à peine visible ; à 1280x720 la
  liste « Ajout des particules… Transport Ableton » toute surlignée après « Tout sélectionner ».
- Ligne de bibliothèque restée surlignée en marron (« Caméra », « Bloom ») quand la souris est
  partie sur l'éditeur (état de survol qui persiste ou sélection non expliquée, R8).

## windows

Détecteur : 11 / 2 à 1600x900, 16 / 1 à 1280x720.

- **Fenêtre de code (`code-subtitles`, étapes 04-05, R3)** : le code est peint sous la gouttière
  des numéros de ligne : les premiers caractères sont cachés (« age(uv… » au lieu de
  « fn image(uv… », « et d = » au lieu de « let d = ») ; détecté (5 `overlap` numéro / code et un
  `clipped`). À droite, les lignes sont coupées par le bord de la fenêtre sans retour à la ligne.
  La fenêtre est ancrée dans l'éditeur avec une grande zone vide sous 7 lignes, « Compilé » en
  vert tout en bas.
- **Glyphes manquants (tofu) dans Presets et cues (`cues-export`, étape 04)** : les caractères
  `◀` (« ◀ Précédent »), `▶` (« GO ▶ »), `↑`, `↓` et `✖` (trois petits boutons au bout de chaque
  ligne de preset et de cue : monter, descendre, supprimer) n'existent pas dans les polices
  chargées et s'affichent en rectangles vides (R3). Les icônes Phosphor (`egui_phosphor`) sont
  la bonne source.
- Presets et cues : la fenêtre s'ouvre collée en haut à droite par-dessus la barre d'outils
  (cache « Ableton : en attente… » et l'indicateur) ; lignes denses : nom, Rappeler,
  Recapturer, + Cue, puis icônes illisibles ; durées « 0.00 s » dans des boîtes étroites.
- Export vidéo (étape 07) : le chemin de sortie est coupé dans son champ (détecté
  `clipped '/tmp/…/perfview-live.mp4'`) ; la fenêtre s'empile sur Presets et cues ; les champs
  numériques (Durée 10.0, Images par seconde 60, Début 0.0, Débit 0.0) ont des largeurs
  différentes ; « Débit (Mbit/s, 0 : automatique) » ; phrase d'aide sous les champs.
- Sous-titres (étape 11) : la fenêtre « Sous-titres : Sous-titres » (titre doublé) s'ouvre en
  haut à droite par-dessus la barre de menus et la barre d'outils ; barre de boutons en deux
  lignes (« Temps » seul à droite sur la seconde) ; « Début ici », « Fin ici » grisés sans
  explication ; frise vide très haute ; colonnes Début / Fin / durée non titrées pour la durée.
- Aide F1 (`help-search`, étape 03) : à 1280x720 la fenêtre couvre la barre d'outils jusqu'à
  la barre d'état ; deux colonnes raccourci / action lisibles, mais titres de section en bleu
  (« Fichier », « Nœuds », « Navigation ») hors de la hiérarchie (R4).
- Recherche Tab (étape 09) : la liste « Ajouter un nœud » est suivie d'actions (Coller, Tout
  sélectionner, Ranger les nœuds, Tout cadrer, Ajouter une note, Ajouter un cadre) qui doublent
  le menu contextuel (R7) ; à 1280x720 la liste descend jusque sur la barre d'état.
- Assistant multi-projecteurs (étape 06) : « Projecteur 1 : screen (1280x720) » (mot anglais
  « screen ») ; boutons « Créer » / « Annuler » à gauche, petits ; le champ « 2 » de « Nombre de
  projecteurs » très étroit.
- Confirmation (étape 19) : « Le projet a des modifications non enregistrées. Que faire ? » coupé
  en deux lignes à un endroit arbitraire ; titre « Modifications non enregistrées » sans
  séparateur ; boutons de même poids (aucun bouton principal) ; le nouveau nœud Bloom est en
  erreur (« entrée non reliée : input ») juste derrière.

## viewer

Détecteur : 1 / 4 à 1600x900, 6 / 2 à 1280x720 (dont 2 de la zone bars par scénario).

- **Cadrage 3D (`framing`, étape 05, R3/R5)** : la fenêtre « Cadrage : Rendu 3D » s'ouvre en haut
  à gauche par-dessus la barre de menus ; le texte d'aide du bas (« Clic gauche : vol (ZQSD…) -
  Guizmo… - F : recentrer ») est coupé à droite (détecté) ; la barre de réglages fait deux lignes
  serrées (Azimut, Élévation, Distance, Champ de vision, Roulis, Cible X/Y/Z) avec des libellés
  à rallonge (« Azimut (-360 à 360 degrés) ») ; les boutons du guizmo (œil, main, loupe,
  rotation) sont empilés sur l'image.
- **Mode mapping (`mapping`, étapes 05-10)** : la ligne d'aide « Mode mapping - cible : Fondu -
  Tab : cible suivante - G : mire - … | Mire affichée » est coupée à droite à 1280x720 (détecté) ;
  l'état (« Mire affichée ») est collé à la fin de l'aide au lieu d'être un état visible.
- Visionneuse vide (`viewer-modes`, étape 02) : « Sélectionnez un nœud dans l'éditeur… » centré,
  avec seulement le bouton « Mode mapping » en haut à gauche, grisé.
- Visionneuse avec un nœud : le nom du nœud (« Rendu 3D ») en gras en haut à gauche, puis le
  bouton « Mode mapping » ; l'image sur fond noir sans cadre ni information de taille ; le
  panneau de paramètres du même nœud reste ouvert à droite (nom répété).
- Modes d'aperçu (étapes 08-11) : ils sont dans la barre d'outils, pas dans la visionneuse : le
  changement de mode n'a aucun retour visible dans la visionneuse.
- La sortie « Sortie 1 » du mapping affiche « GPU 1.97 ms (dernière mesure) · sortie 0 i/s »
  dans la barre d'état : la fenêtre de sortie n'est pas ouverte, rien ne le dit dans la
  visionneuse.
