# Calibrage par caméra : motifs projetés et décodage

Projekt projette des motifs, une caméra fixe (téléphone sur pied, webcam) les filme, et on en déduit
pour chaque pixel de la caméra le pixel du projecteur qui l'éclaire. Ce module ne fait que le calcul :
ni nœud, ni interface, ni lecture de fichier vidéo.

## Morceaux

| Où (`projekt-graph/src/`) | Rôle |
|---|---|
| `structured_light.rs` | réglages, séquence, dessin des motifs, raisons de refus (`Refusal`) |
| `structured_light/video.rs` | première lecture de la vidéo, choix des images (`VideoScan`, `VideoPlan`), `decode_video` |
| `structured_light/decode.rs` | seconde lecture, codes de chaque pixel (`Decoder`) |
| `structured_light/map.rs` | carte caméra vers projecteur (`CameraMap`), carte inverse, points, polygones, homographie |

Les textes des refus sont dans `nodes_projector.toml` (`engine.structured_light.*`).

## Utilisation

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

## Limites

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
