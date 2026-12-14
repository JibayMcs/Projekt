# Charte de l'interface de Projekt

Cette charte est la règle commune du tour complet de l'interface. Chaque zone (panneaux, barres,
éditeur de nœuds, paramètres, fenêtres, visionneuse) s'y conforme, et le prouve avec le banc
d'audit (`sh scripts/ui-audit.sh <zone>`, voir `docs/gui-test.md`).

Un écran est « propre » quand :

1. l'audit de sa zone sort avec le code 0 aux deux tailles (aucun défaut du détecteur non marqué,
   aucune vérification en échec) ;
2. les défauts marqués « check » du rapport ont été regardés un par un sur les captures, et ceux
   qui sont de vrais défauts corrigés ;
3. les captures, regardées à l'œil, respectent toutes les règles ci-dessous, y compris celles que
   le détecteur ne voit pas (double bordure, alignement, hiérarchie).

L'état de départ, zone par zone, est dans `ETAT-INITIAL.md`.

## Règles

### 1. Une seule surface par élément

Un élément (un pad, un widget, une carte, un champ) est posé sur **une** surface, et une seule :
un fond et au plus un contour. Jamais une case encadrée qui contient une face encadrée (le
défaut des pads de la vue de performance qui a motivé ce tour). Si un conteneur dessine déjà le
cadre, le contenu ne dessine que son contenu (valeur, remplissage, légende). Les surfaces
viennent des aides de `theme.rs` (voir plus bas) : un `egui::Frame` écrit à la main dans une zone
est un signal d'alerte.

### 2. Gouttières égales, depuis les jetons

Les écarts entre éléments, et entre un élément et le bord de son conteneur, viennent de l'échelle
d'espacement (`SPACE_*`) et de `GUTTER`. Dans une grille, l'écart entre deux cases est le même
que l'écart entre une case et le bord. Aucun nombre magique d'espacement (`8.0`, `4.0`,
`Margin::same(6)`...) dans une zone : s'il manque une valeur, on l'ajoute aux jetons, avec son
rôle.

### 3. Aucun texte rogné ni superposé

- Aucun texte coupé par le bord de sa zone (détecteur : `clipped`). Un texte trop long se
  raccourcit avec « … » et montre le texte entier en infobulle, ou la zone s'élargit, ou le texte
  passe à la ligne.
- Deux textes ne se chevauchent jamais (détecteur : `overlap`), y compris dans les nœuds de
  l'éditeur au zoom de départ.
- Taille minimale lisible : `TEXT_MIN` (11 points), hors zoom de l'éditeur.

### 4. Hiérarchie typographique

Cinq niveaux, et pas d'autres : titre (`TEXT_TITLE`, grands écrans), en-tête (`TEXT_HEADING`,
titre de fenêtre ou de panneau), titre de section (`TEXT_SECTION`, majuscules discrètes, via
`title_section`), corps (`TEXT_BODY`, libellés, boutons, champs), petit (`TEXT_SMALL`, unités,
légendes, valeurs secondaires), plus le mono (`TEXT_MONO`) pour le code et les valeurs
chiffrées. Une taille de police écrite en dur (`.size(15.0)`) dans une zone est à remplacer par un
jeton.

### 5. Aucun débordement à 1600x900 ni à 1280x720

Aucun élément hors de la fenêtre (détecteur : `offscreen`), aucune barre dont le contenu sort à
droite, aucune fenêtre flottante plus grande que l'écran. L'audit capture chaque écran aux deux
tailles, la fenêtre de Projekt remplissant l'écran d'essai. Une barre trop chargée replie ses
éléments secondaires (menu « … ») plutôt que de les pousser dehors.

### 6. Alignements

Les contrôles d'une même ligne partagent la même hauteur (`CONTROL_HEIGHT`) et la même ligne de
base. Les libellés d'un formulaire sont alignés sur une même colonne ; les valeurs aussi. Les
bords gauches des sections d'un panneau sont alignés.

### 7. Pas d'information en double

Une information est affichée une fois par écran : pas le nom du nœud trois fois, pas le même état
dans la barre d'outils et la barre d'état, pas deux boutons pour la même action côte à côte. Si
deux endroits l'affichent, l'un des deux est retiré ou devient un raccourci clairement différent.

### 8. États cohérents

Un même état a le même rendu partout : sélectionné / actif = `ACCENT` avec `STROKE_ACCENT`,
survol = `hovered` du style global, désactivé = texte `TEXT_SOFT`, erreur = `ERROR` /
`ERROR_BACKGROUND` / `ERROR_TEXT`, avertissement = `WARNING`, succès = `OK`. Un interrupteur
allumé ressemble à un interrupteur allumé dans les panneaux comme dans les paramètres.

## Jetons (`crates/projekt-app/src/theme.rs`)

### Espacement

| Jeton | Valeur | Rôle |
| --- | --- | --- |
| `SPACE_2XS` | 2 | écart minimal (icône et texte dans un contrôle), marge verticale des boutons |
| `SPACE_XS` | 4 | entre les éléments d'un groupe compact |
| `SPACE_S` | 6 | entre les lignes d'un formulaire (espacement vertical global) |
| `SPACE_M` | 8 | écart par défaut (horizontal global), marge intérieure des panneaux et des menus |
| `SPACE_L` | 12 | marge des fenêtres |
| `SPACE_XL` | 16 | retrait (indent), écart entre sections |
| `SPACE_2XL` | 24 | écart entre blocs |
| `GUTTER` | `SPACE_M` | gouttière d'une grille de cases (pads, widgets, vignettes) |
| `CONTROL_HEIGHT` | 24 | hauteur de tout contrôle (bouton, champ, liste, curseur) |

Aides : `margin(v)` (marge égale), `margin_xy(x, y)`, `stroke(largeur, couleur)`.
`FIELD_MARGIN` (8, 3) est la marge intérieure des champs de texte, `ITEM_PADDING_X` (`SPACE_M`)
celle des entrées de menu (`menu_padding`).

### Rayons et épaisseurs

| Jeton | Valeur | Rôle |
| --- | --- | --- |
| `RADIUS_SMALL` | 4 | contrôles, champs en creux |
| `RADIUS` | 6 | cartes, cases, menus, fenêtres surgissantes |
| `RADIUS_LARGE` | 8 | fenêtres |
| `STROKE` | 1 | bordure normale (cadres, séparateurs, contrôles au repos) |
| `STROKE_ACCENT` | 1,5 | bordure d'accent (survol, focus, sélection, actif) |
| `STROKE_STRONG` | 2 | contrôle enfoncé, élément courant lisible de loin (performance) |

### Texte

| Jeton | Valeur | Rôle |
| --- | --- | --- |
| `TEXT_TITLE` | 22 | titre d'un grand écran (vue de performance, accueil) |
| `TEXT_HEADING` | 17 | en-tête de fenêtre ou de panneau (`TextStyle::Heading`) |
| `TEXT_BODY` | 13,5 | corps : libellés, boutons, champs (`Body`, `Button`) |
| `TEXT_SMALL` | 12,5 | unités, légendes, valeurs secondaires (`Small`) |
| `TEXT_SECTION` | 12,5 | titres de section en majuscules (`title_section`), au minimum lisible de la charte (égal à `TEXT_SMALL`) |
| `TEXT_MONO` | 12,5 | code et valeurs (`Monospace`) |
| `TEXT_MIN` | 11 | taille minimale lisible : rien de plus petit hors zoom de l'éditeur |

### Couleurs

La palette existante (`BACKGROUND_*`, `BORDER*`, `TEXT*`, `ACCENT`, `ERROR*`, `WARNING`, `OK`,
`MODULATION`, couleurs de catégorie et de type de port) reste la seule source de couleurs.
`BACKGROUND_CARD` (le `faint_bg_color` du style) est le fond des cartes.

### Surfaces (une fonction par rôle)

| Aide | Rendu | Pour |
| --- | --- | --- |
| `frame_side_panel()` | fond panneau, marge `SPACE_M`, sans bordure | panneau latéral (paramètres, bibliothèque, arborescence) |
| `frame_bar()` | fond panneau, marge `SPACE_M` x `SPACE_XS` | barre de menus, d'outils, d'état |
| `frame_card()` | fond carte, bordure `STROKE`, rayon `RADIUS`, marge `SPACE_M` | objet distinct dans un panneau (cue, groupe de réglages) |
| `frame_window()` | fond panneau, bordure, rayon `RADIUS_LARGE`, marge `SPACE_L`, ombre | fenêtre flottante |
| `frame_popup()` | fond panneau, bordure, rayon `RADIUS`, marge `SPACE_M`, ombre | menu, liste surgissante |
| `frame_hollow()` | fond en creux, rayon `RADIUS_SMALL`, marge `FIELD_MARGIN`, sans bordure | champ en creux (valeur, courbe, aperçu, liste enfoncée) |
| `frame_cell(actif)` | fond nœud, bordure `STROKE` (ou `STROKE_ACCENT` + `ACCENT` si actif), rayon `RADIUS`, marge `SPACE_S` | case d'une grille de widgets : c'est LA surface du widget |

Le style egui global (`theme::style`, appliqué par `theme::apply`) vient des mêmes jetons :
polices, `item_spacing` (`SPACE_M` x `SPACE_S`), `button_padding` (`SPACE_M` x `SPACE_2XS`),
`interact_size.y` (`CONTROL_HEIGHT`), `indent` (`SPACE_XL`), `menu_margin` (`SPACE_M`),
`menu_spacing` (`SPACE_2XS`), `window_margin` (`SPACE_L`), rayons et épaisseurs des widgets.
Une zone ne modifie le style que localement, et avec des jetons.

### Sections de zone

`theme.rs` contient six sections vides, une par zone : `// --- zone: panels ---`,
`// --- zone: bars ---`, `// --- zone: node-editor ---`, `// --- zone: params ---`,
`// --- zone: windows ---`, `// --- zone: viewer ---`. Une zone ajoute ses aides propres
**dans sa section seulement** (les sections sont séparées par du code existant : des ajouts
parallèles ne se chevauchent pas à la fusion). Un jeton commun nouveau va dans la section des
jetons, en haut, et se signale dans le rapport de la tâche.

## Répartition des fichiers par zone

Chaque zone ne modifie que ses fichiers (chemins relatifs à `crates/projekt-app/src/`). Dans
`app.rs`, partagé, chaque zone ne touche que ses fonctions.

| Zone | Fichiers | Dans `app.rs` |
| --- | --- | --- |
| panels | `panels/**`, `performance_view.rs`, `performance_view/**` | - |
| bars | `app/ui.rs`, `toasts.rs`, `update/indicator.rs` | `menu`, `menu_language`, `bar_state`, `indicator_*`, `banner_update` |
| node-editor | `view.rs`, `comments.rs`, `previews.rs`, `sync.rs` (dessin seulement) | - |
| params | `library.rs`, `binding.rs`, `curves.rs`, `keyframes_editor.rs`, `search.rs`, `catalog.rs` | `panel_params`, `panel_multiple`, `panel_component`, `field_name`, `tree` |
| windows | `help.rs`, `cues_panel.rs`, `export_window.rs`, `code_window.rs`, `code_editor/**`, `subtitles_editor.rs`, `projectors.rs`, `screens.rs`, `journal.rs`, `audio_diagnostics.rs` | `window_*`, `show_window_*`, `search_tab` |
| viewer | `mapping.rs`, `mapping/**`, `framing.rs`, `framing/**`, `preview_modes.rs` | `viewer`, `viewer_mapping_button`, `show_outputs` |

Tous : `theme.rs` (sa section de zone seulement), `crates/projekt-i18n/locales/fr` et
`locales/en` (ses clés), `scripts/gui-test/audit/<zone>/` (ses scénarios).

Les textes d'interface changés le sont en français **et** en anglais. Jamais de tiret cadratin ni
demi-cadratin, ni dans le code ni dans les textes.

## Prouver qu'une zone est propre

```sh
cargo build --release -p projekt-app
sh scripts/ui-audit.sh <zone>
```

Puis regarder `target/ui-audit/report.txt` et les captures de
`target/ui-audit/<taille>/<zone>/<scénario>/`. Le rapport de la tâche cite le total du rapport
(défauts, marqués, scénarios en échec) avant et après, et les captures regardées.
