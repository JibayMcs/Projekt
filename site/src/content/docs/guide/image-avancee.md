---
title: Image avancée
description: "Tuiles, déformation par carte, mélange de canaux, calcul sur les pixels, flou piloté, convolution et flux optique : les nœuds d'image de la version 0.5."
sidebar:
  order: 15
---

Ces sept nœuds de la catégorie **Texture** complètent les effets de base. Les quatre premiers transforment l'image pixel par pixel, les deux suivants la floutent ou la filtrent, le dernier mesure le mouvement d'une vidéo.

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

## Exemple : une vidéo qui se déforme par son propre mouvement

1. Ajoutez un **Vidéo** (`texture.video`) et choisissez un fichier.
2. Reliez-le à un **Flux optique** ; reliez sa sortie `preview` à une **Tuiles** réglées sur 3 colonnes, 2 rangées, `mirror` « Alterné ».
3. Reliez les Tuiles à l'entrée `top` d'un **Composite** (mode Addition, `opacity` 0,4) posé sur votre scène : la vidéo dessine des motifs colorés qui suivent le mouvement.
4. Pour déformer plutôt que superposer : reliez la vidéo à l'entrée `input` d'un **Déformation par carte** et la sortie `flow` du Flux optique (`encoding` « Coordonnées normalisées (uv) ») à son entrée `map`, avec `strength` autour de 0,3.
5. Terminez par une **Convolution** en Netteté (`strength` 0,6) pour redonner du contour.

Le projet `examples/v3/p2-showcase.projekt` assemble ce montage avec une scène 3D (voir [Exemples](../exemples/)).

Voir aussi [Vidéo, 3D et datamosh](../video-3d-datamosh/) pour le nœud Vidéo, et la [Référence des nœuds](../../reference/) pour tous les paramètres.
