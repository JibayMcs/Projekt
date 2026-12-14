# Audit de la zone node-editor

Zone : `view.rs`, `comments.rs`, `previews.rs`, `sync.rs` (dessin) et la section
`// --- zone: node-editor ---` de `theme.rs` (voir `CHARTE.md`). Scénarios :
`scripts/gui-test/audit/node-editor/` (`demo-zooms`, `component-open`, `comments`, `pendulums`),
joués par `sh scripts/ui-audit.sh node-editor` à 1600x900 et 1280x720.

## Avant

Rapport du détecteur (binaire du commit eb82993, captures dans `target/ui-audit-before/`) :

| Taille | Défauts | Marqués | Scénarios en échec |
| --- | --- | --- | --- |
| 1600x900 | 1 | 13 | 0 |
| 1280x720 | 9 | 13 | 0 |

- 8 des 9 défauts à 1280x720 sont ceux de la barre d'outils (`offscreen (shape) [0,29 1349x44]`
  et `overlap 'Ableton : en attente de Projekt Link' / 'NN i/s'`, étape 00 de chaque scénario) :
  zone **bars**, hors de cette tâche ;
- `overlap 'Analyse audio (sortie système)' / 'output'` (`component-open` étape 00, les deux
  tailles) : deux nœuds superposés dans soleil ;
- 13 marques `elided` : titres de nœuds et liaisons raccourcis parce que tout est minuscule au
  cadrage de départ.

## Défauts relevés

Étapes : captures `target/ui-audit/<taille>/node-editor/<scénario>/NN-*.png`. Chaque défaut a été
regardé en entier puis recadré et agrandi x2 ou x3 (`convert in.png -crop ... -scale 200%`),
avant puis après.

### Cadrage et lisibilité

1. **Texte des nœuds illisible au cadrage d'ouverture.** Le cadrage d'ouverture faisait tout
   tenir (zoom plancher `ZOOM_MIN` = 0,2) : 0,75 dans perfview-live (`comments` 01, titres
   d'environ 10 px), 0,3 à 0,4 dans soleil et la démo (`component-open` 02, `demo-zooms` 02 à
   1280x720 : 3 à 5 px), « GPU 0.05 ms » et les noms de ports illisibles. Les 13 marques `elided`
   en découlent.
2. **Noms de ports « rognés » : « battom », « tap », « autput », « otton ».** Ce n'est pas une
   découpe (le détecteur ne voit rien) : le texte de l'éditeur est rastérisé au zoom maximal (3,
   `crisp_magnified_text`) puis réduit, et l'atlas de police d'egui n'a pas de mipmap
   (`TextureOptions::LINEAR` fixe). À 0,75 la réduction est de 4x : les fûts fins des lettres
   tombent entre deux échantillons. Recadrage x3 de `comments` 01 : « battom », « tap »,
   « autput ». À 0,94, même projet, le texte est propre (« bottom », « top », « GPU 0.04 ms »).

### Cartes des nœuds

3. **Libellé de port à 2,5 points de sa pastille** : marge de carte 7, pastille de 11 posée à
   cheval sur le bord (5,5 à l'intérieur). `comments` 01, recadrage x3.
4. **Titre et libellés d'entrée décalés de 8 par rapport au corps** : egui-snarl commence l'en-tête
   et chaque entrée par une place vide (zone de saisie, espacement de pastille, nulles ici) suivie
   de l'espacement d'éléments ; titre et entrées à 20 du bord, aperçu, « GPU » et sorties à 12
   (recadrage x2 de `demo-zooms` 02 à 1280x720 après la première correction).
5. **Bande d'en-tête irrégulière** : en retrait de 2 sur les côtés et de 3 en haut, rayon 6 dans
   une carte de rayon 9 (coins non concentriques), titre à 5 points du bord de la bande.
   `demo-zooms` 07 (zoom 2), recadrage x2.
6. **Le contenu bouge à la sélection** : le contour passe de 1 à 2 (sélection) et l'épaisseur du
   contour compte dans la marge d'egui : la carte grandit d'un point de chaque côté, les pastilles
   se déplacent.
7. **Aperçu en double bordure** : l'aperçu dessine son propre contour (`BORDER_NODE`) dans la
   carte déjà bordée (cadre dans un cadre). `demo-zooms` 07.
8. **Badge de modulation en double surface et raccourci** : fond teinté ET contour vert dans la
   carte ; « factor <- Macr… », « offset <- Transport Ableton.bar » raccourcis dès le départ
   (marques `elided`), la valeur prenant sa largeur sur toute la hauteur. `pendulums` 05,
   `component-open` 00.
9. **Bandeau d'erreur en double bordure et information en double** : contour rouge dans une carte
   au contour rouge, titre « Erreur » alors que l'en-tête et le contour sont déjà rouges (règle 7).
   `component-open` 07, « Soleil (vidéo) ».
10. **Poignée de redimensionnement toujours visible**, 12 x 12 dans le coin : elle chevauche la
    pastille de la dernière sortie. `demo-zooms` 07 (« output » de Ondes et Mélange).
11. **Nombres magiques** : marges 7/6, 5/3, rayons 9/6/12, épaisseurs 1,5 / 2 / 2,5 / 2,4, poignée
    12, grille 40, barre du lecteur audio 16/4/2, marges de badge 5/2, 5/3 écrits en dur.

### Chevauchement des nœuds

12. **Nœuds superposés au chargement.**
    - perfview-live (`comments` 01) : « Disque sur fond » recouvre « Blanc ». Le projet est fait à
      la main, nœuds espacés de 200 alors que « Disque sur fond » mesure 220 : c'est le projet.
    - soleil (`component-open` 00, défaut `overlap`) et pendules-ableton (colonne de gauche) :
      Transport Ableton sur Source, Caméra orbitale sur Analyse audio, Transport sur Notes du slot
      1. Ces positions viennent du rangement automatique (Ctrl+R, colonnes à 296) : **la hauteur
      prévue était trop faible**. Mesures (aide d'essai, unités du graphe) contre
      `arrange::estimated_size` : nœud Texture simple 182,8 contre 168 ; Transport Ableton
      (Canaux) 189,4 contre 126 ; Caméra orbitale 205,8 contre 126. L'estimation sous-évaluait
      l'en-tête et ignorait la légende des canaux.

### Commentaires (notes et cadres)

13. **Note illisible et disproportionnée** : texte en 13 x zoom, gris 25 sur la couleur de la note
    (ici gris foncé 40,40,52 : contraste quasi nul), cadre de 120 de haut pour une ligne, note
    translucide (le nœud dessous transparaît). `comments` 01 et 05.
14. **Titre de cadre minuscule dans une barre épaisse** : « Scène » en 13 x zoom dans une bande de
    24, bande aux quatre coins arrondis (encoche sur le cadre). `comments` 01, recadrage x3.
15. **Fond du cadre peint par-dessus les nœuds** (couche Middle) : cartes et aperçus teintés de
    rose, « Blanc » apparaît rose. `comments` 01 (vu après la correction du cadrage).
16. **Poignée de redimensionnement des cadres et notes toujours visible** (coin bas droit du cadre
    « Scène »). `comments` 01.

### Autour de l'éditeur

17. **Bandeau d'aide collé aux onglets** : « Tab ou Maj+A : ajouter un nœud | ... » à 8 points de
    « Visionneuse », même taille et même ligne de base : il se lit comme un troisième onglet ; il
    reste affiché sur l'onglet Visionneuse où il ne s'applique pas. `comments` 01.
18. **Carte « Remonter »** : `egui::Frame::popup` et décalage 12 écrits à la main. `component-open`
    07.

## Corrections

- **Cadrage d'ouverture lisible (1, 2)** : `view::framing` (fonction pure, testée) calcule le
  cadrage ; F et Accueil gardent exactement l'ancien calcul (`readable = false`). À l'ouverture
  d'un projet ou d'un composant (`app.rs`, `editor` et `frame_view`), le zoom ne descend pas sous
  `theme::ZOOM_READABLE` (1, texte à sa taille normale) ; si le graphe ne tient plus, la vue en
  montre le début (gauche, haut) plutôt que le milieu. 0,88 (`TEXT_MIN / TEXT_SMALL`) a été essayé
  d'abord : le petit texte y restait crénelé (« explosian », la flèche « <- » perd son tiret).
- **Cartes (3 à 11)** : jetons `NODE_MARGIN` (`SPACE_L` x `SPACE_S`), `NODE_HEADER_INSET`
  (`SPACE_2XS`), `NODE_HEADER_MARGIN`, `NODE_RADIUS` (8) et `NODE_HEADER_RADIUS` (6, concentrique),
  `NODE_PIN` (`SPACE_L` : le libellé est à `SPACE_S` de la pastille), `NODE_STROKE_SELECTED`
  (`STROKE_STRONG`, la sélection reste lisible dézoomée ; la marge intérieure rend la différence,
  le contenu ne bouge plus), `NODE_GRIP`, `NODE_SHADOW`. `cancel_lead_spacing` reprend l'espacement
  ajouté par egui-snarl avant le titre et les entrées. Aperçu : fond en creux seul. Badge : fond
  seul ; ligne 1 l'icône, le paramètre et la valeur, ligne 2 la source sur toute la largeur, deux
  lignes au plus puis « … » et le texte entier en infobulle. Bandeau d'erreur : fond seul, sans
  titre (clé `node.badge.error` retirée en français et en anglais). Poignée : visible au survol du
  nœud seulement, `SPACE_M` de côté. Survol : couleur seule (`ACCENT` atténué), même épaisseur.
- **Hauteur prévue (12)** : `projekt-graph/src/arrange.rs`, `estimated_size` recalculée (en-tête
  48, ligne 24, légende des canaux selon leur nombre, badge 44) ; le test
  `tests_estimate::estimate_covers_the_drawn_heights` fige les hauteurs mesurées. Les projets
  d'essai ont été remis en place : soleil et pendules-ableton par `arrange_all_levels` (seuls les
  champs `position` changent), perfview-live à la main (Disque à 240, Blanc à 388, cadre « Scène »
  de 700 de haut, note à 650).
- **Commentaires (13 à 16)** : jetons `NOTE_TEXT` (`TEXT_BODY`), `FRAME_TITLE` (`TEXT_HEADING`),
  `COMMENT_PADDING` (`SPACE_M`), aide `text_on(couleur)` (texte foncé sur couleur claire, clair sur
  foncée). Note opaque, hauteur de son texte (la poignée ne règle plus que sa largeur). Cadre :
  bande de titre de la hauteur d'une ligne de titre plus deux marges, coins bas carrés, titre trop
  long raccourci avec infobulle ; fond et contour peints dans la couche de fond, sous les nœuds.
  Poignées visibles au survol seulement.
- **Bandeau d'aide (17)** : en petit, aligné à droite, seulement sur l'onglet Éditeur, raccourci
  avec infobulle s'il manque de place. **Carte « Remonter » (18)** : `theme::frame_popup()`,
  décalage `SPACE_L`.

## Après

Rapport du détecteur (binaire de cette tâche, `target/ui-audit/report.txt`) :

| Taille | Défauts | Marqués | Scénarios en échec |
| --- | --- | --- | --- |
| 1600x900 | 0 | 9 | 0 |
| 1280x720 | 8 | 5 | 0 |

- les 8 défauts à 1280x720 sont les 2 défauts de la barre d'outils (zone **bars**) répétés dans
  les 4 scénarios ; aucun défaut propre à la zone ;
- les marques restantes sont toutes `canvas` : un nœud coupé par le bord de l'éditeur parce que le
  cadrage lisible ne montre pas tout (« Relief et lignes », légende de « Caméra orbitale », « Sortie »
  de perfview-live, « brightness » de Flash après le zoom x2, « Transport Ableton.beats » d'un
  badge en bas de l'éditeur). Plus aucune marque `elided`.

Ce que montrent les captures après, défaut par défaut :

1. `comments` 02, `component-open` 02, `demo-zooms` 02 et `pendulums` 01, aux deux tailles : zoom
   1, titres en 13,5 px, ports et « GPU 0.27 ms » lisibles (recadrages x2 et x3).
2. Recadrages x2 de `demo-zooms` 02 et `comments` 02 : « bottom », « top », « output »,
   « a (opt.) » nets. Le petit texte (badges, légende des courbes, résumé de composant) peut encore
   perdre un trait fin à zoom 1 (« 4 » de « 4 nœud(s) ») : limite de l'atlas sans mipmap décrite
   au point 2. La lever demande de baisser le zoom maximal (3, `SCALE_EDITOR`), que la tâche
   demande de garder.
3. Recadrage x2 de `demo-zooms` 02 : 6 points entre la pastille et « a (opt.) ».
4. Même recadrage : « Ondes », « a (opt.) », l'aperçu et « GPU 0.15 ms » commencent sur la même
   verticale ; « output » finit sur le bord droit de l'aperçu.
5. Même recadrage : bande à 2 du bord en haut et sur les côtés, coins concentriques, titre aligné
   sur les ports.
6. `component-open` 13 (Source sélectionné) : contour bleu de 2, même taille de carte.
7. Aperçus sans contour, sur fond en creux (toutes les captures).
8. `pendulums` 05, recadrage x2 : « factor » et « 1.00 » sur la ligne de l'icône, « Macros du slot
   1.macro1 » en entier dessous, fond seul. `component-open` 02 : « relief <- Analyse audio
   (sortie … » sur deux lignes, texte entier au survol.
9. `component-open` 07, recadrage x3 : « ffmpeg : No such file or directory » sur fond rouge sans
   contour ni titre.
10. `comments` 02 à 1280x720 : poignée visible sur le seul nœud survolé (« Disque sur fond »), aucun
    autre coin ne la montre ; elle ne touche plus la pastille.
11. Code de la zone : plus aucune marge, aucun rayon ni aucune épaisseur en dur dans le style de
    l'éditeur, les badges, l'aperçu, la poignée et les commentaires (valeurs restantes : tailles de
    contenu nommées, `CURVE_HEIGHT`, `GRID_STEP` = 5 x `SPACE_M`).
12. `comments` 02 : Fond, Disque, Disque sur fond, Blanc, Flash séparés ; `component-open` 02 :
    colonne de gauche Transport / Source / Caméra orbitale sans recouvrement, le défaut `overlap`
    a disparu ; `pendulums` 01 idem.
13. `comments` 06 et 09, recadrage x2 : note d'une ligne, texte clair sur la note sombre, hauteur
    du texte plus deux marges ; la note ajoutée (jaune) a un texte foncé.
14. `comments` 02 et 06, recadrage x3 : « Scène » en taille d'en-tête dans une bande à sa mesure,
    coins bas carrés.
15. `comments` 02 : cartes grises, « Blanc » blanc, le fond rose du cadre n'apparaît qu'entre les
    nœuds.
16. `comments` 02 : aucun coin de redimensionnement sur le cadre ni sur les nœuds non survolés ;
    `comments` 06 et 09 : la souris étant au milieu du cadre « Scène », sa poignée apparaît (survol),
    celle de la note n'apparaît pas.
17. Recadrage x2 de `demo-zooms` 02 à 1280x720 : « Éditeur » et « Visionneuse » à gauche, aide en
    petit, alignée sur le bord droit de l'éditeur.
18. `component-open` 07 : carte « Source (Soleil ou repli) | Remonter » à `SPACE_L` du coin.

Netteté du zoom, F et Accueil : `scripts/gui-test/zoom.scenario` (x3,01), `zoom-out.scenario`
(x0,32) et `zoom-sharp.scenario` (0,41 / 0,81 / 2,54 puis Accueil) sortent avec le code 0 ;
`demo-zooms` 04 (F) et 08 (Accueil) cadrent tout comme avant.

## Hors de cette tâche (à reprendre)

- **Noms de ports en anglais** (« input », « output », « bottom », « top », « motion ») : ce sont
  les identifiants des ports, partagés avec les liens du fichier projet, le MCP et le panneau de
  paramètres ; les traduire à l'affichage seulement est une décision transverse.
- **Légende des courbes des nœuds Canaux** (`curves.rs`, zone **params**) : noms tronqués à 7
  caractères en deux colonnes (« distan…3.40 », « elevat…18.0 »), valeurs collées aux noms, et la
  courbe dessine son propre contour dans la carte (double bordure). `component-open` 02.
- **Barre d'outils à 1280x720** (zone **bars**) : les 8 défauts restants du rapport.
- Une note ajoutée par Édition > Ajouter une note se pose au curseur, éventuellement sur un nœud
  (`app.rs`, `add_comment`) : c'est le comportement voulu, la note se déplace ensuite.
