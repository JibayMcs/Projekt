---
title: Image avancée
description: "Tuiles, déformation par carte, mélange de canaux, calcul sur les pixels, flou piloté, convolution, flux optique et écran CRT."
sidebar:
  order: 15
---

Ces nœuds de la catégorie **Texture** complètent les effets de base. Les quatre premiers transforment l'image pixel par pixel, les deux suivants la floutent ou la filtrent, le **Flux optique** mesure le mouvement d'une vidéo et l'**Écran CRT** donne à l'image l'allure d'un tube cathodique.

## Tuiles (`texture.tile`)

Répète l'image en grille. `columns` et `rows` donnent le nombre de copies (1 à 16), `row_offset` décale une rangée sur deux (motif en briques), `rotation` tourne chaque copie, et `mirror` à « Alterné » retourne une copie sur deux pour obtenir des raccords sans couture.

## Déformation par carte (`texture.remap`)

Déplace chaque pixel de l'image `input` vers les coordonnées lues dans la carte `map` (rouge = u, vert = v, en 0 à 1) ; `strength` mélange le résultat avec l'original. La carte peut venir d'un dégradé animé, d'un bruit ou de la sortie `flow` d'un **Flux optique** réglée en « Coordonnées normalisées (uv) ».

## Mélange de canaux (`texture.channel_mix`)

Recombine les canaux rouge, vert, bleu et alpha par une matrice 4 x 4 (`rr`, `rg`, ... `aa`) plus un décalage par canal (`offset_r`...). Le paramètre `preset` donne les réglages courants : niveaux de gris, inversion, échanges rouge et vert, rouge et bleu, vert et bleu, rotation des canaux.

## Mathématiques (`texture.math`)

Applique une opération à chaque pixel de `a` : Ajouter, Multiplier, Puissance, Valeur absolue, Borner, Gamma, Partie fractionnaire, Marche, Lissage. Quand l'entrée `b` est reliée, elle remplace la constante `value` ; `low` et `high` servent à Borner, Marche et Lissage.

## Flou par luminance (`texture.luma_blur`)

Floute chaque pixel d'autant plus que la carte `map` est claire, jusqu'à `max_radius` pixels. C'est un flou de profondeur de champ : reliez-y la sortie `depth` d'une scène 3D, ou n'importe quelle texture en niveaux de gris.

## Convolution (`texture.convolve`)

Passe un noyau 3 x 3 ou 5 x 5 (`size`) sur l'image. Les `preset` Relief, Netteté, Contours et Flou remplissent la grille ; « Personnalisé » laisse écrire les 25 coefficients `k00` à `k44`. `bias` éclaircit ou assombrit le résultat et `strength` le mélange avec l'image d'origine.

## Flux optique (`texture.optical_flow`)

Estime, pour chaque pixel, le déplacement entre deux images successives d'une vidéo ou d'une caméra. Trois sorties :

| Sortie | Contenu |
|---|---|
| `flow` | la carte de déplacement, au format choisi par `encoding` (carte RG centrée sur 0,5, entrée de mouvement du **Datamosh**, ou coordonnées uv) |
| `preview` | une image lisible : la direction est une teinte, la vitesse une luminosité (réglée par `preview_range`) |
| `channels` | le mouvement moyen de l'image, utilisable comme n'importe quels canaux |

`working_resolution` choisit la moitié ou le quart de la taille de l'image (le quart est bien plus rapide), `levels` et `iterations` règlent la précision sur les grands mouvements, `threshold` ignore le bruit et `smoothing` stabilise le résultat dans le temps.

## Écran CRT (`texture.crt`)

Imite un téléviseur ou un moniteur cathodique en une passe : tube bombé, signal un peu flou, halo, lignes de balayage, masque de phosphore et défauts du signal. Une entrée `input`, une sortie `output`. Les tailles en pixels sont des pixels de l'image de sortie.

Le **Style** (`style`) fixe la teinte, la saturation et le masque de phosphore :

| Style | Rendu |
|---|---|
| Téléviseur grand public (par défaut) | couleurs un peu chaudes, masque à fente |
| Moniteur PVM | couleurs neutres, grille d'ouverture |
| Borne d'arcade | couleurs saturées, masque à trous |
| Monochrome vert | image en niveaux de vert, sans masque |
| Monochrome ambre | image en niveaux d'ambre, sans masque |

| Paramètre | Rôle | Par défaut |
|---|---|---|
| **Courbure (0 à 1)** (`curvature`) | bombé du tube | 0,25 |
| **Rayon des coins** (`corner_radius`) | coins arrondis et noirs, 0 à 0,5 | 0,06 |
| **Intensité des lignes de balayage** (`scanlines`) | contraste des lignes | 0,4 |
| **Nombre de lignes** (`lines`) | 60 à 2160, au plus la moitié de la hauteur de l'image | 240 |
| **Lignes selon la résolution** (`follow_resolution`) | une ligne pour deux pixels, sans tenir compte de **Nombre de lignes** | désactivé |
| **Masque de phosphore** (`mask`) | Selon le style, Aucun, Grille d'ouverture, Masque à trous, Fente | Selon le style |
| **Intensité du masque** (`mask_strength`) | visibilité du masque | 0,35 |
| **Taille du masque** (`mask_size`) | 3 à 24 pixels | 3 |
| **Halo** (`glow`) | les zones claires débordent | 0,25 |
| **Flou horizontal (bande passante)** (`softness`) | 0 à 8 pixels | 1 |
| **Erreur de convergence RVB** (`convergence`) | décale le rouge et le bleu, -10 à 10 pixels | 1 |
| **Vignettage** (`vignette`) | assombrit les bords | 0,35 |
| **Bruit (grain)** (`noise`) | grain animé | 0,05 |
| **Scintillement** (`flicker`) | variations de luminosité | 0,1 |
| **Intensité de la barre de ronflement** (`hum_strength`) | bande sombre qui défile | 0,12 |
| **Vitesse de la barre (écrans par seconde)** (`hum_speed`) | -2 à 2 ; le signe donne le sens | 0,15 |
| **Entrelacement** (`interlace`) | les lignes alternent d'une trame à l'autre | désactivé |
| **Compensation de luminosité** (`brightness`) | rattrape la lumière perdue par les lignes et le masque | 1,35 |
| **Compensation de contraste** (`contrast`) | ajuste le contraste | 1,05 |

Les lignes et le masque se jugent à la taille réelle : dans une petite vignette, ils peuvent former des moirures. Placez le CRT à la fin de la chaîne, avant la **Sortie**. Pour une image fixe, mettez `noise`, `flicker` et `hum_strength` à 0 et laissez `interlace` désactivé. Une recette complète est dans [Nuages de points et Gaussian splats](../nuages-de-points-et-splats/).

## Grille d'images (`texture.layout`)

Range jusqu'à 16 images côte à côte ; une nouvelle entrée apparaît à mesure que vous reliez. `columns` fixe le nombre de colonnes (0 : grille proche du carré), `margin` et `gap` les espaces en pixels, `background` le fond, et `fit` remplit la case en recadrant, montre toute l'image ou l'étire.

## Distorsion de lentille (`texture.lens_distort`)

Redresse l'image d'un objectif grand angle (`mode` **Corriger**) ou la déforme à l'inverse, par exemple pour un vidéoprojecteur (**Distordre**). `k1`, `k2`, `k3` règlent la courbure en barillet ou en coussinet, `p1` et `p2` le décentrage, `center` et `focal` le centre et la focale de l'objectif, `zoom` recadre le résultat. Ce sont les coefficients que donnent les outils de calibration de caméra courants.

## Suivi de blobs (`channels.blob_track`)

Repère les zones claires d'une image (des mains éclairées, une lampe, des silhouettes) et les suit. Il se trouve dans la catégorie **Canaux** : son entrée est une image, sa sortie des canaux.

- `threshold` : luminosité à partir de laquelle un pixel compte ; `min_size` et `max_size` écartent les taches trop petites ou trop grandes.
- `max_blobs` : jusqu'à 32 zones suivies.
- `max_distance` et `persistence` : à quelle distance et pendant combien de temps une zone est reconnue comme la même.
- Canaux : `count`, puis pour chaque zone `blob1_active`, `blob1_id`, `blob1_x`, `blob1_y`, `blob1_size`.

La sortie `debug` montre ce que voit le nœud : réglez le seuil en la regardant. Les valeurs arrivent avec une ou deux images de retard.

## Calques Photoshop (`texture.image_layers`)

Lit un fichier `.psd` et sort l'image fusionnée, un calque ou un groupe. Dans **Calque**, laissez vide pour l'image fusionnée, ou écrivez `Groupe/Calque` (ou un nom seul). La liste des calques s'affiche sur le nœud. **Recadrer sur le contenu** ne garde que les pixels non transparents du calque. Le fichier est rechargé dès que vous l'enregistrez dans Photoshop ou un autre logiciel.

Exemple : deux nœuds sur le même fichier, l'un avec `Fond`, l'autre avec `Personnage`, réunis par un **Composite** : vous animez le personnage sans toucher au fond.

- Pris en charge : RVB et niveaux de gris en 8 ou 16 bits, groupes, masques, masques d'écrêtage et les modes de fusion courants.
- Refusés avec un message : PSB, CMJN, Lab, couleurs indexées, 32 bits, plus de 8192 x 8192 pixels, ou un document qui demanderait plus de 3 Go de mémoire.
- Effets de calque, calques de réglage et masques vectoriels sont ignorés ; les autres modes de fusion (teinte, couleur, lumière vive...) sont fusionnés en mode normal. Pour l'image fusionnée, enregistrez avec « Maximiser la compatibilité ».
- Un calque choisi s'affiche même s'il est masqué dans le document.

## Anticrénelage (`texture.antialias`)

Adoucit les bords en escalier en une passe (FXAA). Les zones unies et la transparence ne changent pas. Placez-le après un Rendu 3D ou des formes fines.

## Exemple : une vidéo qui se déforme par son propre mouvement

1. Ajoutez un **Vidéo** (`texture.video`) et choisissez un fichier.
2. Reliez-le à un **Flux optique** ; reliez sa sortie `preview` à une **Tuiles** réglées sur 3 colonnes, 2 rangées, `mirror` « Alterné ».
3. Reliez les Tuiles à l'entrée `top` d'un **Composite** (mode Addition, `opacity` 0,4) posé sur votre scène : la vidéo dessine des motifs colorés qui suivent le mouvement.
4. Pour déformer plutôt que superposer : reliez la vidéo à l'entrée `input` d'un **Déformation par carte** et la sortie `flow` du Flux optique (`encoding` « Coordonnées normalisées (uv) ») à son entrée `map`, avec `strength` autour de 0,3.
5. Terminez par une **Convolution** en Netteté (`strength` 0,6) pour redonner du contour.

Ce montage se pose aussi bien sur une scène 3D, comme celle de [3D : formes, texte et matériaux](../3d-formes-texte-materiaux/).

Voir aussi [Vidéo, 3D et datamosh](../video-3d-datamosh/) pour le nœud Vidéo, et la [Référence des nœuds](../../reference/) pour tous les paramètres.
