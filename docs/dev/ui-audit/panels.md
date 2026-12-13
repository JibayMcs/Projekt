# Audit de la zone panels

Zone : `panels/**`, `performance_view.rs`, `performance_view/**` (voir `CHARTE.md`). Scénarios :
`scripts/gui-test/audit/panels/` (`panels-window`, `performance-view`, `performance-empty`), joués
par `sh scripts/ui-audit.sh panels` à 1600x900 et 1280x720.

## Avant

Rapport du détecteur (binaire du commit b1af24d) : **8 défauts, 0 marqué, 0 scénario en échec**,
tous à 1280x720 :

- 6 défauts de la barre d'outils de l'éditeur (étape 00 de chaque scénario : `offscreen (shape)
  [0,29 1349x44]` et `overlap 'Ableton : en attente de Projekt Link' / 'NN i/s'`) : zone **bars**,
  hors de cette tâche ;
- 2 défauts propres à la zone : `performance-view` étape 09, `overlap '2.0' / '77 i/s'` et
  `overlap '77 i/s' / 's'` : la barre de la vue de performance est plus large que la fenêtre, le
  groupe d'indicateurs (calé à droite) est peint sur le champ de durée du noir.

## Défauts relevés

Les numéros d'étape renvoient aux captures `target/ui-audit/<taille>/panels/<scénario>/NN-*.png`.

### Widgets des panneaux (`panels/play.rs`)

1. **Double bordure des pads** (Rose, Bleu, Vert) : une case (fond nœud, bordure, rayon 8) contient
   une face colorée arrondie ; pad allumé (Bleu, `performance-view` 10 et 11) : contour bleu de la
   case ET face bleue. `performance-view` 03 à 13, 1600x900 et 1280x720.
2. **Double bordure du bouton et de l'interrupteur** (« FLASH », « Plein ») : case grise bordée,
   face encadrée (trait 1,5) dedans. `performance-view` 03, `panels-window` 04.
3. **GO et RETOUR à trois niveaux de cadre** : case, face encadrée verte ou rose à l'intérieur.
   `performance-view` 03 à 11.
4. **Marges intérieures inégales** : la face est en retrait de 8 sur les côtés, de 8 + 2 en haut
   et 6 + 2 en bas ; le texte de l'interrupteur (« ON »), « Début de liste » / « 1 / 4 » de RETOUR
   et « Montée » / « 1 / 4 » de GO sont posés à 2 à 4 points du bas de la face.
   `performance-view` 07, `panels-window` 04.
5. **Tailles de texte hors charte et variables** : la taille est calculée depuis la case
   (`0,2 x` le petit côté, de 12 à 22) puis rétrécie au demi-point : « Taille X » (environ 11) et
   « Rotation » (16) dans la fenêtre Panneaux, `panels-window` 04 ; valeurs en mono de tailles
   différentes (« 0.35 » petit, « 0.50, 0.50 » grand) ; « ON » et légendes à 0,8 x (sous
   `TEXT_MIN`, environ 10 points dans la fenêtre). Taille minimale `MIN_FONT` à 9,5 < `TEXT_MIN`.
6. **Fader vertical incohérent avec l'horizontal** : poignée de 60 % de la largeur de la case
   (20 à 56) en vertical, de 60 % de la hauteur en horizontal ; piste de 8. `performance-view` 03.
7. **Fader horizontal aligné autrement** : libellé en haut à gauche, valeur en haut à droite,
   piste au milieu, alors que les autres widgets à en-tête ont le libellé centré et la valeur en
   bas. `performance-view` 03 (« Vitesse fond »).
8. **Pavé XY encadré dans sa case** : fond creux plus un contour (trait 1) dans la case bordée :
   deux bordures parallèles. `performance-view` 03.
9. **Nombres magiques** : rayons 8 et 4, traits 1 / 1,5 / 2 / 3, marges 6 / 8 / 2, couleur de
   survol écrite en dur (44, 46, 54), vert de GO hors palette (90, 200, 110).
10. **Titre du panneau** (étiquette « Projekt 0.15 : panneau de test ») : taille calculée
    (0,6 x la hauteur, jusqu'à 28), hors hiérarchie, différente dans la fenêtre (environ 26) et
    dans la vue (17). `panels-window` 04, `performance-view` 03.

### Grille (`panels/window.rs`)

11. **Gouttières inégales** : 6 entre les cases, 4 entre une case et le bord du fond noir du
    panneau, 8 entre le panneau et l'aperçu ; dans la fenêtre, la marge de la fenêtre (12) s'ajoute.
    `performance-view` 03, `panels-window` 04.
12. **Grille qui ne remplit pas la largeur** : cases carrées, leur taille suit la plus petite des
    deux dimensions ; à 1600x900 une colonne vide d'environ 60 points à droite de « FLASH », à
    1280x720 environ 85. `performance-view` 03 et 07.
13. **Cadre dans un cadre** : le panneau a son propre fond noir arrondi (rayon 8, marge 4), posé
    dans la zone de la vue ou dans la fenêtre.
14. **Fenêtre Panneaux : la grille déborde** : la fenêtre s'ouvre à 620 x 460 dans l'éditeur, la
    grille garde la taille de cellule de la largeur, « Vitesse fond » est coupé en bas, un ascenseur
    apparaît. `panels-window` 04 (1600x900 et 1280x720).
15. **Fenêtre Panneaux sous le cadre « Scène » de l'éditeur** : le commentaire « Scène » (rose)
    est peint par-dessus la fenêtre (son contour traverse « Set » et la grille). Le fond du
    commentaire est peint sur une couche brute `Middle` (zone node-editor), qui passe au-dessus des
    fenêtres `Middle`. `panels-window` 04 à 08.
16. **Mode édition : sélection en double contour** : la case sélectionnée reçoit un second contour
    extérieur (+2 points, rayon 9) autour de sa propre bordure ; le fantôme de déplacement a un
    rayon 8 et un trait 2 en dur. `panels-window` 06.
17. **Indication MIDI en attente** : contour de 3 points et texte de 13 points en dur.

### Vue de performance (`performance_view.rs`)

18. **Barre trop large à 1280x720** : le contenu dépasse, les indicateurs sont peints sur le
    champ « 2.0 s » (détecteur, étape 09). La barre de progression du fondu (70 points) ajoute
    encore de la largeur pendant le fondu.
19. **Barre sans gouttière régulière** : séparateurs collés aux libellés, groupes de largeurs
    variables, libellés « Courante : » / « Suivante : » et noms tronqués à 16 caractères sans
    infobulle. `performance-view` 03.
20. **Onglet « Set » isolé** au-dessus du panneau alors que le projet n'a qu'un panneau (information
    sans action). `performance-view` 03, `performance-empty` 07 (« Jeu »).
21. **Aperçu sans légende** : rectangle noir à rayon 8 en dur, texte vide en 15 points (hors
    hiérarchie) ; « Cues » en corps gras au lieu d'un titre de section, collé à l'aperçu.
    `performance-view` 03, `performance-empty` 03.
22. **Liste des cues : deux états voisins presque identiques** : la cue courante a un fond bleu,
    la suivante un cadre bleu ; marges intérieures (6, 3) et rayon 4 en dur. `performance-view` 07.
23. **Projet sans panneau** : la question de confirmation et « Créer » / « Annuler » posés en haut
    à gauche, les boutons alignés à gauche sous un texte centré, sans surface.
    `performance-empty` 05.
24. **Panneau de jeu vide** : l'aide « Pour ajouter des widgets… » en couleur d'accent rose (un
    texte d'aide n'est pas un élément actif) dans un grand fond noir. `performance-empty` 07.

## Corrections et constat après

Aides ajoutées dans la section `// --- zone: panels ---` de `theme.rs` (aucun jeton existant
modifié) : `CELL_PADDING` (`SPACE_S`), `FADER_TRACK` (`SPACE_M`), `FADER_HANDLE`
(`CONTROL_HEIGHT` x `SPACE_L`), `FACE_TEXT` (`TEXT_TITLE`, `TEXT_HEADING`, `TEXT_BODY`),
`HEADER_TEXT` (`TEXT_BODY`, `TEXT_SMALL`), `PANEL_ICON` (`SPACE_XL`), `frame_panel_grid()` (fond
creux, rayon `RADIUS`, marge `GUTTER`, sans bordure) et `paint_cell()` (la surface unique d'une
case : fond et contour `RADIUS`).

Captures regardées en entier puis recadrées et agrandies x2
(`convert in.png -crop WxH+X+Y -scale 200% out.png`, dans `target/ui-zoom/`, non versionné) :
`performance-view` 03, 07, 10, 11 et `panels-window` 04, 06, 08 aux deux tailles,
`performance-empty` 03, 05, 07 aux deux tailles.

1. **Corrigé.** La case EST le pad : un fond (teinte du preset à 35 %, 50 % au survol, 70 %
   enfoncé) et un contour `STROKE`. Allumé : fond plein de la couleur du preset, contour
   `STROKE_STRONG` clair. Recadrage x2 de « Vert », RETOUR, GO (`performance-view` 07, 1600x900) :
   un seul trait par case ; « Bleu » allumé (10) : un seul contour blanc, plus de bord bleu en double.
2. **Corrigé.** Bouton et interrupteur : la case est la face (éteint : fond nœud, contour de sa
   couleur ; allumé : fond plein). « FLASH » et « Plein » n'ont plus qu'un contour.
3. **Corrigé.** GO : fond `OK`, contour `OK` ; RETOUR : fond nœud, contour de sa couleur. Plus de
   face intérieure.
4. **Corrigé.** Marge `CELL_PADDING` égale sur les quatre côtés ; le nom et ses petites lignes
   (« ON », cue visée, position) forment un bloc centré dans la case, à `SPACE_2XS` l'une de
   l'autre : plus rien n'est posé contre le bas. Une petite ligne qui ne tient pas est retirée
   (jamais coupée) et passe dans l'infobulle ; le nom garde sa place en priorité
   (`face_layout`, testé).
5. **Corrigé.** Tailles de la charte seulement : nom sur une face pris dans `FACE_TEXT`, en-tête
   dans `HEADER_TEXT`, valeurs en `TEXT_MONO`, petites lignes en `TEXT_SMALL`, taille minimale
   `TEXT_MIN`. Une ligne à une taille plus petite est préférée à deux lignes (`fit_steps`, testé).
   Toutes les faces d'un panneau prennent la même taille, et tous les en-têtes la même
   (`panel_text` : la plus petite de chaque rôle). Après : « Taille X », « Rotation », « Position »,
   « Vitesse fond » à la même taille ; « 0.35 », « 0.50, 0.50 », « 0.20 » en mono de même taille
   (`panels-window` 04 et 08).
6. **Corrigé.** Piste `FADER_TRACK` et poignée `FADER_HANDLE` identiques en vertical et en
   horizontal (la poignée se réduit à la hauteur de la rangée dans une case basse, jamais hors de
   la case, `panels-window` 08 à 1280x720).
7. **Corrigé.** Le fader horizontal a son nom centré en haut comme les autres ; sa valeur est au
   bout de sa piste, sur la même ligne (la valeur en bas laisserait une rangée vide dans une case
   d'une seule rangée).
8. **Corrigé.** Le pavé XY est un champ creux (`BACKGROUND_HOLLOW`, rayon `RADIUS_SMALL`) sans
   contour.
9. **Corrigé.** Rayons, traits, marges et couleurs viennent des jetons ; survol =
   `hovered.weak_bg_fill` du style ; GO = `OK`.
10. **Corrigé.** Une étiquette sans couleur propre s'écrit en `TEXT_HEADING`, couleur
    `TEXT_HEADER` (titre du panneau), sans surface ; une couleur choisie par l'utilisateur est
    gardée.
11. **Corrigé.** Gouttière `GUTTER` (8) entre les cases ET entre une case et le bord du fond de la
    grille (`frame_panel_grid`, marge `GUTTER`) ; écart `GUTTER` entre l'aperçu et les panneaux et
    sous la barre. Mesuré sur le recadrage x2 : 8 points entre « Vert » et RETOUR, entre GO et le bord.
12. **Corrigé.** Les colonnes prennent toute la largeur (cases plus hautes que larges jamais, plus
    petites que `CELL_MIN` jamais) : plus de colonne vide à droite.
13. **Corrigé.** Un seul fond pour la grille, ni bordure ni second cadre autour.
14. **Corrigé.** En jeu, le panneau tient toujours dans la fenêtre (même calcul que la vue de
    performance) et suit son redimensionnement ; la fenêtre s'ouvre à 80 % de l'éditeur (900 x 640
    au plus), centrée. Plus d'ascenseur en jeu (`panels-window` 04 et 08). En édition, la grille
    défile (rangées de réserve pour déposer les widgets) : le texte « Vitesse fond » / « 0.20 »
    marqué `scroll?` à l'étape 05 est la rangée à moitié visible de cette zone qui défile, voulu.
    La place des propriétés n'est réservée que si un widget est sélectionné (avant : la fenêtre
    rapetissait d'image en image en édition).
15. **Corrigé de ce côté.** La fenêtre Panneaux est sur la couche `Foreground` : rien du graphe ne
    passe au-dessus (`panels-window` 04 à 08). La cause (fond des commentaires sur une couche brute)
    reste à la zone node-editor.
16. **Corrigé.** La sélection repeint le contour de la case (`STROKE_STRONG`, `ACCENT`) au lieu
    d'en ajouter un second ; les guides de l'édition ne sont dessinés que sur les cases libres (le
    titre ne déborde plus sur des cases visibles) ; fantôme en `RADIUS` / `STROKE_STRONG`. La barre
    d'édition passe à la ligne au lieu de pousser son aide hors de la fenêtre.
17. **Corrigé.** Attente MIDI : contour `STROKE_STRONG`, texte `TEXT_BODY`, marge `CELL_PADDING`.
18. **Corrigé.** L'état d'Ableton est un voyant de sa couleur et le mot « Ableton » (l'état en
    toutes lettres dans l'infobulle) ; la progression du fondu est un trait sous la cue courante
    (la barre ne change plus de largeur). Détecteur : plus de chevauchement à 1280x720.
19. **Corrigé.** Libellé et valeur à `SPACE_XS`, groupes séparés par les séparateurs à
    l'espacement global ; noms de cue raccourcis avec leur nom complet au survol ; barre de la
    hauteur `CONTROL_HEIGHT`, cadenas en `TEXT_HEADING`.
20. **Corrigé.** Avec un seul panneau, plus d'onglet : son nom est le titre de section de la
    colonne (« SET », « JEU »), au niveau du titre « APERÇU ». Les onglets restent quand il y a
    plusieurs panneaux.
21. **Corrigé.** Titres de section « APERÇU » et « CUES » (taille `TEXT_SECTION`) ; aperçu en
    rayon `RADIUS`, trait `STROKE` ; texte vide en `TEXT_BODY`. Le haut de l'image et le haut de
    la grille sont à la même hauteur.
22. **Corrigé.** Seule la cue courante a un fond ; la suivante est marquée par sa flèche, sans
    cadre. Marges `SPACE_S` x `SPACE_2XS`, rayon `RADIUS_SMALL` ; le nom prend la place libre et se
    raccourcit avec « … » (texte entier au survol).
23. **Corrigé.** Une carte (`frame_card`) centrée sous le titre de section « PANNEAUX » : le texte,
    puis la question, puis les boutons à droite comme dans une boîte de dialogue
    (`performance-empty` 03 et 05).
24. **Corrigé.** L'aide du panneau de jeu vide est écrite en `TEXT_SOFT` (couleur du widget, fixée
    par `game::build`), plus en rose.

## Après

Rapport du détecteur : **6 défauts, 1 marqué, 0 scénario en échec**.

- Les 6 défauts sont ceux de la barre d'outils de l'éditeur à 1280x720 (étape 00 de chaque
  scénario, zone **bars**), présents avant et hors de cette zone : **0 défaut propre à la zone
  panels** aux deux tailles.
- Marqué : `panels-window` 05 à 1600x900, `clipped (scroll?) '0.20'` : rangée à moitié visible de
  la grille d'édition qui défile (point 14), voulu.

Limite assumée : dans une fenêtre Panneaux étroite (1280x720, fenêtre à 80 % de l'éditeur), la
case RETOUR d'une colonne est trop étroite pour « RETOUR » même à `TEXT_BODY` : elle montre son
seul glyphe, le nom entier et la cue visée en infobulle (dernier recours de la charte). En vue de
performance, à 1600x900 comme à 1280x720, RETOUR et GO affichent leur nom, la cue et la position.
