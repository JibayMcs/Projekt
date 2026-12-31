# Calibrage par caméra : assistant, motifs projetés et décodage

Projekt projette des motifs, une caméra fixe (téléphone sur pied, webcam) les filme, et on en déduit
pour chaque pixel de la caméra le pixel du projecteur qui l'éclaire. Le calcul (`projekt-graph`) ne
connaît ni nœud, ni interface, ni fichier vidéo ; l'assistant (`projekt-app`) est décrit plus bas.

## Morceaux

| Où (`projekt-graph/src/`) | Rôle |
|---|---|
| `structured_light.rs` | réglages, séquence, dessin des motifs, raisons de refus (`Refusal`) |
| `structured_light/video.rs` | première lecture de la vidéo, choix des images (`VideoScan`, `VideoPlan`), `decode_video` |
| `structured_light/decode.rs` | seconde lecture, codes de chaque pixel (`Decoder`) |
| `structured_light/map.rs` | carte caméra vers projecteur (`CameraMap`), carte inverse, points, polygones, homographie |
| `camera_warp.rs` | image redressée : cadre, grille, recadrage et fondu de chaque projecteur, création des nœuds |

Les textes des refus sont dans `nodes_projector.toml` (`engine.structured_light.*`).

## Assistant

Menu Projection, « Calibrer avec une caméra… ». Quatre étapes : choisir, cadrer, mesurer, vérifier.

| Où (`projekt-app/src/`) | Rôle |
|---|---|
| `calibration.rs` | état de la fenêtre, fils de travail, `frame()` appelé une fois par image |
| `calibration/steps.rs` | dessin de chaque étape |
| `calibration/projection.rs` | images projetées, compte à rebours, rythme, raisons d'arrêt |
| `calibration/live.rs` | mesure motif par motif avec une caméra vue par le PC |
| `calibration/film.rs` | mesure à partir d'une vidéo (téléphone ou fichier) |
| `calibration/measurement.rs` | verdict, conseils, fichier de mesure |
| `calibration/review.rs` | zone mesurée sur la photo, places des croix de la mire |
| `calibration/phone.rs` | page du téléphone, QR codes, Wi-Fi temporaire (`calibrage-telephone.md`) |
| `calibration/straighten.rs` | fenêtre « Redresser l'image » : état, calcul hors du fil de l'interface, commande |
| `calibration/straighten/view.rs` | photo, cadre et poignées, zones, verdict, choix des projecteurs |
| `calibration/straighten/series.rs` | mesure de plusieurs projecteurs, contrôle de la caméra |
| `calibration/straighten/blackout.rs` | fenêtres noires sur les autres projecteurs |
| `calibration/straighten/files.rs` | écriture des images de fondu |
| `calibration/bench.rs` | mur, projecteur et caméra simulés, pour les essais seulement |

Textes : `crates/projekt-i18n/locales/*/calibration.toml` et `calibration_warp.toml`.

### Projection

Une fenêtre à part, sans cadre et au premier plan, couvre l'écran choisi. Celle du spectacle continue
dessous : fermer la première suffit à la retrouver. Les motifs sont dessinés par l'interface dans cette
seule fenêtre. Ils n'entrent ni dans le graphe ni dans le moteur, donc ni mapping, ni NDI, ni Spout, ni
export. La taille réelle de la fenêtre, en pixels, fixe celle des motifs : un texel par pixel. Rien n'est
projeté avant que sa position et sa taille soient celles de l'écran choisi : le système peut numéroter les
écrans autrement que Projekt, les autres numéros sont alors essayés, en noir.

La projection s'arrête, et la mesure en direct avec elle, dans tous ces cas : Échap dans n'importe quelle
fenêtre de Projekt, fermeture de la fenêtre ou de l'assistant, F10, écran débranché ou changé de
résolution (liste des écrans relue toutes les 0,7 s), fenêtre qui ne couvre pas l'écran en 5 s, retard
de plus de 30 % d'un pas pendant un film, caméra muette pendant 2 s, erreur de calcul.

Clignotement : au plus 2,5 changements par seconde à la vitesse normale, 1 à la vitesse lente. Un
avertissement est affiché au-dessus du bouton de lancement.

### Mesure en direct

Rien ne dit quand une image de caméra a été prise, seulement quand elle arrive. Le retard est donc
mesuré d'abord : noir, blanc, noir, et le temps que met l'image à se stabiliser. Chaque motif est ensuite
lu sur deux images arrivées après ce délai, avec une marge. Si un motif large et son inverse se
ressemblent, l'image attendue n'est pas arrivée : attente d'une seconde de plus, puis refus.

### Fichier de mesure

`calibration/<nom>.projekt-calibration`, à côté du projet. Les mesures sont trouvées en listant ce
dossier : aucun chemin n'est écrit dans le projet, le tout se déplace ensemble. Deux projets du même
dossier partagent leurs mesures.

| Partie | Contenu |
|---|---|
| 8 octets | `PRJKCAL1` |
| 4 octets | longueur de l'en-tête |
| en-tête | JSON : version, nom, date, sortie, tailles, statistiques, longueurs |
| photo | JPEG, la scène éclairée en blanc |
| carte | deflate : état de chaque pixel, puis écart avec le précédent en 1/64 px |
| 4 octets | CRC-32 de tout ce qui précède |

Écriture dans un fichier voisin, puis lien physique : un nom déjà pris n'est jamais remplacé sans
accord, même s'il apparaît entre-temps. Un fichier abîmé est listé avec son problème et ne cache pas les
autres. `measurement::list` et `measurement::load` suffisent pour s'en servir ailleurs.

### Téléphone Android en webcam USB

Vérifié le 30/12/2026. La
[documentation d'Android](https://source.android.com/docs/core/camera/webcam) annonce la fonction à
partir d'Android 14 QPR1, si le fabricant l'active (`ro.usb.uvc.enabled`), sans liste de modèles.
[Google](https://support.google.com/pixelcamera/answer/14274129) la décrit pour les Pixel : câble de
données, notification USB, « Webcam ». La presse la signale aussi sur
[Galaxy S26](https://www.androidcentral.com/phones/samsung-galaxy/galaxy-s26-can-now-double-as-a-webcam).
L'interface ne promet donc aucun modèle et renvoie au QR code si le choix n'apparaît pas.

### Essais

`cargo test -p projekt-app --lib calibration::` : la même scène simulée est mesurée par une vidéo H.264
envoyée au serveur du téléphone et par une caméra virtuelle, puis les deux cartes sont comparées. Les
scénarios `calibration-*` de l'audit jouent l'assistant à l'écran.

## Placer les points du calage 3D sur la photo

La fenêtre du calage 3D (`calage-3d.md`) propose « Placer sur la photo » quand le dossier du projet
contient une mesure de la sortie : on choisit un sommet sur le modèle, puis on clique le même endroit
sur la photo de la façade. La mesure donne le pixel du projecteur, et la paire est écrite dans
`channels.projector_align` comme une croix placée à la souris : les deux méthodes se mélangent et se
corrigent. Tout est dans `projekt-app/src/projector_align/photo.rs`.

- **Mesures proposées** : celles dont l'écran est celui d'une sortie qui montre le Rendu 3D. Sans
  écran choisi sur la sortie (ou écran débranché), toutes. La plus récente d'abord. Liste relue toutes
  les 2 s et fichier lu dans un fil à part.
- **Gestes** : un appui sur un repère le saisit, ailleurs il place le point choisi (sinon le premier à
  placer) ; l'écriture a lieu au relâchement, en une annulation. Loupe sous le pointeur avec le pixel
  du projecteur lu, molette pour zoomer, glisser au clic droit pour déplacer la photo.
- **Refus** : endroit non éclairé, trop éclairé, contradictoire, trop peu mesuré ou hors de l'image
  du projecteur. Rien n'est écrit et la raison est affichée.
- **Résolution** : les places sont en parts de l'image ; une mesure d'une autre taille que celle du
  nœud est dite, et des proportions différentes sont un avertissement.
- **Mesure périmée** : un projecteur ou une caméra déplacés depuis ne se détectent pas. La date et
  l'âge de la mesure sont affichés, avec le conseil de la refaire.

### Erreur mesurée de bout en bout

Test `framing::projector_align::photo::tests` : bâtiment simulé à trois profondeurs, projecteur
1280 x 720 et caméra 960 x 540 de poses connues, motifs décodés par le vrai décodeur, mesure écrite puis
relue. Trois points sont placés à la souris sur la façade (position exacte), cinq cliqués sur la photo,
au point d'écran près comme avec une souris.

| Grandeur | Valeur |
|---|---|
| erreur d'un point cliqué sur la photo, au plus | 1,4 px de projecteur |
| erreur moyenne du calage | 0,48 px |
| écart du projecteur trouvé au vrai, sur les sommets, au plus | 0,96 px |
| angles trouvés (vrais : 18 et 4 degrés) | 18,5 et 4,2 degrés |
| champ trouvé (vrai : 38 degrés) | 36,9 degrés |
| position (distance réelle : 7) | 0,24 d'écart |

Le champ et la distance se compensent en partie, les sommets étant peu étagés en profondeur : les
points tombent juste, la pose elle-même est moins sûre.

### Limite : les bords de relief

Sur le bord d'un élément en saillie, la caméra voit deux surfaces, et le décodeur écarte une bande
d'environ 6 pixels de caméra de part et d'autre : le coin exact est refusé. Choisir des sommets à plat
(coins de fenêtres, détails de la façade) ou des coins qui se détachent sur le vide, ou placer ce point
à la souris. Un clic décalé vers l'intérieur jusqu'à être accepté fausse le point d'autant.

## Utilisation du calcul

```rust
let settings = PatternSettings { width: 1920, height: 1080, ..Default::default() };
// Projection : settings.pattern_at(secondes), puis pattern.render(&settings).
let map = decode_video(&settings, &DecodeOptions::default(), || frames_of_the_video())?;
let corners = map.locate_polygon(&window_on_the_photo)?;
```

La vidéo est lue deux fois. Pour un flux qu'on ne peut pas relire, l'enregistrer d'abord.
Les positions sont continues : le pixel (0, 0) couvre 0 à 1, son centre est (0,5 ; 0,5).

## Séquence

1. Repère de début : 8 images noires ou blanches, `N B B B N N B N`. Trois images égales de suite
   n'arrivent jamais dans les motifs, où chacun est suivi de son inverse.
2. Blanc, noir.
3. Colonnes en Gray code, chacune suivie de son inverse, puis lignes. Le motif de contrôle (bandes de
   8 cases) passe en premier, puis du plus large au plus fin.
4. Les motifs de contrôle des colonnes et des lignes, une seconde fois.
5. Repère de fin : celui du début, à l'envers.

`min_stripe` est la largeur des bandes les plus fines (8 px par défaut). Une case, la plus petite
position distinguée avant interpolation, fait la moitié. `step_seconds` vaut 0,4 s par défaut.

| Projecteur | Bandes les plus fines | Images | Durée à 0,4 s |
|---|---|---|---|
| 1920 x 1080 | 16 px | 54 | 21,6 s |
| 1920 x 1080 | 8 px | 58 | 23,2 s |
| 1920 x 1080 | 4 px | 62 | 24,8 s |
| 3840 x 2160 | 8 px | 62 | 24,8 s |

## Méthode

- **Comparaison motif et inverse**, comme `GrayCodePattern` d'OpenCV : ni la couleur du mur ni la
  lumière ambiante ne comptent. Ici le seuil est relatif au contraste propre du pixel.
- **Exposition** : la somme d'un motif et de son inverse est la même lumière pour tous les motifs. Le
  rapport d'exposition entre les deux images en est déduit sur toute l'image, à chaque paire.
- **Bit faible** : deux codes voisins ne diffèrent que d'un bit. Un pixel avec un seul bit faible est
  sur le bord entre deux cases voisines, position connue. Sinon il est écarté.
- **Interpolation** : plan ajusté aux positions voisines, sur trois cases et demie environ. Au pli entre
  deux murs, la lecture brute est gardée si elle s'écarte trop du plan.
- **Pixels écartés** : non éclairés, contraste insuffisant, saturés, codes contradictoires, isolés,
  voisinage irrégulier, ou lus en miroir (impossible sur une vraie surface).
- **Découpage de la vidéo** : 1536 pixels isolés par image, et non des moyennes, qui effaceraient les
  bandes fines. Les repères donnent le début, puis chaque changement d'image est daté pour ajuster le
  décalage et la vitesse entre les deux horloges (0,5 % au plus). Jusqu'à 4 images sont
  gardées par motif, entre 25 et 85 % de son affichage.
- **Homographie** : tirages de quatre points (RANSAC), puis moindres carrés sur les points d'accord.
  Refusée sous 70 % de points d'accord.
- **Polygone** : chaque coin est lu sur place. Un coin non mesuré (vitre sombre) est déduit du plan de
  la zone, si au moins 20 % de la zone est mesurée et qu'un pixel fiable est proche de ce coin.

## Refus

Jamais de carte douteuse : une raison à la place.

- repère de début ou de fin absent, vidéo coupée, figée ou interrompue, motif sans image stable ;
- rien ne change dans l'image, projection trop faible, surexposée, ou bandes trop fines ;
- caméra bougée : la seconde vue des motifs de contrôle mesure le déplacement, même sur un mur uni.
  Limite de 0,75 pixel de caméra (`max_motion`) ;
- codes contradictoires sur plus de 60 % des pixels éclairés, ou carte irrégulière ou repliée sur plus
  de 25 % des pixels fiables. C'est ce qui trahit une caméra bousculée puis revenue en place ;
- taille d'image qui change, temps qui reculent, plus de 20 000 images ;
- pour un point ou une zone : non mesuré, pas plan, hors de portée du projecteur.

## Erreurs mesurées

Simulation : projecteur 1920 x 1080, caméra 1920 x 1080 à 0,9 m sur le côté, mur à 3 m environ,
bandes de 8 px, 2 images par motif, bruit d'écart type 2 niveaux, flou de 3 px. Erreur en pixels de
projecteur sur les pixels fiables, sans passer par le découpage de la vidéo.

| Cas | Moyenne | 95 % sous | Maximum | Quadratique | Estimée |
|---|---|---|---|---|---|
| mur plat vu de biais | 0,12 | 0,25 | 2,2 | 0,17 | 0,40 |
| coin de deux murs | 0,11 | 0,22 | 2,4 | 0,16 | 0,38 |
| mur courbe | 0,10 | 0,20 | 2,1 | 0,15 | 0,38 |
| coin, caméra tournée de 90 degrés | 0,11 | 0,22 | 2,4 | 0,16 | 0,38 |
| mur, bandes de 4 px | 0,10 | 0,20 | 1,5 | 0,12 | 0,17 |
| mur, bandes de 16 px | 0,20 | 0,39 | 5,0 | 0,30 | 0,88 |
| mur, caméra 1280 x 720 | 0,15 | 0,32 | 2,3 | 0,21 | 0,36 |
| courbe, bruit de 6 niveaux | 0,10 | 0,20 | 2,1 | 0,15 | 0,38 |
| courbe, flou de 7 px | 0,12 | 0,22 | 3,4 | 0,24 | 0,38 |
| courbe, ambiante 110 pour 60 de projection | 0,10 | 0,20 | 2,1 | 0,15 | 0,38 |

La couverture dépasse 99 % des pixels éclairés dans tous ces cas. Les maximums sont au bord de la
projection. `estimated_error`, à comparer à l'erreur quadratique, est prudente : 1,3 à 4 fois l'erreur
réelle.

Caméra 3840 x 2160 : 0,07 px en moyenne. Le décodeur alloue 213 Mo au départ (27 octets par pixel) et
rien de plus ensuite, quelle que soit la durée. La première lecture garde 1,5 Ko par image, moins de
64 Mo pour la plus longue vidéo acceptée. Temps de calcul : environ 2 s pour 2 images par motif, plus
0,4 à 1,1 s à la fin, sans compter le décodage de la vidéo.

Refaire les mesures (une minute environ) :

```sh
cargo test --release -p projekt-graph structured_light::tests::measure -- --ignored --nocapture
```

## Image redressée

Étape Vérifier, « Redresser l'image ». Un cadre est posé sur la photo, l'image du projet le remplit et
paraît droite **depuis l'endroit de la caméra**, et de là seulement : la fenêtre le rappelle. Le mur peut
être plat, en coin ou courbe.

- **Cadre proposé** : le plus grand rectangle éclairé aux proportions de l'image. Les petits trous de
  mesure sont comblés projecteur par projecteur, pour ne pas prendre pour éclairé le creux sombre entre
  deux projections.
- **Grille** : moindres carrés sur les pixels mesurés, avec une rigidité qui évite les plis. Le nœud
  `texture.grid_warp` est réutilisé tel quel : 5, 9 puis 17 points par côté, interpolation linéaire ou
  courbe. Une grille plus fine n'est gardée que si elle est nettement plus précise. Une grille repliée
  est refusée.
- **Zone non mesurée** : la grille est prolongée jusqu'à 3 % de la diagonale de la photo. Au-delà, la
  zone est coloriée, son étendue est écrite, et elle reste noire.

Chaque projecteur reçoit : recadrage, fondu s'il en faut un, grille à la résolution du projecteur, sortie
vers son écran. Le tout est groupé dans un composant, créé en **un seul pas d'annulation**. Aucun nœud
existant n'est touché.

## Plusieurs projecteurs

« Mesurer plusieurs projecteurs » mesure les sorties l'une après l'autre, les autres couvertes de noir,
sans bouger la caméra. Le premier est mesuré une seconde fois à la fin : au-delà de 0,75 pixel de caméra
d'écart, la série est refusée. Des mesures prises séparément restent utilisables, avec un avertissement :
rien ne prouve que la caméra était au même endroit.

Toutes les grilles visent le même cadre, celui de la photo. Dans la zone partagée, la part de chacun suit
la distance au bord de sa propre projection, adoucie, puis divisée par la somme des parts : elles font
toujours 1, même si le recouvrement est oblique. L'image de fondu contient `part^(1/gamma)`, car le
projecteur applique son gamma ensuite (2,2 par défaut, réglable). Huit projecteurs au plus.

Un fondu est toujours un PNG du dossier `calibration` à côté du projet, lu par un nœud image et cité par
un chemin relatif. Il prend un numéro neuf et n'est créé que si le fichier n'existe pas : rien n'est
jamais remplacé. Annuler retire les nœuds, pas ces images.

### Erreurs mesurées

Simulation : caméra 960 x 720, projecteurs 1920 x 1080, bruit de mesure et 2 % de pixels manquants. Écarts
en pixels de caméra : moyenne / 95 % sous / maximum.

| Projecteurs | Mur | Écart à l'image droite | Écart entre projecteurs | Somme des lumières (min à max, écart type) |
|---|---|---|---|---|
| 1 | plat | 0,004 / 0,011 / 0,020 | | |
| 1 | coin | 0,051 / 0,296 / 0,705 | | |
| 1 | courbe | 0,008 / 0,035 / 0,088 | | |
| 2 | plat | 0,006 / 0,022 / 0,070 | 0,005 / 0,015 / 0,043 | 0,995 à 1,004 (0,0012) |
| 2 | coin | 0,031 / 0,130 / 0,780 | 0,064 / 0,262 / 0,902 | 0,986 à 1,012 (0,0017) |
| 2 | courbe | 0,005 / 0,015 / 0,037 | 0,007 / 0,020 / 0,041 | 0,995 à 1,005 (0,0016) |
| 3 | plat | 0,007 / 0,026 / 0,050 | 0,010 / 0,031 / 0,059 | 0,995 à 1,005 (0,0013) |
| 3 | coin | 0,032 / 0,151 / 0,894 | 0,084 / 0,369 / 0,937 | 0,995 à 1,005 (0,0015) |
| 3 | courbe | 0,011 / 0,028 / 0,113 | 0,022 / 0,066 / 0,118 | 0,995 à 1,006 (0,0016) |

Les recouvrements sont obliques et font 52 à 60 % du cadre. Les maximums sont au pli du coin, qu'une
grille arrondit entre deux points.

Un second essai passe par les vrais nœuds, sur la carte graphique (damier de 16 x 9 cases, projecteurs
1280 x 720). Vu de la caméra, le damier n'est faux nulle part à plus de 0,25 pixel d'un bord de case. Les
cases blanches valent 1,000 avec un projecteur, 0,993 à 1,006 avec deux, 0,991 à 1,006 avec trois.

```sh
cargo test -p projekt-graph --lib camera_warp -- --nocapture
cargo test -p projekt-app --lib straighten -- --nocapture
cargo test -p projekt-app --lib a_whole_series_needs_no_hand -- --ignored
```

Le scénario `calibration-warp` de l'audit joue la fenêtre à l'écran. Ses deux mesures viennent de
`makes_the_measurements_of_the_interface_test` (test ignoré par défaut).

## Limites

- Image redressée : juste depuis un seul point de vue. Vue d'ailleurs, elle se déforme, surtout sur un
  coin ou un mur courbe.
- Fondu : le noir d'un projecteur n'est pas noir, la zone partagée reste donc plus claire dans les scènes
  sombres. Les différences de luminosité et de couleur entre projecteurs ne sont pas compensées. Le gamma
  n'est pas mesuré.
- Le contrôle de la caméra n'est pas enregistré avec les mesures : rouvertes plus tard, celles d'une série
  affichent le même avertissement que des mesures séparées.
- Une vidéo lue avec un autre écran, une autre vitesse ou d'autres bandes que ceux du film peut donner
  une carte fausse sans refus. L'assistant garde les réglages de la dernière projection, et conseille de
  les vérifier quand une partie de l'image manque.
- Sous Wayland, le choix de l'écran et le premier plan dépendent du bureau : non essayé.
- Tout est simulé : rien n'a encore été filmé avec un vrai projecteur et un vrai téléphone. Le
  traitement d'image des téléphones (contraste local, compression) reste à vérifier.
- Une bousculade brève peut laisser passer quelques erreurs près des bords de bandes : dans les essais,
  95 % des pixels restent sous 2 px et le maximum sous 10 px.
- Une surface brillante qui renvoie la projection vers un autre mur peut fausser des pixels. La
  séparation entre lumière directe et indirecte (Moreno et Taubin) n'est pas faite.
- Verrouiller l'exposition et la mise au point du téléphone reste préférable.

## Sources

- [Moreno et Taubin, Simple, Accurate, and Robust Projector-Camera Calibration (2012)](http://mesh.brown.edu/calibration/files/Simple,%20Accurate,%20and%20Robust%20Projector-Camera%20Calibration.pdf),
  d'après des résumés, le PDF n'ayant pas pu être ouvert ;
- [OpenCV, `graycodepattern.cpp`](https://github.com/opencv/opencv_contrib/blob/master/modules/structured_light/src/graycodepattern.cpp) ;
- [Unsynchronized Structured Light](https://www.researchgate.net/publication/283643004_Unsynchronized_Structured_Light),
  qui sépare les images mélangées ; ici elles sont écartées, chaque motif restant affiché assez longtemps.
