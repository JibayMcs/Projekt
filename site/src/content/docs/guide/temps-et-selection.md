---
title: Temps et sélection
description: "Le Sélecteur de textures pour alterner entre plusieurs images, et le Cache temporel pour retarder ou répéter l'image."
sidebar:
  order: 14
---

## Sélecteur de textures

Le nœud **Sélecteur de textures** (`texture.switch`) montre une seule de ses huit entrées (`input_0` à `input_7`), choisie par `index` (de 0 à 7). `fade` règle la durée d'un fondu enchaîné, en secondes (0 : coupure franche).

Comme `index` est un paramètre comme les autres, il se module : un canal peut changer d'image au rythme de la musique. Voir [Logique et tempo](../logique-et-tempo/).

## Cache temporel

Le nœud **Cache temporel** (`texture.time_cache`) garde les dernières images en mémoire graphique et rend une image passée.

| Paramètre | Ce qu'il fait |
|---|---|
| `frames` | combien d'images garder (2 à 128) |
| `cache_scale` | la taille des images gardées (0.5 : moitié, plus léger) |
| `delay` | le retard, en images |
| `interpolate` | adoucit le passage entre deux images gardées |
| `freeze` | fige le cache : plus de nouvelle image gardée |

L'entrée optionnelle `delay_map` accepte une image : plus un point est clair, plus son retard est grand. C'est le **slit-scan** : une partie de l'image est en retard sur l'autre.

Plus `frames` et `cache_scale` sont grands, plus le cache pèse sur la mémoire graphique. En 4K, gardez-les modestes.

## Exemple : un écho à choisir

1. Prenez une source (une **Vidéo**, ou un **Bruit**).
2. Reliez-la à un **Cache temporel** (`frames` 48, `delay` 10) : vous obtenez la même image avec 10 images de retard.
3. Reliez la source à `input_0` d'un **Sélecteur de textures** et le Cache à `input_1`.
4. Changez `index` à la main, ou modulez-le avec un canal : l'image alterne entre direct et écho. Avec `fade` à 0.3, le passage est un fondu.
