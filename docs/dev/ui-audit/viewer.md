# Zone viewer : visionneuse, aperçus, mapping et cadrage

Fichiers : `mapping.rs`, `mapping/geometry.rs`, `framing.rs`, `framing/gizmo.rs`,
`preview_modes.rs` ; dans `app.rs` les fonctions `viewer` et `viewer_mapping_button`
(`show_outputs` n'avait rien à corriger, voir plus bas) ; aides et jetons dans la section
`// --- zone: viewer ---` de `theme.rs` ; clés `panel.viewer.*`, `mapping.*`, `framing.param.*`
des catalogues fr et en.

Scénarios : `scripts/gui-test/audit/viewer/` :

- `viewer-modes` : onglet Visionneuse sans nœud, puis avec « Rendu 3D », puis chaque mode
  d'aperçu (Sortie seule, Figés, Tous en temps réel, Au survol).
- `mapping` : projet de test du mapping, « Mode mapping » sur la visionneuse, mire (G), mire
  enlevée (G), chaque cible (Tab : Fondu, Masque, Grille, Coin 4 points), survol de l'image, Échap.
- `framing` : fenêtre « Cadrage : Rendu 3D » ouverte depuis le panneau de paramètres.

Les scénarios d'origine échouaient à 1280x720 (nœud hors de l'éditeur, modes d'aperçu repliés en
liste) et à 1600x900 pour `mapping` (« Sortie 1 » hors champ) : ils commencent maintenant par
`key Home` (cadrer tout le graphe) et cliquent deux fois chaque mode (le premier clic ouvre la
liste à 1280x720, comme `bars/toolbar-transport`). `mapping` passe aussi par toutes les cibles et
enlève la mire, ce qui a révélé le défaut 13.

## Bilan du détecteur

| | 1600x900 | 1280x720 |
| --- | --- | --- |
| Avant (scénarios d'origine) | 5 défauts, 9 marqués, 1 échec | 1 défaut, 16 marqués, 3 échecs |
| Avant (scénarios corrigés, binaire d'origine, `target/ui-audit-before`) | 5 défauts, 11 marqués | 2 défauts, 16 marqués |
| Après (`target/ui-audit`) | 4 défauts (exception 1), 11 marqués | **0 défaut**, 16 marqués |

Toutes les vérifications des scénarios passent aux deux tailles. Aucun défaut ni aucune marque
ne vient d'un écran de la zone (visionneuse, mapping, fenêtre de cadrage) : les 4 défauts restants
sont l'exception 1, les marques sont celles d'autres zones (`clipped (scroll?)` de la dernière
ligne de la bibliothèque et du panneau de paramètres, zone params ; `clipped (canvas)` des
légendes de nœuds coupées par le bord de l'éditeur, zone node-editor).

## Structure commune

- **Image à son rapport d'aspect** : `theme::paint_image_fit` peint l'image centrée au plus grand
  rectangle de son rapport (`theme::fit_ratio`, testée) sur des bandes neutres `LETTERBOX`
  (`BACKGROUND_HOLLOW`), jamais le noir de l'image : on voit où l'image s'arrête, même noire. La
  visionneuse et la vue du cadrage passent par elle. La fenêtre de sortie garde des bandes noires
  (c'est le projecteur) et sa propre mise à l'échelle au rapport (`adjust`), inchangée.
- **Retrait de la visionneuse** : l'image est posée à `VIEWER_INSET` (`SPACE_L`) du bord des
  bandes, de quoi loger entière une poignée de mapping survolée sur le bord de l'image (test
  `handles_fit_in_the_viewer_inset`).
- **États visibles** : `theme::state_tag` (texte petit de la couleur de l'état sur un fond
  teinté) pour « Mire affichée » (`ACCENT`), « Image figée » (`WARNING`), « Fenêtre de sortie
  fermée » (`TEXT_SOFT`). Un état n'est plus collé à la fin d'une phrase.
- **Texte sur une image** : `theme::paint_overlay` (bandeau noir translucide `OVERLAY`, marge
  `SPACE_M` x `SPACE_XS`, lignes repliées à la largeur donnée) pour l'aide du mapping dans la
  fenêtre de sortie et l'état du vol dans le cadrage.
- **Jetons de la zone** (section viewer de `theme.rs`, aucun jeton commun modifié) :
  `LETTERBOX`, `VIEWER_INSET`, `HANDLE_RADIUS`, `HANDLE_HALO`, `HANDLE_RING_GAP`, `MIRE_OUTLINE`,
  `OVERLAY`, `GIZMO_BALL`, `GIZMO_BUTTON`, `GIZMO_ICON`, `FRAMING_SIDE_WIDTH`, `FRAMING_SIZE`,
  `FRAMING_MIN_SIZE`, tous dérivés de l'échelle commune.

## Défauts relevés et corrections

Chaque « après » a été regardé sur la capture entière puis recadrée et agrandie x2 (x3 pour les
poignées), avant et après côte à côte.

### Visionneuse

1. **Nom du nœud en double** (`viewer-modes`, étape 09) : « Rendu 3D » en gras en tête de la
   visionneuse alors que le panneau de paramètres, à droite, le nomme déjà. Après : le nom n'est
   écrit que si le panneau montre un autre nœud (panneau épinglé, mapping d'une sortie non
   sélectionnée) ; sur les captures 09 et 14 l'en-tête commence par la taille de l'image.
2. **Aucune information sur l'image** (`viewer-modes` 09) : image sur fond noir, sans taille.
   Après : « 1920 × 1080 px » en petit et adouci en tête (infobulle : rapport d'aspect et bandes),
   aligné sur le bord gauche des bandes (x = 258 à 1600x900).
3. **Bandes noires indiscernables d'une image sombre** (`viewer-modes` 09, `mapping` 08) : la
   zone entière peinte `Color32::BLACK`. Après : bandes `LETTERBOX` à coins `RADIUS_SMALL`,
   image en retrait de `VIEWER_INSET` ; recadrage x2 : la limite de l'image (le fond bleu nuit du
   rendu, le noir du projet de mapping) se lit nettement sur les bandes, à 1600x900 comme à
   1280x720 (bandes latérales du rendu 16:9 dans un panneau plus carré).
4. **Mode « Figés » sans retour** (`viewer-modes` 13-14) : la visionneuse n'est plus recalculée
   dans ce mode (sélection ni continue ni animée) et rien ne le dit : on croit le projet arrêté.
   Après : étiquette « Image figée » (`WARNING`, infobulle : cocher « Aperçu en temps réel » ou
   changer de mode), seulement dans ce cas (`preview_modes::viewer_frozen`, testée et
   recoupée avec `needs`) ; absente aux étapes 11-12, 15-17.
5. **Sortie dont la fenêtre est fermée** (`mapping` 08, état initial « sortie 0 i/s ») : rien ne
   le disait dans la visionneuse. Après : étiquette « Fenêtre de sortie fermée » (`TEXT_SOFT`,
   infobulle : cocher « Fenêtre de sortie »).
6. **Bouton « Mode mapping » qui change de place** (`viewer-modes` 03 et 09) : seul en haut à
   gauche sans nœud, après le nom avec un nœud. Après : toujours à droite de la ligne d'en-tête,
   bord droit du bouton aligné sur le bord droit des bandes (x = 1288 à 1600x900).
7. **Couleurs et tailles hors charte** : erreur en `from_rgb(255, 130, 130)`, « Ce nœud n'a pas
   de texture » en 14 points gris, message vide en couleur de texte. Après : `ERROR_TEXT` (et
   seulement si le panneau montre un autre nœud, sinon l'erreur y est déjà), `TEXT_BODY` /
   `TEXT_SOFT`, message « Sélectionnez un nœud… » en `TEXT_SOFT` (étape 03).

### Mode mapping

8. **Aide coupée à droite** (`mapping` 09-10 à 1280x720, détecté `clipped`) : « Mode mapping -
   cible : Fondu - Tab : … - Échap ou M : quitter  |  Mire affichée » sur une seule ligne non
   repliée. Après : 0 défaut ; dans la visionneuse, barre du mode sur une ligne repliable
   (1280x720, étape 18 : « Cible : Coin 4 points » + touches tiennent sur une ligne, l'avertissement
   passe à la ligne suivante).
9. **État de la mire collé à l'aide** (`mapping` 10) : « … quitter  |  Mire affichée ». Après :
   étiquette « Mire affichée » en accent juste après la cible (étape 10), absente à l'étape 14
   (mire enlevée).
10. **Aide peinte sur l'image** (`mapping` 08-10) : bandeau posé à 10 points du coin, en
    13 points, décalages 16/8/4 écrits en dur, sur la bande noire au-dessus de l'image. Après :
    dans la visionneuse, l'aide est une barre au-dessus de l'image (cible en gras, état, touches
    en petit adouci, avertissement `WARNING`), rien ne recouvre l'image. Dans la fenêtre de
    sortie (plein écran du projecteur, pas de place hors de l'image), le bandeau reste en
    surimpression mais passe par `paint_overlay` : replié à la largeur de la fenêtre, état et
    avertissement sur leurs lignes, jetons.
11. **Poignées coupées par le bord** (`mapping` 08-10, recadrage x3 à x = 240-380) : la poignée du
    milieu gauche du Fondu et celles du haut, posées sur le bord de l'image, n'étaient visibles
    qu'à moitié (l'image touchait le bord de la visionneuse). Après : étapes 10, 16 (Grille, 12
    poignées sur les bords), 18 : chaque poignée est entière, avec son anneau sombre, dans la
    bande de `VIEWER_INSET`.
12. **Poignées hors palette et nombres magiques** : orange `from_rgb(255, 170, 40)` local, rayons
    5/6, épaisseurs 1/1,5/2,5/3, contour de mire 3. Après : sélection et survol en `ACCENT` (le
    même état sélectionné que partout), `HANDLE_RADIUS` (5), survol + `STROKE_STRONG`, anneau à
    `HANDLE_RING_GAP`, halo `HANDLE_HALO`, lignes `STROKE_ACCENT`, mire `STROKE` et
    `MIRE_OUTLINE` ; tolérances de saisie dérivées (`2 x HANDLE_RADIUS`, `SPACE_S`). Recadrage x3 :
    poignée blanche cerclée de noir, lisible sur la mire blanche comme sur l'image sombre.
13. **Tab ne change pas de cible, et le clavier est perdu** (`mapping` 11-20, avant) : dans la
    visionneuse, Tab donnait le focus egui au premier widget de l'image (le menu « Fichier »,
    surligné sur la capture 1280x720 étape 14, puis « Vue » à l'étape 20), la cible restait
    « Fondu » (textes des étapes 11 à 20) et G ne retirait plus la mire (étape 14) : dès qu'un
    widget a le focus, les touches n'appartiennent plus au mode. Les flèches faisaient de même
    (déplacement du focus en fin d'image). Après : `Mapping::viewer_keys` rend le focus pris par
    Tab ou une flèche et annule le déplacement tant que les touches étaient au mode (un champ de
    texte focalisé à la souris garde le clavier) ; test `tab_and_arrows_stay_with_the_mode_on_the_viewer`
    (échoue sans la correction). Captures : étape 12 « Cible : Masque », 14 mire enlevée, 16
    « Cible : Grille », 18 « Cible : Coin 4 points » avec l'avertissement, aucun menu surligné.

### Cadrage 3D

14. **Fenêtre par-dessus les barres** (`framing` 06-07) : « Cadrage : Rendu 3D » s'ouvrait en
    haut à gauche, sur la barre de menus et la barre d'outils. Après : placée comme les autres
    fenêtres (zone windows) dans `theme::work_area`, centrée, cadre `frame_window`, taille
    `FRAMING_SIZE` bornée par la zone ; agrandie, elle prend la zone de travail. 1600x900 : x 235-1365,
    y 161-805 ; 1280x720 : x 75-1205, y 118-670 : barres visibles.
15. **Libellés à rallonge et ligne coupée** (`framing` 07) : « Azimut (-360 à 360 degrés) »,
    « Champ de vision (5 à 120 degrés) »… sur deux lignes serrées, « Roulis » en fin de ligne et
    sa plage « (-180 à 180 degrés) » au début de la suivante, séparée de sa valeur. Après :
    libellés courts (`framing.param.*`), le libellé long avec sa plage en infobulle ; chaque
    libellé reste avec sa valeur quand la ligne se replie, toutes les valeurs ont la largeur
    `FIELD_NUMBER_WIDTH` : les huit réglages tiennent sur une ligne aux deux tailles (recadrage x2).
16. **Aide coupée sur l'image** (`framing` 06-07, détecté `clipped` aux deux tailles) : « Clic
    gauche : vol … F : recentrer » peinte en bas de la vue, coupée à droite. Après : sous la vue,
    repliée à sa largeur, `TEXT_SMALL` adouci ; 0 défaut.
17. **Colonne de droite** (`framing` 07) : titres « Points de vue » / « Images clés » en corps
    gras, séparés par un trait ; largeurs 130/140 en dur pour les champs ; colonne de 250 + 8.
    Après : titres de section de la charte (`window_section`), plus de trait (une seule
    séparation), notes vides en `window_note`, champ « Nom de la vue » qui prend la largeur
    laissée par son bouton (`row_from_right`), colonne `FRAMING_SIDE_WIDTH` à `GUTTER` de la vue.
18. **Guizmo en nombres magiques** (`framing` 07) : boule 42, boutons 38, écart 6, marge 10,
    rayon 8, étiquettes d'axe en 11 points, icônes en 20, épaisseurs 1/1,5/2. Après :
    `GIZMO_BALL`, `GIZMO_BUTTON`, `SPACE_S`, `SPACE_M`, `RADIUS_LARGE`, `TEXT_MIN`, `GIZMO_ICON`,
    `STROKE*` ; recadrage x2 avant/après : même disposition (boule, grille 2 x 2 d'écarts égaux),
    icônes lisibles, rien ne déborde de la vue.
19. **Vue du cadrage** : fond `BLACK` sous l'image et repère central en dur. Après :
    `paint_image_fit` (bandes neutres, visibles à 1280x720 de part et d'autre du rendu 16:9),
    repère en `SPACE_S` / `STROKE`. L'état du vol (« Vol : … - Échap ou clic droit pour sortir »,
    14 points blancs sans fond) passe par `paint_overlay` : le banc ne capture pas le vol (curseur
    capturé), vérifié à la lecture du code.
20. **Bouton « Cadrage » du panneau** : `add_space(4.0)` sous le bouton. Après : `SPACE_XS`.

### Fenêtres de sortie

`show_outputs` (fenêtre par sortie, choix de l'écran, plein écran) : l'image y est déjà à son
rapport d'aspect sur du noir, ce qu'il faut pour un projecteur ; la taille de départ 960 x 540
est celle d'une fenêtre système, pas un espacement de l'interface. Seul son bandeau de mapping
changeait (défaut 10). Le choix de l'écran est dans le panneau de paramètres de la sortie
(« Écran », zone params) et dans le menu Projection (zone windows). Le banc n'ouvre pas de
fenêtre de sortie (fenêtre système à part) : le bandeau `paint_overlay` y a été vérifié à la
lecture du code et partage l'aide de la vue du cadrage.

### Vue de performance

L'aperçu de la vue de performance est dans la zone panels. `theme::fit_ratio` et
`theme::paint_image_fit` sont disponibles pour qu'elle montre l'image au même rapport d'aspect,
sur les mêmes bandes neutres.

## Exceptions justifiées

1. **`mapping`, étape 00, 1600x900 : 4 `clipped`** (« Ouvrez la Sortie 1 (plein écran… », « B -
   Masque seul et Image large pour l'assistant »). C'est l'éditeur de nœuds avant la première
   action du scénario : un commentaire et le titre d'un cadre du projet de test, coupés par le
   bord droit du canevas (l'éditeur n'est pas encore cadré, `key Home` vient à l'étape 02). Ces
   textes sont peints sur la couche du milieu, que le détecteur ne marque pas `canvas` comme les
   légendes des nœuds. Zone node-editor (`comments.rs`, marquage du détecteur), pas un écran de
   la visionneuse ; la capture 00 est prise d'office avant toute action, le scénario ne peut pas
   l'éviter. Absent dès l'étape 03 et à 1280x720.
