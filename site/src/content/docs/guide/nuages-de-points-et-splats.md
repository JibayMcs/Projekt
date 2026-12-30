---
title: "Nuages de points et Gaussian splats"
description: "Importer des scans (PLY, XYZ, LAS, LAZ), des résultats Meshroom et des Gaussian splats, les animer avec les nœuds de points, balayage lidar et rendu en 3D."
sidebar:
  order: 21
---

Projekt sait afficher des scans : nuages de points d'un lidar ou d'une photogrammétrie, maillages texturés de Meshroom et scènes de **Gaussian splats**. Tous sont des **géométries** : on les relie à un **Rendu 3D** (`texture.render3d`), seuls ou avec d'autres objets, et on peut les découper, les colorer, les disperser ou les révéler avant le rendu.

Dans les tableaux, le nom français est celui du panneau de droite et le nom entre parenthèses est l'identifiant du paramètre.

## Importer

Le chemin d'un fichier est relatif au projet. Dans les trois nœuds d'import, le fichier est surveillé : s'il change sur le disque, il est relu pendant que Projekt tourne.

| Vous avez | Nœud |
|---|---|
| un nuage de points `.ply`, `.xyz`, `.pts`, `.txt`, `.csv`, `.las` ou `.laz` | **Import nuage de points** |
| le `texturedMesh.obj` de Meshroom | **Import OBJ** |
| le nuage SfM de Meshroom exporté en `.ply` | **Import nuage de points** |
| des Gaussian splats `.ply` (3DGS), `.splat` ou `.spz` | **Import Gaussian splats** |

Chaque import a une sortie `output` (la géométrie) et une sortie `preview` (une vignette, réglée par **Aperçu**, Ombré ou Fil de fer, et par la résolution de l'aperçu).

### Import nuage de points (`geometry.import_point_cloud`)

Les couleurs du fichier sont conservées, sinon l'intensité est affichée en gris. Un PLY qui contient des faces (un maillage de photogrammétrie) reste une surface. Un PLY de Gaussian splats est refusé, avec un message qui renvoie au nœud **Import Gaussian splats**.

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Fichier** (`file`) | le fichier à lire | vide |
| **Centrer sur la boîte englobante** (`center`) | ramène le scan à l'origine | activé |
| **Normaliser la taille** (`normalize`) | met le plus grand côté à la taille voulue | activé |
| **Taille** (`size`) | plus grand côté, si normalisée | 1 |
| **Axe vertical du fichier** (`up_axis`) | Automatique (Z pour LAS et LAZ, Y sinon), Y vers le haut, Z vers le haut | Automatique |
| **Points au maximum** (`max_points`) | décime le nuage à la lecture, de façon régulière ; 0 garde tout ; un maillage reste entier | 2 000 000 (8 millions au plus) |

Dans un fichier texte, il y a un point par ligne, avec des champs séparés par des espaces, des virgules ou des points-virgules. Sans ligne d'en-tête nommant les colonnes, la disposition dépend du nombre de champs : `x y z`, `x y z intensité`, `x y z r g b`, ou `x y z intensité r g b` (le format PTS).

Les coordonnées géoréférencées d'un LAS ou LAZ gardent leur précision : activez **Centrer** et **Normaliser** pour les retrouver devant la caméra.

### Importer un résultat Meshroom

Meshroom produit trois sortes de résultats, chacun avec son nœud.

**Le maillage texturé (OBJ).** Prenez le `texturedMesh.obj` avec son fichier `.mtl` et ses images, et gardez-les ensemble dans le même dossier. Le nœud **Import OBJ** (`geometry.import_obj`) lit les matériaux et les textures ; plusieurs textures sont réunies en un seul atlas (8192 px au plus).

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Fichier** (`file`) | le fichier `.obj` | vide |
| **Centrer sur l'origine** (`center`) | ramène le modèle à l'origine | activé |
| **Normaliser la taille** (`normalize`) | met la plus grande dimension à la taille voulue | activé |
| **Taille** (`size`) | plus grande dimension | 2 |
| **Axe vertical du fichier** (`up_axis`) | Y ou Z | Y |
| **Inverser V (textures)** (`flip_v`) | à changer si la texture apparaît à l'envers | activé |

**Le nuage SfM (PLY).** Exportez le nuage épars de Meshroom au format PLY, puis ouvrez-le avec **Import nuage de points**. Les points isolés loin du sujet se retirent avec **Recadrer des points**.

**Les Gaussian splats (PLY).** Le PLY produit par la chaîne de splatting de Meshroom s'ouvre avec **Import Gaussian splats**.

Si un scan arrive couché ou la tête en bas, changez **Axe vertical du fichier** à l'import, ou ajoutez une **Transformation 3D** après lui.

### Import Gaussian splats (`geometry.import_splats`)

Lit les PLY 3DGS (Meshroom, gsplat, nerfstudio, Postshot), les `.splat` et les `.spz` (versions 2 et 3), avec les couleurs qui changent selon l'angle de vue (harmoniques sphériques).

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Fichier** (`file`) | `.ply`, `.splat` ou `.spz` | vide |
| **Centrer la scène** (`center`) | ramène la scène à l'origine, sans se laisser entraîner par quelques points flottants très éloignés | activé |
| **Normaliser la taille** (`normalize`) | met le plus grand côté à la taille voulue | activé |
| **Taille du plus grand côté** (`size`) | si normalisée | 2 |
| **Axe vertical du fichier** (`up_axis`) | Y vers le haut, Z vers le haut, Y vers le bas (scènes entraînées : Meshroom, gsplat...), Automatique (détecté sur la scène) | Automatique |
| **Nombre maximal de splats** (`max_splats`) | décimation régulière à la lecture | 3 000 000 (8 millions au plus) |
| **Degré maximal des harmoniques sphériques** (`sh_degree`) | 0 à 3 ; plus bas, moins de mémoire et des reflets moins fins | 3 |
| **Multiplicateur de taille des splats** (`scale_multiplier`) | grossit ou affine les splats | 1 |
| **Multiplicateur d'opacité** (`opacity_multiplier`) | rend la scène plus ou moins dense | 1 |

Par défaut, la scène est normalisée (plus grand côté à 2) et son axe vertical est détecté : une scène captée en marchant (jardin, pièce, rue) est plus fine verticalement qu'horizontalement, et son ciel est plus clair que son sol. Si la scène reste couchée ou à l'envers, choisissez l'axe à la main.

Une capture à 360 degrés est entourée d'un dôme de ciel : vue de l'extérieur, la caméra du Rendu 3D ne montre que ce dôme. Placez la **Cible** du Rendu 3D au centre de la capture et réduisez la **Distance** (0,1 environ) pour vous retrouver dans la scène.

## Le rendu dans la scène 3D

Reliez la géométrie à une entrée `object1` à `object16` du **Rendu 3D**. Nuages, splats et maillages cohabitent dans la même scène.

- **Nuage de points** (des sommets sans triangles) : il est toujours dessiné en points, ronds de 2 pixels. Pour changer, ajoutez un **Matériau** (`geometry.material`) avec **Mode de rendu** sur Points : **Points : diamètre (pixels)**, **Points : forme ronde (sinon carrée)** et **Points : atténuation avec la distance**. Les points sans normale (la plupart des scans) ne sont pas éclairés : leur couleur s'affiche telle quelle.
- **Maillage texturé** : une surface normale, éclairée par la scène.
- **Gaussian splats** : dessinés après tous les maillages, triés sur le GPU du plus loin au plus proche. Un maillage opaque placé devant les cache. Le brouillard s'applique, mais le **Matériau** est sans effet sur eux : pour les recolorer, utilisez **Coloration de points**.

Deux limites à connaître :

- les splats n'écrivent pas dans la sortie `depth` du Rendu 3D : l'**Occlusion ambiante** et un flou de profondeur ne voient que les maillages ;
- chaque géométrie de splats est triée à part. Si deux scènes s'interpénètrent, réunissez-les avant le rendu avec une **Fusion** (`geometry.merge`).

Pour mélanger un nuage de points et un maillage, reliez-les plutôt à deux entrées `object` différentes du Rendu 3D qu'à une Fusion.

Les nœuds **Transformation 3D** et **Instances** fonctionnent sur les splats comme sur les maillages.

## Les nœuds de points

Ils prennent une géométrie sur leur entrée `input` et sortent `output` et `preview`. Ils agissent sur un nuage de points, sur les sommets d'un maillage ou sur des Gaussian splats (jugés par leur centre). Sauf **Coloration de points**, un maillage en ressort sous forme de nuage de points : ses triangles sont retirés (le **Bruit** et la **Dispersion** à 0 laissent toutefois l'entrée telle quelle). Pour un nuage dense à partir d'un maillage, passez d'abord par **Mesh vers points**.

### Sur la carte graphique ou sur le processeur

**Bruit de points**, **Dispersion de points** et **Coloration de points** (hors mode Projection de texture) ne réécrivent pas les points : ils ajoutent une déformation à la géométrie, que le **Rendu 3D** calcule sur la carte graphique au moment du rendu. On peut les animer en direct sur des millions de points ou de splats, par exemple en pilotant la **Quantité** avec le son, et on peut les enchaîner.

Les autres nœuds qui lisent les points, comme **Recadrer des points**, **Décimer des points**, **Balayage lidar**, **Mesh vers points**, **Déformation 3D** ou **Fusion**, ont besoin des positions et des couleurs finales. Placés après un bruit, une dispersion ou une coloration, ils font calculer le résultat sur le processeur à cet endroit, à chaque fois qu'il change : avec une animation, c'est à chaque image.

**Pour aller vite, mettez le bruit, la dispersion et la coloration en dernier dans la chaîne**, juste avant le rendu :

**Import** → **Recadrer** / **Décimer** / **Balayage lidar** → **Bruit** → **Dispersion** → **Coloration** → **Matériau** → **Rendu 3D**

**Transformation 3D**, **Instances**, **Matériau** et **Matériau shader** ne lisent pas les points : ils peuvent se placer après sans rien coûter. Un ordre différent reste possible quand l'effet le demande (la **Dispersion** avant le **Balayage lidar**, par exemple) : si les réglages en amont ne bougent pas, le calcul n'est fait qu'une fois.

Le résultat est aussi calculé sur le processeur dans deux autres cas : un **Matériau** en mode Fil de fer, et plus de 16 déformations empilées sur la même géométrie.

### Décimer des points (`geometry.points_decimate`)

Ne garde qu'une partie des points.

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Mode** (`mode`) | Un sur N, Nombre cible, Proportion | Un sur N |
| **Valeur** (`value`) | N, nombre de points, ou proportion de 0 à 1, selon le mode | 2 |
| **Choix aléatoire (sinon régulier)** (`random`) | au hasard au lieu d'un pas régulier ; en augmentant la valeur d'un Nombre cible ou d'une Proportion, on ne fait qu'ajouter des points | désactivé |
| **Graine** (`seed`) | pour le choix aléatoire | 1 |

### Recadrer des points (`geometry.points_crop`)

Coupe le nuage avec un volume.

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Forme** (`shape`) | Boîte, Sphère, Cylindre vertical, Demi-espace / plan | Boîte |
| **Centre (ou point du plan)** (`center`) | position du volume | 0, 0, 0 |
| **Taille** (`size`) | dimensions de la boîte ; Y donne la hauteur du cylindre | 1, 1, 1 |
| **Rayon** (`radius`) | sphère et cylindre | 0,5 |
| **Rotation de la boîte** (`rotation`) | en degrés | 0, 0, 0 |
| **Normale du plan (côté conservé)** (`normal`) | direction du côté gardé | 0, 1, 0 |
| **Inverser** (`invert`) | garde l'extérieur | désactivé |
| **Bord progressif** (`soft`) | fond les points près du bord | désactivé |
| **Largeur du fondu** (`fade_width`) | épaisseur de ce fondu | 0,1 |

### Bruit de points (`geometry.points_noise`)

Déplace les points avec un bruit 3D animé, calculé sur la carte graphique au rendu.

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Type de bruit** (`mode`) | Curl (tourbillons, sans amas) ou Bruit de valeur | Curl |
| **Amplitude** (`amplitude`) | force du déplacement ; 0 laisse le nuage intact | 0,1 |
| **Fréquence** (`frequency`) | finesse du motif | 1,5 |
| **Vitesse** (`speed`) | rapidité de l'animation | 0,5 |
| **Graine** (`seed`) | autre tirage | 0 |
| **Quantité par axe** (`axis_amount`) | force sur X, Y et Z | 1, 1, 1 |
| **Octaves** (`octaves`) | 1 à 4 couches de détail | 1 |

### Dispersion de points (`geometry.points_scatter`)

Fait exploser ou imploser le nuage, sur la carte graphique au rendu. Le résultat ne dépend pas du temps : c'est la **Quantité** que l'on pilote.

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Quantité (0 intact, 1 dispersé)** (`amount`) | avancement de l'explosion | 0 |
| **Distance (négative : implosion)** (`distance`) | trajet à la quantité 1 | 1 |
| **Direction** (`mode`) | Radial depuis le centre, Le long d'un axe, Aléatoire | Radial |
| **Centre** (`center`) | origine de l'explosion | 0, 0, 0 |
| **Axe** (`axis`) | pour le mode Le long d'un axe | 0, 1, 0 |
| **Turbulence** (`turbulence`) | errance pendant le trajet | 0,2 |
| **Fréquence de la turbulence** (`turbulence_scale`) | finesse de cette errance | 1,5 |
| **Dispersion des départs** (`delay`) | les points ne partent pas tous en même temps | 0,3 |
| **Dispersion des forces** (`spread`) | ils ne vont pas tous aussi loin | 0,5 |
| **Graine** (`seed`) | autre tirage | 1 |
| **Gravité (chute)** (`gravity`) | hauteur tombée à la quantité 1 | 0 |
| **Rétrécir les splats** (`shrink`) | les splats rapetissent en partant | 0 |
| **Estomper** (`fade`) | les points s'effacent en partant | 0 |

### Onde sur les points (`geometry.deform`, mode Onde)

Le mode **Onde** de `geometry.deform` déplace les points dans une direction, selon une onde animée calculée sur la carte graphique au rendu. Il existe deux formes :

- **Radiale** : des anneaux partent d'un centre, et chaque point bouge le long de son rayon (ou de la direction donnée).
- **Plane** : un sinus le long d'un axe de propagation.

Le résultat est un nuage de points : un maillage en mode Onde ressort par ses sommets, comme avec le bruit de points. Les paramètres de bruit, torsion, flexion et gonflement ne s'appliquent qu'au mode **Bruit, torsion, flexion, gonflement** (le mode par défaut), qui garde les triangles.

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Mode** (`mode`) | Bruit, torsion, flexion, gonflement, ou Onde | Bruit, torsion, flexion, gonflement |
| **Forme de l'onde** (`wave_shape`) | Radiale ou Plane | Radiale |
| **Centre** (`center`) | origine des anneaux, et de la phase pour la forme Plane | 0, 0, 0 |
| **Axe de propagation** (`axis`) | pour la forme Plane | 0, 1, 0 |
| **Direction du déplacement** (`direction`) | un vecteur ; nul : radiale (forme Radiale) ou le long de l'axe (forme Plane) | nul |
| **Longueur d'onde** (`wavelength`) | distance entre deux crêtes | 1 |
| **Phase** (`phase`) | décalage de l'onde, en degrés | 0 |
| **Vitesse** (`speed`) | vitesse de propagation, en unités par seconde | 1 |
| **Amplitude** (`amplitude`) | déplacement aux crêtes ; 0 laisse le nuage intact | 0,2 |
| **Atténuation** (`attenuation`) | perte d'amplitude par unité de distance au centre ; 0 : aucune | 0 |
| **Impulsion** (`impulse`) | un seul anneau au lieu d'un train d'ondes | désactivée |
| **Largeur de l'anneau** (`ring_width`) | largeur totale de l'anneau, en mode Impulsion | 1 |

Pour un anneau unique qui part du centre d'un objet et s'éteint avec la distance, prenez la forme Radiale, l'**Impulsion**, une **Vitesse** positive et une **Atténuation** non nulle. Pour animer en continu, liez la **Phase** ou la **Vitesse** à un canal (un oscillateur, une courbe, le son).

### Coloration de points (`geometry.points_color`)

Recolore un nuage, les sommets d'un maillage (les triangles sont conservés) ou des splats. Une entrée facultative `texture` sert à la projection. Les modes Hauteur, Distance à un point, Le long d'un axe et Couleur unie sont calculés sur la carte graphique au rendu ; le mode Projection de texture reste calculé sur le processeur (et fait aussi calculer là les déformations placées avant lui).

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Mode** (`mode`) | Hauteur, Distance à un point, Le long d'un axe, Couleur unie, Projection de texture | Hauteur |
| **Nombre de couleurs du dégradé** (`count`) | 2 à 4 | 3 |
| **Couleur 1** à **Couleur 4** (`color_1` à `color_4`) | les couleurs du dégradé | bleu, rouge, vert, jaune |
| **Position 1** à **Position 4** (`position_1` à `position_4`) | leur place de 0 à 1 | 0, 1, 0,5, 0,75 |
| **Couleur unie** (`color`) | pour le mode Couleur unie | blanc |
| **Point (distance)** (`point`) | pour le mode Distance à un point | 0, 0, 0 |
| **Direction de l'axe** (`direction`) | pour le mode Le long d'un axe | 1, 0, 0 |
| **Axe de projection de la texture** (`projection_axis`) | X, Y ou Z | Z |
| **Étendue automatique** (`auto_range`) | le dégradé couvre tout le nuage | activé |
| **Minimum** et **Maximum (étendue manuelle)** (`range_min`, `range_max`) | si l'étendue n'est pas automatique | 0 et 1 |
| **Fusion avec la couleur d'origine** (`blend`) | Remplacer, Multiplier, Ajouter | Remplacer |
| **Dosage** (`mix`) | mélange avec l'original | 1 |
| **Opacité (multiplie l'alpha des points)** (`alpha`) | transparence | 1 |
| **Splats : supprimer les reflets selon l'angle de vue** (`clear_view_dependent`) | la nouvelle couleur reste la même sous tous les angles | activé |

L'**Étendue automatique** est mesurée sur les points tels qu'ils sont avant les bruits et dispersions placés en amont : le dégradé ne se recale pas pendant qu'ils s'animent.

La projection d'une texture suit avec une ou deux images de retard. Sur un gros nuage animé, elle coûte cher : préférez un dégradé.

### Mesh vers points (`geometry.mesh_to_points`)

Échantillonne uniformément la surface d'un maillage en nuage coloré (par sa texture, sinon ses couleurs de sommets, sinon la couleur d'instance). Un nuage de points passe tel quel ; des splats deviennent des points colorés placés à leurs centres.

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Nombre de points (sur la surface)** (`count`) | densité du nuage | 200 000 (8 millions au plus) |
| **Graine** (`seed`) | autre tirage ; augmenter le nombre ne fait qu'ajouter des points | 1 |
| **Dispersion hors de la surface** (`jitter`) | épaisseur le long de la normale | 0 |

### Balayage lidar (`geometry.points_sweep`)

Un front de balayage révèle les points : ils apparaissent à son passage, restent un moment, puis s'effacent. Les points cachés sont retirés.

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Forme du front** (`shape`) | Plan le long d'un axe, Sphère depuis un centre, Rotation autour d'un axe | Plan |
| **Axe (plan, rotation)** (`axis`) | X, Y ou Z | Y |
| **Centre (sphère, rotation)** (`center`) | origine du front | 0, 0, 0 |
| **Vitesse (passes par seconde, 0 = position manuelle)** (`speed`) | rapidité du balayage | 0,25 |
| **Position (si vitesse nulle)** (`position`) | place du front de 0 à 1, à la main ou par un canal | 0,5 |
| **Répétition** (`loop_mode`) | Boucle ou Aller-retour | Boucle |
| **Persistance** (`persistence`) | durée pendant laquelle un point reste, en secondes | 1 |
| **Durée du fondu** (`fade`) | puis durée de l'effacement, en secondes | 1 |
| **Largeur de la tête (part du parcours)** (`head_width`) | bande colorée derrière le front | 0,03 |
| **Couleur de la tête** (`head_color`) | teinte de cette bande | turquoise clair |
| **Bruit de mesure** (`noise`) | tremblement aléatoire des points | 0 |

## Points en texture (`geometry.points_to_texture`)

Écrit les points d'une géométrie (sommets puis splats) dans deux images, un pixel par point, ligne par ligne : `output` contient les positions (alpha 1 si le pixel porte un point), `colors` les couleurs, et `channels` le nombre de points, le dépassement, la taille et la boîte englobante. C'est le moyen de lire un nuage dans un [shader ou un Compute](../shader/). Les images sont en 16 bits flottants : les positions normalisées sont plus précises que les positions brutes. Pour traiter les points un à un en aval, donnez la même résolution aux deux nœuds et désactivez **Taille automatique**.

## Recettes

Les modulations se règlent comme partout : l'icône de lien au bout de la ligne du paramètre (**Lier à un canal**), puis **Échelle**, **Décalage** et **Borner** (voir [Nœuds et liens](../noeuds-liens/)).

### Un scan en splats qui se désintègre sur la musique

1. **Import Gaussian splats** : votre fichier, **Normaliser la taille** activé, **Taille** 2.
2. **Recadrer des points** : Sphère, rayon ajusté au sujet, **Bord progressif**, pour retirer le décor.
3. **Dispersion de points** : **Distance** 1,5, **Turbulence** 0,4, **Gravité** 0,3, **Rétrécir les splats** 0,6, **Estomper** 0,7.
4. **Rendu 3D** : la dispersion sur `object1`, `distance` autour de 4, un fond sombre.
5. Un **Analyse audio** (`audio.analysis`) suivi d'un **Lissage** (`channels.smoothing`, `rise` 0,02, `fall` 0,4).
6. Liez **Quantité** (`amount`) au canal `bass` du Lissage : échelle 1, décalage 0, **Borner** entre 0 et 1. Augmentez l'échelle si le scan bouge trop peu.
7. Pour un frémissement permanent, ajoutez un **Bruit de points** avant la dispersion et liez son **Amplitude** au canal `mids`, avec une petite échelle (0,1).

Comme la dispersion ne dépend que de la quantité, le scan se reforme exactement dès que le son retombe.

### Un balayage lidar sur un scan de photogrammétrie

1. **Import OBJ** : le `texturedMesh.obj` de Meshroom.
2. **Mesh vers points** : 600 000 points, **Dispersion hors de la surface** 0,002.
3. **Balayage lidar** : Plan le long d'un axe, axe Y, **Vitesse** 0,2, **Répétition** Aller-retour, **Persistance** 1,5, **Durée du fondu** 2, **Largeur de la tête** 0,04, **Bruit de mesure** 0,003.
4. **Rendu 3D**, avec une caméra qui tourne lentement (`rotation`, en degrés par seconde).
5. Un **Bloom** (`texture.bloom`) sur la sortie fait briller la tête du balayage.

Variante : forme **Rotation autour d'un axe** pour un faisceau tournant. Avec **Vitesse** à 0, liez **Position** à un canal pour faire avancer le front au rythme de votre choix. Ajoutez une **Coloration de points** en mode Hauteur avant le balayage pour l'allure d'un relevé lidar.

### L'écran rétro

1. Partez de la sortie `output` de n'importe quelle scène, par exemple le balayage ci-dessus.
2. Reliez-la à un **Écran CRT** (`texture.crt`) : **Style** Téléviseur grand public, **Courbure** 0,25, **Intensité des lignes de balayage** 0,5, **Erreur de convergence RVB** 1,5.
3. Pour un terminal d'époque : **Style** Monochrome vert, **Halo** 0,5.
4. Placez le CRT en dernier, juste avant la **Sortie**, pour que les lignes et le masque restent nets.

Tous ses réglages sont décrits dans [Image avancée](../image-avancee/#écran-crt-texturecrt).

## Performances

- **Limitez à l'import.** **Points au maximum** et **Nombre maximal de splats** sont les réglages les plus efficaces. Commencez bas (500 000), puis montez.
- **Déformez en dernier.** **Bruit de points**, **Dispersion de points** et **Coloration de points** (hors texture) tournent sur la carte graphique : placez-les après les nœuds qui calculent sur le processeur, juste avant le rendu (voir [Sur la carte graphique ou sur le processeur](#sur-la-carte-graphique-ou-sur-le-processeur)).
- **Décimez tôt.** Le **Balayage lidar** recalcule les points sur le processeur à chaque image quand il bouge, et la carte graphique dessine d'autant plus vite qu'il y a moins de points. Placez **Recadrer des points** et **Décimer des points** juste après l'import.
- **Une scène immobile coûte moins.** Les splats ne sont triés à nouveau que lorsque la caméra, la scène, leurs déformations ou la taille de l'image changent.
- **Mémoire graphique.** Une géométrie de splats est limitée par la carte graphique, souvent autour de 4 millions. Si Projekt signale qu'il y a trop de splats pour ce GPU, baissez **Nombre maximal de splats**.
- **Allégez les splats.** Un **Degré maximal des harmoniques sphériques** à 0 ou 1 réduit fortement la mémoire d'une scène.
- **Instances.** Chaque copie de splats compte dans le tri : dix copies coûtent comme un nuage dix fois plus gros.
- **Mesh vers points.** Réglez **Nombre de points** au plus juste : la taille des points d'un **Matériau** compense souvent un nuage moins dense.

La ligne d'information du **Rendu 3D** indique le nombre de splats dessinés.

Voir aussi [3D : formes, texte et matériaux](../3d-formes-texte-materiaux/), [Image avancée](../image-avancee/) et la [Référence des nœuds](../../reference/).
