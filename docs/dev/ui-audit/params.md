# Audit de la zone params

Zone : panneau de paramètres (`panel_params`, `param_header`, `panel_multiple`, `panel_component`,
`field_name`, `tree` et leurs fonctions d'aide dans `app.rs`), `library.rs`, `binding.rs`,
`curves.rs`, `keyframes_editor.rs`, `search.rs`, `catalog.rs` (voir `CHARTE.md`). Scénarios :
`scripts/gui-test/audit/params/` (`families`, `texture-component`, `component-multi`,
`demo-shader`, `library-tree-search`, et `bindings`, ajouté par cette tâche), joués par
`sh scripts/ui-audit.sh params` à 1600x900 et 1280x720.

## Avant

Rapport du détecteur (binaire du commit aedfa54) : **14 défauts, 31 marqués, 2 scénarios en
échec** :

- 1280x720, étape 00 de chaque scénario : `offscreen (shape) [0,29 1349x44]` et
  `overlap 'Ableton : en attente de Projekt Link' / 'NN i/s'` (barre d'outils, zone **bars**) ;
- `families` et `component-multi` en échec à 1280x720 : « node "Rendu 3D" outside the visible
  editor area », « node "Projecteurs" outside the visible editor area » : à cette taille, les nœuds
  visés sont cachés sous le panneau de paramètres, le scénario clique dans le vide (défaut 27) ;
- `texture-component` et `library-tree-search`, étape 00 et 09 : `overlap 'Analyse audio (sortie
  système)' / 'output'` dans un nœud du projet soleil (couche de l'éditeur, zone **node-editor**) ;
- `texture-component` étape 04 : `overlap 'azimuth' / '100.0'` (corps d'un nœud Caméra, zone
  node-editor) ;
- marqués « check » propres à la zone : lignes du panneau coupées par le bas sans indication de
  suite (`clipped (scroll?) 'Lier à un canal'`, `'Aperçu'`, `'0.0'`, `'B'`), dernière ligne de la
  bibliothèque coupée (`'Balayage lidar'`).

## Défauts relevés

Les numéros d'étape renvoient aux captures « avant » `target/ui-audit/<taille>/params/<scénario>/NN-*.png`
(binaire aedfa54 ; les scénarios « après » ont deux étapes de plus au début, `key f` et `wait 1`).
Sauf mention, 1600x900.

### Panneau de paramètres : grille des réglages

1. **Colonne de valeurs non alignée** : les champs de valeur ont la largeur de leur texte plus un
   suffixe (72 + 7 par caractère d'unité), les curseurs prennent le reste : « Graine » (entier,
   curseur egui avec sa valeur intégrée) est plus étroit et décalé par rapport à « Échelle » et
   « Vitesse » ; « 48 » et « 20 » (entiers) ne s'alignent pas sur « 1.0 » et « 0.300 ».
   `demo-shader` 03 (Bruit), `families` 03 (Anneau), `component-multi` 05.
2. **Listes, champs et valeurs sans bord droit commun** : les listes (« Ombré », « RGBA 8 bits »)
   s'arrêtent 8 points avant les champs de valeur, la liste « Écran de la fenêtre » de la sortie
   a la largeur de son texte, le champ de chemin et « Parcourir… » dépassent les valeurs.
   `families` 03, 07, 13.
3. **« Lier à un canal » sous chaque réglage** : un bouton pleine ligne sous chaque nombre, quatre
   (R, G, B, A) sous chaque couleur ; il double la hauteur du panneau et se lit comme le titre du
   réglage suivant. `families` 03 à 11, `texture-component` 03 (cinq couleurs : 20 boutons).
4. **Réglage lié en double surface** : un cadre de groupe (bordure) « Modulé 0 Délier » avec deux
   listes, échelle, décalage et bornes, ouvert sous le réglage, dans le panneau. `texture-component` 04.
5. **Modulations en double** : un résumé « Modulations (1) : Décalage <- Transport Ableton.bar »
   en haut du panneau ET l'état lié dans le réglage (R7). `texture-component` 03.
6. **Décimales et unités incohérentes** : « 180.00 ° », « 25.0 ° », « 20.00 ° » ; « 0.5000 »,
   « 0.0000 », « 0.300 », « 1.0 », « 0.050 » (décimales tirées de la vitesse du curseur) ; espace
   avant le degré. `families` 05, 09, 11.
7. **Nombres sans plage en boîtes pleine largeur** : « Paramètre 1 » à « Paramètre 7 » du shader
   Ondes, une boîte pleine largeur par réglage, sous son libellé. `demo-shader` 05.
8. **Pastilles de couleur sans contour** : « Couleur 1 » noire invisible sur le fond, « Couleur
   de fond » presque invisible ; pastille de 40 points sans rapport avec la colonne de valeurs.
   `texture-component` 03, `families` 05.
9. **Cases à cocher espacées au hasard** : un `add_space(4)` après chaque réglage s'ajoute à
   l'espacement global : « Lecture » et « Boucle » séparés de 30 points, « Fenêtre de sortie » et
   « Plein écran » collés sur une ligne. `families` 07, 13.
10. **Libellé modulé sur une ligne trop longue** : « ∿ Décalage (0 à 1) <- Transport Ableton.bar »
    sur une ligne qui déborde à 1280x720. `texture-component` 04.
11. **Code du shader sous tous ses réglages** : le groupe « Code » (bouton « Ouvrir l'éditeur de
    code ») est le dernier, sous les sept paramètres : hors de vue. `demo-shader` 05.
12. **Nombres magiques** : marges 8 x 6, rayon 7, traits 1, retraits 90 / 72 / 70 / 8 / 120,
    `add_space(4.0)` dans tout le panneau.

### Panneau de paramètres : en-tête et sections

13. **Carte d'en-tête à bordure de catégorie** : fond teinté et bordure épaisse orange / violette
    / rouge (couleur de la catégorie) en plus de la pastille ; « Épingler le nœud dans le panneau »
    bouton pleine largeur dans la carte. `families` 03 à 13.
14. **« Aperçu en temps réel » isolé** sous la carte, entre deux espaces de 4 points.
    `families` 03, `demo-shader` 03.
15. **Titre « Paramètres » en double** : l'en-tête du panneau « Paramètres » est répété par la
    section repliable « ▸ Paramètres » juste en dessous (R7). Toutes les captures du panneau.
16. **Sections repliables désalignées** : triangle et titre de section décalés, contenu en retrait
    de 16 points avec un trait vertical, séparateur au-dessus. `families` 03.
17. **Type du nœud répété** : « Composant  Composant (component) ». `component-multi` 03.
18. **Encadrés d'erreur et d'avertissement** écrits à la main (marges 8 x 6, rayon 6).
    `texture-component` 10 (« Aucun son »).

### Panneau de paramètres : bords et défilement

19. **« Aucun nœud sélectionné : cliquez sur un nœud, n'importe où. »** collé au bord gauche : le
    panneau latéral a le cadre par défaut d'egui (marge 8 x 2) et non `frame_side_panel`.
    `component-multi` 00.
20. **Dernière ligne coupée sans indication** : à 1280x720 la dernière ligne visible est coupée à
    mi-hauteur (« Lier à un canal », « Aperçu »), sans ombre ni indication de suite ; l'ascenseur
    flottant passe sur les champs de valeur. `families` 02, 10 (1280x720), `texture-component` 04.

### Sélection multiple et composant

21. **Sélection multiple vide** : « 14 nœuds sélectionnés », un séparateur, « Aucun paramètre
    commun à ces nœuds. » et rien d'autre : ni liste des nœuds, ni moyen d'en garder un.
    `texture-component` 13, `component-multi` 08.
22. **Paramètres communs** : un réglage lié sur un des nœuds affiche « <- canal » (mot en dur, non
    traduit) ; « Valeurs différentes… » en `weak` sous chaque réglage.
23. **Panneau de composant** : « Paramètres exposés » en gras hors hiérarchie, liste dans une
    zone de défilement de hauteur `available - 120`, bouton « Masquer » pleine ligne sous chaque
    paramètre exposé, ports écrits avec `{:?}` (« input (Texture) » au lieu du nom traduit), une
    ligne « Sorties : » vide. `component-multi` 03.

### Bibliothèque

24. **Texte d'aide serré** : « Glissez un nœud vers l'éditeur, ou double-cliquez » en petit sur
    deux lignes, collé sous le champ de recherche. `library-tree-search` 01.
25. **Rangées et compteurs** : rangées de 24 + 6 points d'espacement, flèche dessinée à 18 points
    du bord, texte à 26 et 30, compteur (« 52 », « 6 ») en proportionnel 12 à 6 points du bord et
    sous l'ascenseur flottant ; nombres magiques (24, 14, 26, 18, 30, 3,5, 13,5, 12). `library-tree-search` 01, 08.
26. **Dernière ligne coupée en bas** (« Flou par luminance », « Flux optique ») contre la barre
    d'état, sans marge (cadre egui 8 x 2) ni indication de suite ; ascenseur collé aux compteurs.
    `library-tree-search` 01, 07 (1280x720 : `clipped (scroll?) 'Balayage lidar'`).
27. **Recherche bruitée** : « ableton » liste aussi « Tempo », « Script », « Onde », « Mapping de
    pixels » : lettres éparses (a…b…l…e…t…o…n) trouvées dans les mots-clés. `library-tree-search` 08.

### Arborescence

28. **Lignes sélectionnées en pastilles** de la largeur du texte au lieu de lignes pleine
    largeur ; ligne du composant ouvert encadrée seule. `library-tree-search` 14.
29. **Retraits incohérents** : le texte d'un nœud (retrait fixe de 16) ne s'aligne ni sur le nom
    d'un composant (après la flèche et l'icône) ni sur l'icône ; icône de composant à peine visible.
    `library-tree-search` 14.
30. **Champ de recherche puis séparateur** : l'arborescence a un séparateur sous son champ, la
    bibliothèque non. `library-tree-search` 12, 14.

### Banc

31. **Scénarios qui cliquent dans le vide à 1280x720** (`families`, `component-multi`) : voir
    « Avant ». Aucun scénario ne couvrait un réglage lié à un canal ouvert, une couleur liée, les
    images clés, un composant avec paramètres exposés ni un nœud dans un composant.

## Corrections

Aides et jetons ajoutés dans la section `// --- zone: params ---` de `theme.rs` (aucun jeton ni
aide existant modifié) :

- grille des réglages : `PARAM_VALUE_WIDTH` (96, la colonne de valeurs), `PARAM_ACTION` (24, un
  bouton d'action carré), `PARAM_GAP` (4), `PARAM_ROW_GAP` (6), `param_actions_width`,
  `param_action` (bouton icône carré, allumé dans une couleur d'état), `param_action_slot` ;
- `section` (section repliable : titre de section en capitales, flèche, contenu **non** en
  retrait) et `paint_arrow` (flèche dessinée, la même pour sections, bibliothèque, arborescence) ;
- `frame_param_header` (= `frame_card`), `frame_diagnostic` ;
- listes : `LIST_ROW`, `LIST_DOT`, `LIST_STRIPE`, `list_row` (ligne pleine largeur avec les états
  survol / sélection du style), `list_text` (texte raccourci par « … ») ;
- `scroll_list` (zone de défilement à ascenseur plein, qui prend sa propre gouttière, et fondu
  `SCROLL_FADE` en haut et en bas quand la liste continue) ;
- `BINDING_POPUP_WIDTH`, `KEYFRAMES_HEIGHT`.

Hors des fonctions listées, dans `app.rs` : les deux `egui::Panel` latéraux (« tree »,
« parameters ») reçoivent `theme::frame_side_panel()` (deux lignes, dans la fonction de mise en
page de la fenêtre, attribuée à aucune zone) : c'est la cause partagée des défauts 19 et 26.

Grille des réglages (`widget_param`, `control_line`, `inline_line`, `Actions`) :

- réglage à curseur : ligne du libellé, puis curseur + colonne de valeurs (96) + colonne
  d'actions ; nombre sans plage et couleur : libellé et valeur (ou pastille) sur une seule ligne ;
  liste, champs, chemin : ligne du libellé puis contrôle sur la largeur des contrôles. Tous les
  contrôles d'un panneau s'arrêtent au même bord droit, la colonne d'actions est réservée sur
  chaque réglage (case vide pour un réglage non liable) ;
- entiers à plage : curseur sans valeur intégrée + champ de la colonne de valeurs (défaut 1) ;
- décimales : deux pour tout réel, plus seulement si la valeur en a besoin (`decimals`, testé) ;
  degré collé (`unit_suffix`, testé) (défaut 6) ;
- liaison à un canal (`binding::action`) : un bouton lien au bout de la ligne de contrôle, avec
  infobulle (« Lier à un canal (clic droit : apprendre MIDI) ») ; lié, il est allumé dans la
  couleur de modulation et son infobulle dit la source ; un clic ouvre un menu : sources et
  canaux, ou, pour un réglage lié, « Modulé » et la valeur courante, Source, Canal, Échelle,
  Décalage, Borner, Délier, puis Apprendre / Oublier MIDI ; une couleur propose R, G, B, A dans
  le menu. L'état lié reste visible sans ouvrir le menu : libellé vert avec l'icône de
  modulation, ligne « <- LFO lent.value » (« R <- … » par composante) sous le libellé, contrôle
  grisé. Le dépôt d'un fil Canaux sur la ligne et le clic droit « Ajouter au panneau » sont gardés
  (défauts 3, 4, 10) ;
- le résumé « Modulations (n) » est retiré (défaut 5) ; « Exposer sur le composant » devient un
  bouton de la colonne d'actions (allumé quand le réglage est exposé) ;
- en-tête : une carte (`frame_card`), pastille + catégorie + type (identifiant en infobulle, pas
  de répétition pour un composant), bouton épingle carré à droite, nom, chemin, « Aperçu en temps
  réel » dans la carte (défauts 13, 14, 17) ;
- sections « Code », « Réglages », « Résolution » (dans cet ordre) via `theme::section`
  (défauts 11, 15, 16) ; nouveau texte `panel.params.group.settings` (« Réglages » / « Settings ») ;
- encadrés d'erreur via `frame_diagnostic` (défaut 18) ; panneau défilant via `scroll_list`
  (défaut 20) ;
- sélection multiple : « Paramètres communs » puis « Nœuds sélectionnés » (lignes cliquables : ne
  garder que ce nœud), notes « lié » et « valeurs différentes » traduites sous le réglage
  (défauts 21, 22) ;
- composant : sections « Paramètres exposés » (bouton masquer dans la colonne d'actions) et
  « Ports » (types traduits, « aucun ») (défaut 23).

Bibliothèque (`catalog.rs`) : aide déplacée dans l'infobulle du champ et de chaque ligne,
rangées `list_row` de `CONTROL_HEIGHT` sans espacement, bande, flèche, pastille et texte aux
jetons, compteur en mono à `SPACE_M` du bord, `scroll_list` (défauts 24 à 26). Recherche
(`search.rs`) : dès qu'un type contient la requête entière (nom, identifiant, mots-clés,
catégorie), les correspondances par lettres éparses sont écartées (défaut 27 ; les tests `search`
et `catalog` passent).

Arborescence (`tree`, `line_tree`, `tree_icon`) : lignes `list_row` pleine largeur, colonne de
flèche, colonne d'icône (icône de composant, ou pastille de catégorie d'un nœud), texte au même
bord pour une profondeur ; la flèche replie, le nom entre ; pas de séparateur sous le champ
(défauts 28 à 30).

Éditeur d'images clés : courbe sur une seule surface en creux (sans bordure), jetons, champs t / v
de même largeur.

Banc (défaut 31) : `key f` (cadrer tout) en tête de `families`, `component-multi` et
`demo-shader` ; nouveau scénario `bindings` sur `scripts/gui-test/audit/params/params.projekt`
(couleur à deux composantes liées et son menu, LFO et son menu de liaison, images clés,
composant à paramètres exposés, nœud dans le composant avec une liaison et le bouton
d'exposition).

## Après

Rapport du détecteur (binaire de cette branche, `target/ui-audit-after/`) : **6 défauts, 61
marqués, 0 scénario en échec** (avant : 14 défauts, 31 marqués, 2 échecs ; le nombre de marqués
monte parce que le scénario `bindings` est nouveau et que les scénarios ont deux étapes de plus).

- 1280x720 : 3 défauts / 25 marqués / 0 échec ; 1600x900 : 3 / 36 / 0.
- Les 6 défauts restants sont tous `overlap 'Analyse audio (sortie système)' / 'output'`
  (`texture-component` 00 et 09, `library-tree-search` 00), couche de l'éditeur (`backg 9473`) :
  titre et port de sortie d'un nœud du projet soleil, dessinés par l'éditeur de nœuds. **Exception
  justifiée** : zone **node-editor**, hors de cette tâche. L'`overlap 'azimuth' / '100.0'` du corps
  d'un nœud Caméra a disparu avec le cadrage des scénarios.
- Les défauts de la barre d'outils à 1280x720 (zone bars) ont disparu (corrigés par la zone bars).
- Les marqués « check » restants sont tous `clipped (scroll?)` : la dernière ligne visible d'une
  liste qui défile (« Incrustation couleur » dans la bibliothèque, « Muet », « Rotation
  automatique… » ou « Nombre de couleurs » dans le panneau), désormais **sous le fondu** de
  `scroll_list` qui signale la suite ; ce n'est plus une ligne coupée sans indication. Les autres
  sont des `elided` volontaires (noms raccourcis par « … » avec le nom entier en infobulle) et des
  `canvas` (contenu dessiné des nœuds).

Ce que montrent les captures « après » (`target/ui-audit-after/<taille>/params/<scénario>/`) :

| Défauts | Où le voir | Constat |
|---|---|---|
| 1, 2, 7, 9 | `families` 05, 07, 13, 15 ; `demo-shader` 05, 07 | colonne de valeurs de 96 points au même bord droit pour curseurs, entiers, listes, champs, chemin et pastilles ; nombres sans plage sur une ligne ; cases à cocher au pas `PARAM_ROW_GAP` |
| 3, 4, 10 | `bindings` 05 à 17, `families` 05 | un bouton lien carré par réglage ; lié : bouton allumé, libellé vert, « R <- LFO lent.value » / « B <- … » sous le libellé ; menu compact (sources, canaux, réglages de la liaison, Délier, MIDI) ; un nœud ne se propose plus comme sa propre source (`bindings` 16) |
| 5, 15 | toutes les captures du panneau | plus de résumé « Modulations », plus de section « Paramètres » sous le titre |
| 6 | `families` 05, 11 ; `demo-shader` 05 | deux décimales partout (« 1.00 Hz », « 180.00° »), plus seulement si la valeur en a besoin |
| 8 | `texture-component` 03 ; `bindings` 05 | pastilles au contour `BORDER_NODE`, largeur de la colonne de valeurs |
| 11 | `demo-shader` 07 | section « Code » en tête |
| 12 | code | aucun nombre en dur dans les fonctions de la zone : jetons de `theme.rs` |
| 13, 14, 17 | `families` 05 à 15 ; `component-multi` 05 | carte d'en-tête neutre, épingle carrée à droite, « Aperçu en temps réel » dans la carte, type non répété |
| 16 | `families` 05 | sections en capitales au bord gauche des réglages, sans retrait ni trait |
| 18 | `texture-component` 10 | encadré « Aucun son » via `frame_diagnostic` |
| 19 | `component-multi` 00 | message en `TEXT_SOFT` à la marge du panneau |
| 20 | `families` 07 (1280x720), `texture-component` 04 | ascenseur plein dans sa gouttière, fondu en bas quand la liste continue |
| 21, 22 | `texture-component` 13, `component-multi` 10 | « Paramètres communs » puis « Nœuds sélectionnés » cliquables |
| 23 | `component-multi` 05 ; `bindings` 21 | « Paramètres exposés » (bouton masquer), « Ports » aux types traduits |
| 24 à 26 | `library-tree-search` 01, 04 | rangées de `CONTROL_HEIGHT`, flèche, pastille et texte alignés, compteur mono hors de l'ascenseur, fondu en bas |
| 27 | `library-tree-search` 08 | « ableton » : seuls les types qui contiennent le mot (dont ceux qui le portent dans leurs mots-clés) |
| 28 à 30 | `library-tree-search` 12, 14 | lignes pleine largeur, icônes et texte alignés par profondeur, pas de séparateur |
| 31 | rapport | 0 scénario en échec aux deux tailles ; `bindings` couvre les cas manquants |

Restent hors de cette zone (signalés, non corrigés ici) : le bouton « Cadrage » de la
visionneuse (zone viewer), les unités « BPM » / « bpm » qui viennent des définitions de nœuds, et
« N nœud(s), N paramètre(s) exposé(s) » dans le corps du nœud composant (zone node-editor). Les
onglets « Bibliothèque / Arborescence » et « Éditeur / Visionneuse » sont désormais à la même
hauteur grâce au cadre `frame_side_panel` (`app/ui.rs` non modifié).

Vérifications : `cargo test -p projekt-app --lib --quiet binding` (10 tests) et
`cargo test -p projekt-i18n --quiet` passent ; tests ajoutés
`numeric_fields_show_two_decimals_and_more_only_when_needed` et
`the_action_column_is_as_wide_as_its_buttons`.

## Expressions

Saisie des expressions (`docs/dev/td/expressions.md`) dans le panneau. Champ, brouillons et complétion : `expression_field.rs` ;
menu et état du bouton : `binding.rs` ; lignes : `ExpressionTyping` dans `app.rs`. Scénario :
`scripts/gui-test/audit/params/expressions.scenario` sur `expressions.projekt`.

### Une ligne sous expression

| Partie | Rendu |
|---|---|
| Ligne du libellé | libellé, puis valeur en direct contre le bord droit de la colonne de valeurs (deux décimales fixes, unité) ; une couleur montre une pastille, une liste son choix |
| Ligne de contrôle | champ de l'expression à la place du curseur, police de code, passe à la ligne si le texte est long |
| Sous le champ | l'erreur, « Colonne 9 : nom inconnu « oops » » (avec la ligne si le texte en a plusieurs) ; le mot fautif est souligné |
| Composantes | une ligne par composante calculée (R, G, B, A ou X, Y, Z) sous le contrôle ; les composantes d'un vecteur sans expression restent réglables |

Le bouton au bout de la ligne montre l'état :

| État | Bouton |
|---|---|
| Valeur saisie | lien gris (fonction grise si aucun canal ne peut piloter le réglage : case, liste, texte) |
| Lié à un canal | lien vert |
| Expression | fonction verte |
| Expression en erreur | triangle rouge |

L'erreur d'une expression est retirée de l'encadré d'avertissement en haut du panneau : elle n'y est pas répétée.

### Gestes

- `=` en tête d'un champ numérique ouvre le champ de l'expression ; dans un champ de vecteur, celle de la composante.
- Entrée ou perte du focus valide : une seule étape d'annulation. Échap abandonne. Maj+Entrée passe à la ligne.
- Un texte vidé puis validé retire l'expression ; vidé puis quitté, il ne change rien.
- Un texte que le graphe refuse (nœud absent, cycle) reste dans son champ avec la raison ; il n'est jamais perdu en silence.
- Complétion : variables et fonctions en tapant, nœuds puis canaux dans `ch(`. Tab prend la proposition. Entrée la prend
  dans `ch(` ou après une flèche, sinon elle valide. Ctrl+Espace propose tout.
- Menu du bouton : « Calculer par une expression (=) », « Remplacer par une expression » (part de l'équivalent de la liaison),
  « Modifier l'expression », « Retirer l'expression ». Une couleur ou un vecteur propose ses composantes, puis « Toutes ».

### Jamais de perte silencieuse

| Geste | Sur un réglage sous expression |
|---|---|
| Apprendre MIDI (panneau, widget) | l'entrée devient « Remplacer l'expression par un contrôle MIDI », et une notification rappelle Ctrl+Z |
| Dépôt d'un câble | l'expression est montrée et la question posée avant de remplacer |
| Panneaux de contrôle | le widget montre la valeur calculée en lecture seule, et dit pourquoi |
| Fenêtre Cadrage | le réglage de caméra calculé n'est pas écrit |
| Sélection multiple | le réglage est grisé, avec la raison |

### Résultat du banc

`sh scripts/ui-audit.sh params`, sept scénarios par taille :

| Taille | Défauts | Marqués à vérifier | Scénarios en échec |
| --- | --- | --- | --- |
| 1600x900 | 0 | 24 | 0 |
| 1280x720 | 0 | 29 | 0 |

Captures recadrées regardées aux deux tailles pour `expressions` : complétion des nœuds et des
canaux, valeur en direct, erreur avec sa colonne et le mot souligné, menus du bouton, composante G
d'une couleur, centre X d'un vecteur, couleur entière, badge du nœud. À 1280x720 seulement : les
captures du panneau des autres scénarios, le texte refusé, et le câble déposé sur un réglage sous
expression (question, « Remplacer », puis Ctrl+Z qui rend l'expression), joué par un scénario
temporaire car il vise des coordonnées.

Corrigé en regardant : le guillemet fermant d'un message d'erreur passait seul à la ligne (espaces
insécables), et le menu annonçait `=` sur des réglages sans champ numérique.
