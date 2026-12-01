---
title: Lumière et halo
description: "Les nœuds Bloom, Teinte / Saturation et Miroir : faire rayonner l'image, changer ses couleurs, la symétriser."
sidebar:
  order: 12
---

Trois nœuds d'image pour donner du relief à n'importe quelle source. Ils prennent une image en entrée (`input`) et en rendent une (`output`).

## Bloom

Le nœud **Bloom** (`texture.bloom`) fait rayonner les zones lumineuses, comme un halo autour d'un néon.

| Paramètre | Ce qu'il fait |
|---|---|
| `threshold` | la luminosité à partir de laquelle une zone rayonne |
| `knee` | la douceur de ce seuil (0 : net, 1 : très progressif) |
| `intensity` | la force du halo |
| `radius` | la largeur du halo |
| `levels` | le nombre d'échelles de flou (5 à 7) : plus il y en a, plus le halo est large et doux |
| `hue`, `saturation` | teinte et saturation du halo seul |

## Teinte / Saturation

Le nœud **Teinte / Saturation** (`texture.hsv`) décale la teinte (`hue`, de -1 à 1, un tour complet), règle la saturation (`saturation`) et la luminosité (`value`). Avec `colorize`, toute l'image prend la teinte choisie.

## Miroir

Le nœud **Miroir** (`texture.mirror`) a quatre modes (`mode`) : Horizontal, Vertical, Les deux, et Kaléidoscope. En Kaléidoscope, `segments` règle le nombre de parts, `angle` fait tourner le motif et `center` déplace son centre.

## Exemple : une étoile néon en kaléidoscope

1. Ajoutez une **Forme** (`texture.shape`) en Étoile, avec un contour blanc (`outline_width`), sur un **Dégradé** sombre via un nœud **Composite**.
2. Reliez le résultat à un **Bloom** : `threshold` 0.6, `intensity` 1.5. Le contour blanc se met à rayonner.
3. Reliez le Bloom à un **Miroir** en Kaléidoscope (`segments` 6).
4. Ajoutez une **Teinte / Saturation** à la suite, et reliez son `hue` à un LFO ou à un canal de musique : les couleurs tournent au rythme du morceau.
5. Reliez le tout à la **Sortie écran**.

Le projet `p1-showcase.projekt` contient une version de ce montage (voir [Exemples fournis](../exemples/)).
