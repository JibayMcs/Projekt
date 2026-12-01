---
title: Projection
description: "Déformer l'image sur un quadrilatère avec le nœud Coin 4 points, pour caler une projection sur une surface."
sidebar:
  order: 15
---

Le nœud **Coin 4 points** (`texture.corner_pin`) déforme l'image sur un quadrilatère libre, en perspective. C'est l'outil du vidéo-mapping : caler l'image sur un mur, un écran de travers, une boîte.

## Les quatre coins

Chaque coin se règle par une position `(x, y)` en proportion de l'image : `top_left`, `top_right`, `bottom_right` et `bottom_left`. Par défaut, ils sont aux quatre coins de l'image (0,0), (1,0), (1,1) et (0,1) : rien ne change. Les valeurs peuvent sortir de l'intervalle 0 à 1 (de -2 à 3) pour dépasser du cadre.

| Paramètre | Ce qu'il fait |
|---|---|
| `quality` | Rapide (1 point), Moyenne (4 points) ou Haute (16 points) : le nombre d'échantillons par pixel, pour lisser les bords |
| `mask` | rend transparent ce qui est hors du quadrilatère |

## Exemple : caler une image sur une surface de travers

1. Reliez votre source (une **Vidéo** ou un **Texte**) à un **Coin 4 points**.
2. Reliez-le à la **Sortie écran**, en plein écran sur le projecteur.
3. Réglez les quatre coins un par un jusqu'à ce que l'image épouse la surface. Par exemple, pour un trapèze : `top_left` (0.15, 0.1), `top_right` (0.85, 0.0), `bottom_right` (1.0, 1.0), `bottom_left` (0.0, 0.9).
4. Enregistrez : le réglage fait partie du projet.

Les coins se modulent aussi : un canal peut faire danser l'image sur son quadrilatère.
