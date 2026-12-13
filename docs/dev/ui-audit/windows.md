# Zone windows : fenêtres et dialogues

Fichiers : `help.rs`, `cues_panel.rs`, `export_window.rs`, `code_window.rs`, `code_editor/mod.rs`,
`subtitles_editor.rs`, `projectors.rs`, `audio_diagnostics.rs` ; dans `app.rs` les fonctions
`window_*`, `show_window_*`, `search_tab` (et ses aides `menu_search`, `menu_extra`) ; aides et
jetons dans la section `// --- zone: windows ---` de `theme.rs` ; clés `ableton.window.*`,
`cues.panel.*`, `export.window.*`, `subtitles.editor.*`, `node.menu.*` des catalogues fr et en.
`screens.rs` et `journal.rs` n'avaient rien à corriger (pas de fenêtre propre ouverte par le banc,
aucun nombre magique d'interface).

Scénarios : `scripts/gui-test/audit/windows/` : `code-subtitles`, `cues-export`, `help-search`,
`projectors-confirm-toasts`, et deux nouveaux :

- `code-completion` : fenêtre de code de « Ondes », nouvelle ligne `sam` en fin de code : popup
  de complétion, erreur de compilation listée sous l'éditeur, Échap.
- `tool-windows` : fenêtres outils gardées à côté de l'éditeur, Performance (menu Vue) et Ableton
  (indicateur Projekt Link de la barre d'outils), puis Échap ferme celle du dessus.

## Bilan du détecteur

| | 1600x900 | 1280x720 |
| --- | --- | --- |
| Avant (4 scénarios d'origine) | 12 défauts, 8 marqués | 8 défauts, 2 marqués |
| Avant (6 scénarios, binaire d'origine) | 26 défauts, 24 marqués, 1 échec | 23 défauts, 7 marqués, 1 échec |
| Après (6 scénarios) | **0 défaut**, 11 marqués | **0 défaut**, 2 marqués |

Le « avant » à 6 scénarios a été obtenu en passant les deux nouveaux scénarios sur le binaire
d'origine (`PROJEKT_UI_AUDIT_OUTPUT=target/ui-audit-before2`) : `code-completion` y reproduit les
chevauchements de la fenêtre de code, `tool-windows` y échoue (Échap ne fermait pas la fenêtre
Ableton) et compte un `offscreen` (fenêtre Ableton de 762 px de haut à 1280x720) et des `elided`
« aucune » dans les champs de scène.

Les 13 marqués restants n'appartiennent pas à la zone : `clipped (scroll?) 'Incrustation
couleur'` (dernière ligne visible de la bibliothèque, zone params) et `clipped (canvas)` de
légendes de nœuds coupées par le bord de l'éditeur (`output`, `bottom`, `GPU 0.05 ms`, zone
node-editor). Toutes les vérifications des scénarios passent aux deux tailles.

## Structure commune

Toutes les fenêtres de la zone passent par `theme::Floating` (ou `Floating::dialog`) :

- cadre `frame_window`, barre de titre egui (titre centré en `Heading`, croix de fermeture), pas
  de flèche de repli (`collapsible(false)`) ;
- largeur fixe prise dans les jetons (`DIALOG_WIDTH`, `WINDOW_WIDTH`, `WINDOW_WIDTH_WIDE`,
  `HELP_WIDTH`) et bornée à la zone de travail ;
- zone de travail (`theme::work_area`) : la fenêtre reste sous la barre d'outils et au-dessus de
  la barre d'état, à `SPACE_L` des bords (`constrain_to`) ; hauteur bornée à cette zone, un
  contenu long défile dans un `ScrollArea` ;
- position : dialogue centré fixe, fenêtre outil ancrée en haut à droite, export centré ;
- actions en bas (`theme::window_actions`) : séparateur, validation à droite en bouton principal
  (`button_primary`, fond accent), annulation à sa gauche, note éventuelle à gauche ;
- Échap ferme la fenêtre du dessus quand aucun champ n'a le focus et qu'aucun popup n'est ouvert
  (dans un dialogue, Échap vaut Annuler).

La fenêtre de code garde son en-tête dessiné (il sert de poignée de déplacement et porte le
bouton détacher) mais le dessine avec `theme::window_title_bar` : même bande, même titre centré en
`Heading`, même croix que les autres fenêtres.

Jetons ajoutés dans la section windows de `theme.rs` (tous dérivés de `SPACE_*`) :
`DIALOG_WIDTH`, `WINDOW_WIDTH`, `WINDOW_WIDTH_WIDE`, `HELP_WIDTH`, `HELP_KEYS_WIDTH`,
`SCROLL_GUTTER`, `FIELD_NUMBER_WIDTH`, `DIALOG_FIELD_WIDTH`, `SEARCH_POPUP_WIDTH`,
`FIELD_CHOICE_WIDTH`, `CODE_DIAGNOSTICS_HEIGHT`, `CODE_EDITOR_MIN_HEIGHT`, `CODE_WINDOW_MIN_SIZE`,
`CODE_GUTTER_PADDING`, `CODE_MARKER_RADIUS`. Aides : `set_work_area`, `work_area`, `Floating`,
`window_actions`, `window_actions_height`, `row_from_right`, `button_primary`, `window_note`,
`window_section`, `form_label`, `label_column_width`, `popup_title`, `path_field`,
`window_title_bar`. Aucun jeton ni aide existant n'a été modifié.

## Défauts relevés et corrections

Les captures « avant » sont celles de `target/ui-audit-before/` (et `ui-audit-before2/` pour les
deux nouveaux scénarios), « après » de `target/ui-audit/`. Chaque capture a été regardée entière
puis recadrée et agrandie x2 (`convert … -crop … -scale 200%`).

### Aide F1 (`help-search`, étapes 03-05)

1. **Texte collé au bord droit et sous la barre de défilement** (R2, R4). Les descriptions
   allaient jusqu'au bord de la fenêtre, la barre de défilement passait dessus.
   *Correction* : `Floating` à `HELP_WIDTH`, gouttière `SCROLL_GUTTER` réservée à droite du
   contenu défilant. *Après* : marge `SPACE_L` des deux côtés, la barre de défilement est dans la
   gouttière, aucun mot ne la touche (recadrage x2 du bord droit, 1600 et 1280).
2. **Colonne des raccourcis disproportionnée** : la colonne mono prenait près de la moitié de la
   largeur, les descriptions se repliaient sur deux ou trois lignes.
   *Correction* : colonne des touches = touche la plus large mesurée, bornée à
   `HELP_KEYS_WIDTH` (les plus longues se replient), écart `SPACE_XL`, description sur le reste.
   *Après* : touches sur environ un tiers, descriptions sur une ligne dans la plupart des cas.
3. **Titres de section bleus collés au tableau précédent** (R4, hiérarchie). *Correction* :
   `window_section` (espace `SPACE_XL`, `title_section` de la charte). *Après* : titres
   « NAVIGATION », « ÉDITION »… gris clair en petites capitales, séparés du bloc précédent.
4. **À 1280x720, la fenêtre couvrait la barre d'outils** (R5). *Correction* : zone de travail =
   hauteur de l'éditeur ; hauteur bornée et `ScrollArea` à `available_height`. *Après* : la
   fenêtre commence sous les onglets Éditeur / Visionneuse et finit au-dessus de la barre d'état,
   le contenu défile.
5. Écran d'accueil sans projet (`state_empty`) : marges et tailles en dur. *Correction* : cadre
   `frame_window` à marge `SPACE_2XL`, largeur `DIALOG_WIDTH`, titre `TEXT_TITLE`, sections
   récents / exemples en `window_section`.

### Recherche Tab (`help-search`, étapes 06-09)

6. **Boutons encadrés en double du menu Édition** : « Coller », « Tout sélectionner »,
   « Arranger », « Cadrer tout » apparaissaient sous la recherche, dans des boutons à cadre, en
   plus des entrées du menu Édition (R7, information en double). *Correction* : `menu_extra` ne
   garde que ce qui est propre au clic sur le fond (note, cadre de commentaire), en
   `menu_item` sans cadre ; les quatre clés `node.menu.{paste,select_all,arrange,frame_all}` sont
   retirées des deux catalogues. *Après* : popup = titre, champ, résultats, deux entrées.
7. **Champ plus étroit que le popup, popup pouvant passer sous la barre d'état** (R2, R5).
   *Correction* : `Area` bornée à la zone de travail, `frame_popup`, largeur
   `SEARCH_POPUP_WIDTH`, champ à pleine largeur, titre `popup_title`. *Après* : champ et liste
   alignés sur la même largeur, popup entier au-dessus de la barre d'état aux deux tailles.

### Presets et cues (`cues-export`, étapes 03-04)

8. **Glyphes manquants (tofu)** : `◀ ▶ ↑ ↓ ✖` en rectangles vides (R3). *Correction* : icônes
   Phosphor (`CARET_LEFT`, `CARET_RIGHT`, `ARROW_UP`, `ARROW_DOWN`, `TRASH`) avec infobulles
   (clés `cues.panel.move_up_tooltip`, `move_down_tooltip`). *Après* : icônes nettes au
   recadrage x2, plus aucun rectangle.
9. **Fenêtre au-dessus de la barre d'outils, flèche de repli, débordement en bas** (R5, R8).
   *Correction* : `Floating` ancrée à droite de la zone de travail, hauteur automatique bornée,
   listes dans un `ScrollArea`. *Après* : fenêtre sous la barre d'outils, entière, sans flèche.
10. **Titres de section en taille Heading, lignes mal alignées, couleurs en dur** (R4, R6).
    *Correction* : `window_section` ; lignes construites avec `row_from_right` (actions alignées
    à droite à hauteur `CONTROL_HEIGHT`, nom tronqué avec infobulle du nom complet) ; GO en vert
    `theme::OK` texte sombre ; plus de `Color32` littéral. *Après* : colonnes d'actions
    alignées d'une ligne à l'autre, noms longs terminés par « … ».

### Export vidéo (`cues-export`, étapes 06-07)

11. **Chemin de sortie coupé** (détecté : `clipped '/tmp/…/perfview-live.mp4'`, étape 06, deux
    tailles ; R3). *Correction* : libellé « Fichier de sortie » au-dessus, `theme::path_field`
    à pleine largeur (champ qui se replie au lieu de couper, Entrée ne crée pas de saut de
    ligne) et bouton Parcourir. *Après* : chemin entier lisible, 0 `clipped`.
12. **Fenêtre empilée sur Presets et cues, champs numériques de largeurs différentes,
    « Débit (Mbit/s, 0 : automatique) »** (R2, R6). *Correction* : `Floating` centrée ; grille
    libellés | valeurs avec `FIELD_NUMBER_WIDTH` pour tous les nombres ; libellé « Débit
    (Mbit/s) », valeur 0 affichée « auto » avec infobulle (`export.window.bitrate_auto`,
    `bitrate_tooltip`) ; note en `window_note` ; Exporter en bouton principal à droite ;
    résultat coloré `OK` / `ERROR_TEXT` et replié. *Après* : quatre champs de même largeur
    alignés à gauche de la colonne des valeurs.

### Sous-titres (`code-subtitles`, étapes 10-11)

13. **Titre doublé « Sous-titres : Sous-titres », fenêtre sur la barre de menus** (R7, R5).
    *Correction* : titre simple quand le nœud porte le nom par défaut
    (`subtitles.editor.title_plain`) ; `Floating` dans la zone de travail. *Après* : « Sous-titres »
    seul, fenêtre sous la barre d'outils.
14. **Barre de boutons sur deux lignes, boutons grisés sans explication**. *Correction* : trois
    rangées logiques (édition de la phrase ; décalage global et mode tap ; zoom, suivi,
    aimantation, grille) ; infobulles de désactivation (`subtitles.editor.select_first`,
    `no_playhead`). *Après* : rangées complètes à 1600 et 1280.
15. **`0:23` coupé dans la règle** (détecté, étape 10, 1600x900 ; R3) et polices 10 / 12 en dur.
    *Correction* : règle en `TEXT_MONO`, une étiquette n'est peinte que si elle tient entière.
    *Après* : 0 `clipped`, graduations lisibles jusqu'au bord droit.
16. **Liste sans titre de colonne pour la durée, colonnes qui s'écrasaient**. *Correction* :
    lignes de cellules à largeur fixe, en-tête Texte / Début / Fin / Durée
    (`subtitles.editor.col_duration`), ligne courante sur fond accent. *Après* : colonnes
    alignées, texte des phrases sur une ligne.

### Fenêtre de code (`code-subtitles` étapes 04-05, `code-completion`)

17. **Code peint sous la gouttière des numéros** (détecté : 5 `overlap` numéro / code et un
    `clipped`, étapes 04-05, deux tailles ; R3) : « age(uv… » au lieu de « fn image(uv… ».
    *Correction* : la marge gauche du `TextEdit` passe dans son `Frame` (avec un cadre, egui
    ignorait `.margin()`) : gouttière + `SPACE_S`. *Après* : 0 `overlap`, « fn image » entier.
18. **Lignes coupées à droite à 1280x720** (détecté `clipped`). *Correction* : retour à la ligne
    doux à la largeur de l'éditeur (le galet garde sa largeur de coupe en cache), défilement
    vertical. Taille par défaut de la fenêtre ancrée : au moins `CODE_WINDOW_MIN_SIZE`, bornée à
    la zone de travail (60 % de l'éditeur donnait 430x345 px à 1280x720). *Après* : à 1280 les
    lignes tiennent sans repli, la ligne tapée et sa complétion sont visibles.
19. **Grand vide sous 7 lignes, titre petit, croix différente** (R8). *Correction* : l'éditeur
    remplit la fenêtre (`min_height`), en-tête `window_title_bar`, plus de séparateur, cascade en
    `SPACE_2XL`, Échap ferme la fenêtre du dessus. *Après* : même barre de titre que les autres
    fenêtres.
20. **Erreur réduite à sa position « 8:1 »** (`code-completion`, étape 09) : le rapport naga n'a
    pas toujours de message attaché à la position. *Correction* : la ligne de code fautive sert
    de message (« 8:1  sam »). Popup de complétion en `frame_popup` + grille, borné à la zone de
    travail.

### Projecteurs et dialogues (`projectors-confirm-toasts`)

21. **Projecteurs : petits boutons à gauche, champ de nombre étroit** (R8). *Correction* :
    `Floating::dialog`, grille libellés | champs (`DIALOG_FIELD_WIDTH`, `FIELD_NUMBER_WIDTH`),
    Créer en bouton principal à droite, Annuler à gauche. *Après* : champs alignés, actions en
    bas à droite.
22. **Confirmation « modifications non enregistrées » : saut de ligne arbitraire, boutons de même
    poids, pas de croix** (R8). *Correction* : message replié à la largeur `DIALOG_WIDTH`,
    Enregistrer principal à droite, Ne pas enregistrer, Annuler ; croix et Échap = Annuler. Même
    traitement pour la confirmation de mise à jour et les notes de version, les dialogues
    Composant et Enregistrer sous (`path_field`).

### Fenêtres outils (`tool-windows`)

23. **Ableton : fenêtre plus haute que l'écran à 1280x720** (détecté `offscreen` 440x762, étape
    06) **et actions coupées en bas** (marqués `clipped (scroll?) 'Appliquer'`, `'Réinitialiser'`
    pendant le travail). *Correction* : tout le formulaire (slots et scènes) dans un seul
    `ScrollArea` haut de ce que laissent les actions (`window_actions_height`). *Après* : fenêtre
    dans la zone de travail aux deux tailles, Appliquer / Réinitialiser toujours visibles en bas.
24. **Ableton : champs de scène réduits à « a… »** (marqués `elided 'aucune'` ×5 à ×7). La grille
    egui figeait la colonne à sa largeur de la première image. *Correction* : lignes de formulaire
    `form_label` (colonne des libellés commune aux slots et aux scènes, mesurée par
    `label_column_width`) puis champ qui prend la place restante avant Parcourir / Charger.
    *Après* : « aucune » entier, champs des slots et des scènes alignés sur la même colonne.
25. **Ableton : Échap ne fermait pas la fenêtre** (échec `text still visible: "Slot 1"`).
    *Correction* : `Floating`. *Après* : vérification `check-no-text Slot 1` passe.
26. **Performance et Ableton : flèche de repli, titres de section en gras, fenêtres collées en
    haut sur la barre d'outils**. *Correction* : `Floating` à droite (Performance
    redimensionnable, Ableton `WINDOW_WIDTH_WIDE`), `window_section`, Appliquer en principal.

### Divers

27. Diagnostic audio : jauge de niveau en `RADIUS_SMALL` / `BACKGROUND_HOLLOW` au lieu de
    couleurs et rayons en dur.

## Exceptions justifiées

- **Projecteurs, écran « screen »** : sous Xvfb, xrandr nomme la sortie `screen` ; c'est le nom
  réel de l'écran, pas un libellé à traduire.
- **Frise des sous-titres vide à l'étape 11** : « Suivre la lecture » est coché et la tête de
  lecture est à 17 s, les phrases du projet de test vont de 1 à 9 s. « Tout voir » ramène la
  frise sur les phrases ; c'est l'état attendu.
- **Fenêtre Performance plus haute que son contenu** : elle est redimensionnable et son corps
  (`performance.rs`, zone panels) remplit la hauteur avec un `ScrollArea` ; la hauteur par
  défaut est celle d'une fenêtre outil (`WINDOW_WIDTH`) bornée à la zone de travail.
- **Marqués restants** : bibliothèque et légendes de nœuds coupées par le bord de l'éditeur,
  zones params et node-editor (voir le bilan).
