# Surfaces de mapping (`texture.surfaces`)

Un seul nœud porte toutes les surfaces d'une sortie : quadrilatères, triangles, ellipses, polygones et grilles, chacune avec sa source, sa région, son opacité, son bord adouci et son mode de fusion. Il évite une chaîne Coin 4 points, Masque et Composite par surface. Ces nœuds restent inchangés.

## Entrées et réglages

| Port ou paramètre | Rôle |
|---|---|
| `input_1` à `input_8` | Sources, facultatives. Seules celles d'une surface visible (et d'opacité non nulle) sont évaluées. |
| `channels` | Canaux qui pilotent l'opacité des surfaces, facultatif. |
| `surfaces` | Liste des surfaces en JSON (paramètre texte masqué, voir plus bas). |
| `channel_mode` | 0 : par nom. 1 : par rang. |
| `quality` | 1, 4 ou 16 points par pixel, comme `texture.corner_pin` (16 par défaut). Sans effet sur les grilles. |

La résolution « Héritée » est celle de la première entrée reliée, comme pour les autres nœuds.

### Opacité par canaux

La valeur du canal, ramenée entre 0 et 1, **multiplie** l'opacité de la surface. Sans canal correspondant, ou si sa valeur n'est pas finie, l'opacité réglée s'applique.

- Par nom : le canal qui a exactement le nom de la surface, sinon celui qui a son numéro (`1` pour la première de la liste, celle du dessous). Deux surfaces de même nom suivent le même canal.
- Par rang : le premier canal pilote la première surface, et ainsi de suite.

## Modèle

`crates/projekt-graph/src/surfaces.rs`, sans GPU, partagé par le moteur et l'application. L'ordre de la liste est l'ordre d'empilement, la dernière surface est au-dessus.

```json
[{"id": 1, "name": "Fenêtre", "shape": "quad", "points": [[0.1, 0.1], [0.4, 0.1], [0.4, 0.6], [0.1, 0.6]],
  "source": 1, "region": [0, 0, 0.5, 1], "opacity": 1, "feather": 0.02, "blend": "add", "visible": true, "locked": false}]
```

| Champ | Valeurs | Défaut |
|---|---|---|
| `id` | entier unique, stable | plus petit numéro libre |
| `shape` | `quad`, `triangle`, `ellipse`, `polygon`, `grid` | `quad` |
| `points` | quad et ellipse : 4 coins (haut gauche, haut droit, bas droit, bas gauche) ; triangle : 3 (haut, bas droit, bas gauche) ; polygone : 3 à 64 ; grille : `cols` x `rows`, ligne par ligne. Entre -2 et 3. | forme qui remplit la sortie |
| `cols`, `rows`, `smooth` | grille : 2 à 17 points par axe, interpolation bicubique | 3, 3, `false` |
| `source` | entrée, de 1 à 8 | 1 |
| `region` | `[x, y, largeur, hauteur]`, ou 3 points (triangle) ou 4 points (autres formes), dans l'image source | image entière |
| `opacity` | 0 à 1 | 1 |
| `feather` | largeur du bord adouci, vers l'intérieur, en fraction de la hauteur (0 à 0,5) | 0 |
| `blend` | `normal`, `add`, `subtract`, `multiply`, `screen`, `overlay`, `difference`, `lighten`, `darken` | `normal` |
| `visible`, `locked` | `locked` protège de `move_surface`, sans effet sur le rendu | `true`, `false` |

Lecture : au plus 128 surfaces et 4 Mio de texte. Un JSON abîmé, une valeur hors bornes ou non finie, un mauvais nombre de points ou un identifiant en double donnent une erreur sur le nœud, avec le numéro de la surface ; la dernière image valide reste affichée. Un quadrilatère ou un triangle plat ou replié n'est pas une erreur du nœud : cette surface n'est pas dessinée et un avertissement la nomme, pour ne pas figer toute la façade pendant un calage. C'est une différence voulue avec `texture.corner_pin`.

Fonctions pour l'éditeur : `parse_surfaces`, `write_surfaces`, `add_surface`, `duplicate_surface`, `remove_surface`, `move_surface`, `reorder_surface`, `find_surface`, `surface_at` et `surfaces_at` (toutes les surfaces sous un point, de haut en bas ; celles qui sont verrouillées sont incluses).

## Rendu

`crates/projekt-engine/src/operators/texture_surfaces.rs`.

- Toutes les surfaces sont dessinées dans une seule passe, chacune par le rectangle qui l'entoure, dans une texture d'accumulation (16 bits flottants, alpha prémultiplié). Une passe finale écrit la sortie en alpha non prémultiplié.
- Quad, triangle, ellipse : homographie inverse, avec les mêmes échantillons que `texture.corner_pin`. L'homographie est maintenant dans `projekt-graph`, pour servir aussi au test sous un point. Trois points ne définissent qu'une transformation affine : un triangle n'a donc pas de fuite propre ; pour en avoir une, utiliser un quadrilatère.
- Polygone : découpe par distance signée. L'image garde le cadre du rectangle englobant, elle n'est pas déformée.
- Grille : la carte de déplacement de `texture.grid_warp` (même maillage, même passe, deux fois la taille de la sortie). Les grilles qui ne se chevauchent pas partagent une seule carte. Au-delà de 262 144 sommets en tout, la subdivision (16) est réduite pour toutes les grilles.
- Bord adouci : distance au contour, calculée seulement si `feather` est positif.

La passe n'est coupée que dans deux cas :

1. une grille en chevauche une autre de la même carte : la carte est redessinée ;
2. un mode de fusion qui lit l'image du dessous (tous sauf normal, addition et écran) recouvre une surface de la même passe : le rectangle concerné est d'abord copié. Sans rien dessous, la surface est dessinée en mode normal, ce que donnent tous les modes sur du transparent.

Mémoire en 1080p : 16 Mio pour l'accumulation, 63 Mio de plus s'il y a des grilles, 16 Mio de plus pour les modes qui lisent le dessous. Rien ne dépend du nombre de surfaces, sauf les maillages.

La géométrie n'est préparée que si la liste, la taille ou la qualité change. Une opacité pilotée par un canal ne réécrit qu'un tampon.

## Coût GPU mesuré

1920 x 1080, NVIDIA GeForce RTX 4070 Laptop, Vulkan, temps du nœud seul par les horodatages du GPU :

`cargo test -p projekt-engine --lib surfaces_cost -- --ignored --nocapture`

Un autre programme utilisait le GPU pendant la mesure (plus de 90 % d'occupation). Les valeurs sont donc les plus basses sur 70 images : le partage du GPU ne peut qu'ajouter du temps. Deux séries donnent les mêmes minimums à moins de 10 % près.

Surfaces côte à côte, qui remplissent ensemble l'essentiel de l'image (ms) :

| Forme | 1 surface | 16 surfaces | 64 surfaces |
|---|---|---|---|
| Quad, 1 point par pixel | 0,09 | 0,17 | 0,17 |
| Quad, 16 points (défaut) | 0,39 | 1,8 | 2,0 |
| Ellipse, 16 points | 0,37 | 1,4 | 1,6 |
| Polygone, 16 points | 0,35 | 1,4 | 1,6 |
| Grille 3 x 3 | 0,26 | 0,41 | 0,47 |

64 quads à bord adouci, 16 points : 2,0 ms.

Pire cas, des quads plein écran empilés (ms) :

| | 16 surfaces | 64 surfaces |
|---|---|---|
| Normal, 1 point | 0,8 | 3,1 |
| Normal, 16 points | 7,1 | 29 |
| Produit, 1 point | 1,7 | 8,2 |
| Produit, 16 points | 9,1 | 41 |

Le coût suit la surface couverte et la qualité, peu le nombre. À couverture égale, 16 surfaces coûtent plus qu'une seule en 16 points, sans doute parce que chacune réduit l'image entière et que les lectures sont alors plus dispersées dans la source (pas de mipmaps). Pour de nombreuses surfaces plein écran empilées, baisser la qualité.

## Tests

- Modèle : valeurs par défaut, aller-retour, textes abîmés, tronqués ou démesurés, opérations, surface sous un point.
- Images : quad comparé à `texture.corner_pin` (5 formes, 3 qualités, tolérance 2 sur 255), grille à `texture.grid_warp` (3 grilles, 2 interpolations, tolérance 3), chaque mode de fusion à `texture.composite`, sur tous les pixels.
- Découpe des formes, région source, bord adouci, canaux, entrées évaluées, grilles qui se chevauchent, plan des passes, 128 grilles de 17 x 17.
