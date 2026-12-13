# Zone bars : menus, barre d'outils, barre d'état, toasts

Fichiers : `app/ui.rs`, `toasts.rs`, `update/indicator.rs`, dans `app.rs` les fonctions `menu`,
`menu_language`, `bar_state`, `indicator_*` (`indicator_ableton`, `indicator_version`,
`indicator_gpu`, `indicator_errors`, plus `ports_shown_in_status`), `banner_update` ; aides dans la
section `// --- zone: bars ---` de `theme.rs` ; clés `menu.*`, `toolbar.*`, `status.*`,
`update.banner.megabytes` des catalogues fr et en.

Scénarios : `scripts/gui-test/audit/bars/` : `menus`, `status-warnings`, `toolbar-transport`
(réécrit, voir 3), `toasts` (nouveau : un fichier non pris en charge déposé donne un toast
« Attention », survolé puis fermé d'un clic).

## Bilan du détecteur

| | 1600x900 | 1280x720 |
| --- | --- | --- |
| Avant (3 scénarios) | 1 défaut, 9 marqués | 7 défauts, 8 marqués |
| Après (4 scénarios) | 1 défaut, 9 marqués | 1 défaut, 8 marqués |

Avant : `offscreen '(shape)' [0,29 1349x44]` (1431 px en Lecteur audio) et
`overlap 'Ableton : en attente de Projekt Link' / 'NN i/s'` dans chaque scénario à 1280x720, plus
le chevauchement interne d'un nœud de soleil.

Après : **aucun défaut de la zone**. Exception justifiée, le seul défaut restant :
`overlap 'Analyse audio (sortie système)' / 'output'` de `status-warnings`, étape 00, aux deux
tailles. C'est l'en-tête d'un nœud de `soleil.projekt` peint sur le port d'un nœud voisin au
cadrage de départ de l'éditeur : zone **node-editor** (relevé dans ETAT-INITIAL, section
node-editor). Le scénario a besoin de soleil (son nœud en erreur alimente l'indicateur d'erreurs
de la barre d'état) ; le scénario `toasts` utilise la démo pour ne pas le compter deux fois. Les
17 marqués sont tous dans l'éditeur (`elided` des liaisons et titres de nœuds de soleil, `canvas`
d'une légende de nœud) : zone node-editor.

Toutes les vérifications des scénarios passent (0 échec aux deux tailles).

Cas non couvert par le banc, vérifié à la main : port Link tenu par un autre programme. Copie
temporaire de `gui-test.sh` sur un autre port (47931) tenu par une socket UDP, scénarios
`status-warnings` et `toolbar-transport` aux deux tailles (captures dans
`target/ui-audit-busy/`, la copie a été supprimée). Voir défaut 6.

## Défauts relevés et corrections

Les captures « avant » sont celles de `target/ui-audit-before/`, « après » de `target/ui-audit/` ;
chaque recadrage a été regardé agrandi x2 à x4.

### Barre d'outils

1. **Barre hors de la fenêtre à 1280x720** (`toolbar-transport` et tous les scénarios, étape 00,
   1349 px puis 1431 px en Lecteur audio ; R5). Le compteur i/s et sa jauge sortaient à droite.
   *Correction* : le groupe de droite (vue de performance, cadence, jauge) est placé à droite et
   mesuré ; la largeur des groupes de gauche est mesurée d'une image à l'autre (mémoire egui) ;
   quand la rangée complète ne tient pas, le sélecteur d'aperçus segmenté se replie en liste
   déroulante (même libellé de groupe, même choix) et la glissière du Lecteur audio prend la place
   restante entre `PLAYER_SLIDER_MIN` (72) et `PLAYER_SLIDER_MAX` (192). *Après* : 0 `offscreen`
   aux deux tailles ; à 1280x720 en Lecteur audio la rangée finit avant le bouton de la vue de
   performance avec la gouttière de groupe (`05-wait-1-5`), en Ableton elle tient avec le
   sélecteur segmenté quand l'indicateur est court (`03-wait-1`, « en attente »).
2. **Chevauchement « Ableton : en attente de Projekt Link » / compteur i/s** (tous les scénarios
   à 1280x720 : « Pr●63 Li/s » ; dans la session réelle « indisponibl● 629 i/s » ; R3).
   *Correction* : le texte long est remplacé par un indicateur court `theme::bar_status` : point
   d'état coloré et un ou deux mots (« en attente », « indisponible », « port occupé »,
   « connecté », « 120 BPM »), l'état complet (et la cause de l'indisponibilité) en infobulle, le
   clic ouvre toujours la fenêtre des slots et scènes. *Après* : 0 `overlap` ; recadrage x4 :
   « ● en attente », puis le séparateur de groupe, puis le bouton de la vue de performance.
3. **Lecteur audio : frise et temps serrés, glissière de 150 px fixe qui pousse le reste dehors**
   (`toolbar-transport`, étapes 04-05, « 0:00 54 0:08 »). *Correction* : glissière de largeur
   calculée (point 1), temps « 0:02 / 0:08 » en mono après une gouttière `BAR_ITEM_GAP`.
   *Après* : la poignée de la glissière ne touche ni le bouton lecture ni le temps, aux deux
   tailles. Le scénario clique chaque mode d'aperçu deux fois pour fonctionner avec le
   sélecteur segmenté (1600) comme avec la liste (1280, étape 06 : liste ouverte).
4. **Gouttières irrégulières entre groupes, séparateurs incohérents** (toutes les captures ;
   item_spacing 6 en dur, séparateur de 9 px, `add_space(3.0)`, marges de 2 et rayons de 6 en
   dur ; R2). *Correction* : `theme::bar_spacing` (gouttière d'éléments `BAR_ITEM_GAP` = `SPACE_S`)
   et `theme::bar_separator` (filet `STROKE` couleur `BORDER`, de la hauteur d'un contrôle moins
   `SPACE_XS`, au milieu d'une gouttière de groupe `BAR_GROUP_GAP` = `SPACE_XL`). Un séparateur
   entre chaque groupe, y compris avant le groupe de droite (il manquait). *Après* : gouttières
   identiques entre Temps, Aperçus, Cadence, Sorties, Transport et le groupe de droite (mesuré sur
   le recadrage x2 : 16 px de bord à bord, filet au milieu).
5. **Boutons d'icône de tailles et de styles différents** (`toolbar-transport`, étape 03 :
   pause 30x26 dessiné à la main, bordure maison, actif jaune ; lecture verte ; bouton de la vue
   de performance bouton egui 16 pt plus large ; R2, R8). *Correction* : `theme::bar_icon_button`
   (carré `CONTROL_HEIGHT` x `CONTROL_HEIGHT`, glyphe Phosphor `ICON_SIZE`, état actif = état
   sélectionné du style, donc `ACCENT`) pour pause/lecture du temps, plein écran, fenêtres de
   sortie, retour au début, lecture/pause du lecteur et vue de performance. Le temps en pause
   reste écrit en `WARNING`. *Après* : six boutons carrés de 24 px, alignés sur la hauteur de la
   liste « Synchro écran » et des sélecteurs.
6. **Information en double : état Ableton** (barre d'outils ET barre d'état, `status-warnings`
   étape 01 ; « Transport : lecteur audio » en bas en mode Lecteur ; R7). *Décision* : l'état
   Ableton n'a qu'une place, la barre d'outils, à côté du choix de transport qu'il qualifie (c'est
   là qu'on choisit Ableton, et le clic y ouvre la fenêtre Ableton) ; le transport aussi (le
   sélecteur le montre). La barre d'état ne les affiche plus. *Après* : barre d'état sans
   Ableton ni transport aux deux tailles (`status-warnings`, `toolbar-transport` étape 05).
7. **Information en double : « Autre instance : port Link occupé »** (barre d'état ET toast de
   démarrage, session réelle ; R7). *Décision* : un port tenu par une autre instance est un état
   durable, sa place est la barre d'état, sauf pour le port Link quand le transport est Ableton :
   l'indicateur Ableton de la barre d'outils dit alors « port occupé » (point rouge, message
   complet en infobulle) et la barre d'état ne le répète pas (`ports_shown_in_status`). Le toast
   de démarrage de même texte est retiré dès que la barre d'état ou l'indicateur l'affichent
   (`Toasts::withdraw`). *Après* (port 47931 tenu) : en Ableton, « ● port occupé » dans la barre
   d'outils, rien en bas, aucun toast ; en Lecteur audio, « Autre instance : port Link occupé » en
   bas seulement.
8. **Libellés de groupe de la taille des boutons** (« Aperçus », « Cadence », « Transport » ; R4).
   *Correction* : `theme::bar_caption`, taille `TEXT_SMALL`, `TEXT_SOFT`. *Après* : légendes plus
   petites que les choix, alignées au centre de la rangée.
9. **Choix segmentés sans séparation** (« Tous en temps réel / Sortie seule / Au survol / Figés »,
   cadre creux avec marge et rayon en dur). *Correction* : `theme::segmented` : une seule
   surface (le creux, rayon `RADIUS`, marge `SPACE_2XS`), le choix actif dans l'état sélectionné,
   un filet entre deux voisins non sélectionnés, hauteur totale `CONTROL_HEIGHT`. *Après* :
   recadrage x3 : filet entre « Tous en temps réel » et « Sortie seule », pas de double bordure.
10. **Jauge de charge et point d'état redondants** (« ● 33 i/s ▮ » : point coloré + texte coloré +
    jauge de 58x12 dont le remplissage minimal faisait un point). *Correction* : texte i/s coloré
    puis jauge `LOAD_GAUGE` (48x6, rayon `RADIUS_SMALL`), remplissage dessiné seulement au-delà
    de sa hauteur. *Après* : « 62 i/s ▬ » sans point.

### Barre d'état

11. **Mono et proportionnel mélangés sans règle** (« Révision » proportionnel puis « 0 » mono ;
    `status-warnings` étape 01 ; R4). *Règle* : la barre d'état est en `TEXT_SMALL` ; seul le mono
    (`TEXT_MONO`, même taille) sert aux valeurs qui changent à chaque image (temps GPU, cadence de
    sortie), pour ne pas faire trembler la barre. *Après* : « Révision 0 », « 27 nœuds · 25
    liens » en petit proportionnel, « GPU 0.91 ms · sortie 53 i/s » en mono.
12. **Couleurs incohérentes** (« 27 nœuds » blanc, « 25 liens » gris) : un seul libellé gris
    « 27 nœuds · 25 liens », infobulle des deux.
13. **Nœud en erreur signalé nulle part dans la barre** (soleil : « Soleil (vidéo) » sans vidéo).
    *Correction* : `indicator_errors` : « ● 1 nœud en erreur » (`ERROR_TEXT`, point `ERROR`),
    infobulle avec le nom, clic : va au premier nœud en erreur. *Après* : présent dans
    `status-warnings` et absent dans la démo.
14. **Nom de la carte graphique de 280 px au milieu** : placé en dernier à gauche, raccourci avec
    « … » (texte entier au survol) seulement si la barre manque de place. *Après* : entier aux
    deux tailles.
15. **Indicateur GPU cliquable sans retour visuel** : `selectable_label`, sélectionné tant que le
    panneau Performance est ouvert (`status-warnings` étape 05 : cadre d'accent autour de « GPU
    … »).
16. Version : même taille (`TEXT_SMALL`) que le reste de la barre, séparée par un filet.

### Menus

17. **Raccourcis écrits dans les libellés** (« Annuler  (Ctrl+Z) » ; `menus` étapes 03 à 24).
    *Correction* : `theme::menu_item` : libellé seul, raccourci en `TEXT_SOFT` dans une colonne
    alignée à droite (`shortcut_text`), au moins deux `SPACE_M` d'écart. Libellés et raccourcis
    séparés dans les catalogues (`menu.shortcut.*`, « Ctrl+Maj+Z » en français, « Ctrl+Shift+Z »
    en anglais) ; `menu.edit.copy` / `cut` gardent leur texte pour le menu contextuel des nœuds
    (zone node-editor), le menu Édition utilise `copy_item` / `cut_item`. *Après* : colonne
    droite alignée dans Fichier, Édition, Vue, Aide, Composant, Sortie.
18. **Fichier sans raccourcis** alors que Ctrl+N, Ctrl+O, Ctrl+S existent : ajoutés.
19. **Entrées sans regroupement** (Édition : annuler/rétablir, presse-papiers, sélection,
    annotations ; Vue : actions et cases mêlées). *Correction* : séparateurs par groupe ; Vue :
    ouvrir bibliothèque et arborescence, puis les cinq cases (panneau de gauche, coût GPU,
    Performance, Presets et cues, Panneaux), puis le cadrage.
20. **Bords gauches désalignés** : cases à cocher, boutons radio, libellés et lignes de contrôles
    commençaient à la marge du menu, les entrées 8 px plus loin (Vue, Aide, Sortie, Composant,
    Langue). *Correction* : `menu_indented`, `menu_checkbox`, `menu_radio`, `menu_section`,
    `menu_note` décalent de `ITEM_PADDING_X`. *Après* : recadrages x2 de Vue, Aide, Langue,
    Composant, Sortie : case, rond et texte des entrées sur le même bord.
21. **Version « Projekt 0.14.0 » en bas du menu Aide** : doublon de la barre d'état, retirée.
22. **Composant : en-tête « Bibliothèque » puis entrée grisée « Vide (Enregistrer dans la
    bibliothèque) »** : titre de section (`menu_section`, majuscules `TEXT_SECTION`) et note
    « Aucun composant enregistré » (`menu_note`, petit gris), séparateur avant « Importer un
    fichier… ».
23. **Sortie : titres en texte courant** (« Fenêtres de sortie (une par nœud Sortie écran) »,
    « Écrans détectés », « Résolution du projet (1280x720) » qui répétait la résolution cochée
    dessous) : titres de section courts ; l'explication passe en infobulle de chaque sortie ; la
    résolution n'est plus que cochée. « Plein écran (F11) » devenait ambigu à côté des cases
    « Plein écran » de chaque sortie : « Toutes les sorties en plein écran », F11 en colonne.
24. Projection : l'entrée grisée garde son infobulle quand elle est désactivée (elle dit qu'il
    faut sélectionner une source).

### Toasts et bandeau

25. **Toast : marges, rayon, ombre, largeur en dur** (12/8/9, rayon 7, ombre maison, largeur
    260 à 380 ; R2). *Correction* : `theme::frame_popup` (fond, `STROKE`, `RADIUS`, ombre
    `POPUP_SHADOW`, marge `SPACE_M`, plus la bande de niveau `SPACE_XS` à gauche), largeur fixe
    `TOAST_WIDTH` (336) pour que la pile s'aligne, `SPACE_S` entre deux toasts, `SPACE_2XS` entre
    titre et message. *Après* (`toasts` étape 04, recadrage x2) : texte à 8 px de la bande,
    8 px des autres bords ; deux toasts empilés de même largeur (`projectors-confirm-toasts`
    étape 13, rejoué à 1280x720).
26. **Toast posé sur la barre d'état et le panneau de paramètres** (ancrage fixe à 16 px du bord
    droit et 40 px du bas). *Correction* : la barre d'état donne chaque image la position de la
    pile (`Toasts::set_insets`) : coin bas droit de l'éditeur, à `SPACE_M` à l'intérieur ; dans
    les autres onglets, même place calculée depuis la largeur du panneau de paramètres ; sans
    barre (vue de performance), coin de la fenêtre à `SPACE_M`. *Après* : la pile ne recouvre ni
    la barre d'état ni le panneau de paramètres ; l'infobulle « Cliquer pour fermer » peut passer
    sur la barre, comme toute infobulle.
27. Toast d'un long chemin (« Enregistré : /tmp/…/multi-projecteurs.projekt ») : passe à la
    ligne dans la largeur fixe, texte entier, aucun débordement.
28. Bandeau de mise à jour : largeur de la barre de progression en dur (220) et unité « Mo » en
    dur dans le code : `BANNER_PROGRESS_WIDTH`, clé `update.banner.megabytes` (« Mo » / « MB »),
    taille `TEXT_SMALL`, gouttière `BAR_ITEM_GAP`. Pas de scénario (il faut une mise à jour
    disponible) : vérifié à la compilation seulement.

### Divers `app/ui.rs`

29. Menu contextuel d'un fil : `egui::Frame::menu` et largeur 200 en dur, titre coupé à 34
    caractères : `frame_popup`, largeur au plus `WIRE_MENU_WIDTH`, titre raccourci avec « … »
    et entier au survol, titre et extrémités alignés sur le texte des entrées. Surimpression de
    dépôt de fichiers : rayons, épaisseurs, tailles de texte (22 et 14) et décalages pris dans
    les jetons (`RADIUS_LARGE`, `STROKE_STRONG`, `TEXT_TITLE`, `TEXT_BODY`, `SPACE_XL`). Pas de
    scénario pour ces deux écrans.

## Hors zone, relevé au passage

- `status-warnings` étape 05 : la fenêtre Performance, ouverte depuis la barre d'état, s'ouvre
  sur la barre de menus à 1280x720 et coupe son tableau sans indication de défilement :
  `show_window_performance`, zone **windows**.
- `ableton_state` (texte complet de l'état Ableton, utilisé par la vue de performance, zone
  panels) garde ses couleurs écrites en dur ; l'indicateur de la barre d'outils n'en prend que
  le texte et utilise `ERROR`, `OK`, `TEXT_SOFT`.
- Liste « Ouvrir un projet récent » : `recent.rs`, hors des zones de la charte, non modifiée.

## Jetons et aides ajoutés (section `zone: bars` de `theme.rs`)

`BAR_ITEM_GAP` (`SPACE_S`), `BAR_GROUP_GAP` (`SPACE_XL`), `STATUS_DOT` (`SPACE_S`), `LOAD_GAUGE`,
`PLAYER_SLIDER_MIN` / `MAX`, `TOAST_WIDTH`, `BANNER_PROGRESS_WIDTH`, `WIRE_MENU_WIDTH`, tous
dérivés de l'échelle d'espacement ; aides `bar_spacing`, `bar_separator`, `bar_caption`,
`bar_icon_button`, `segmented`, `bar_status`, `menu_section`, `menu_note`, `menu_indented`,
`menu_item`, `menu_checkbox`, `menu_radio`. Aucun jeton ni aide existant modifié.
