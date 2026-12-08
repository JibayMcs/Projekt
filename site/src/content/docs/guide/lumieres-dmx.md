---
title: Lumières DMX
description: "Piloter des projecteurs et des LED en Art-Net ou sACN avec la Sortie DMX, et recopier les couleurs de l'image sur des barres ou des matrices avec le Mapping de pixels."
sidebar:
  order: 25
  hidden: true
---

Projekt pilote des lumières par le réseau, en **Art-Net 4** ou en **sACN (E1.31)**. Deux nœuds suffisent.

| Nœud | Rôle |
|---|---|
| **Sortie DMX** (`output.dmx`) | envoie des canaux aux appareils ; une valeur de 0 à 1 devient 0 à 255 |
| **Mapping de pixels** (`channels.pixel_map`) | lit la couleur de l'image en plusieurs points |

## Exemple : une barre LED RVB qui suit l'image

1. Reliez votre image à un **Mapping de pixels**, disposition **Ligne**, `count` égal au nombre de pixels de la barre (par exemple 60).
2. Reliez-le à une **Sortie DMX**.
3. Choisissez le protocole, le premier `universe` et l'`address` de départ de l'appareil.
4. Pour des pixels RVB, réglez `last_slot` à 510 : 170 pixels par univers, aucun coupé en deux.

## La Sortie DMX

| Réglage | Effet |
|---|---|
| `active` | envoie ou non |
| `protocol` | Art-Net 4 ou sACN |
| `host` | adresse de l'appareil ; vide : diffusion à tout le réseau |
| `universe` | premier univers (Art-Net à partir de 0, sACN à partir de 1) |
| `mapping` | **Dans l'ordre de l'entrée**, ou **Par nom** (`ch1`, `ch2`... désignent la place de chaque valeur) |
| `address`, `last_slot` | premier et dernier canal DMX utilisés dans l'univers ; au-delà, on passe au suivant |
| `sixteen_bit` | deux canaux DMX par valeur, pour des mouvements plus fins |
| `rate` | nombre maximal d'envois par seconde (1 à 44) |
| `priority` | priorité sACN (0 à 200) |

Un seul nœud peut remplir jusqu'à 64 univers de suite. Évitez deux nœuds sur le même univers : réunissez plutôt les canaux avec une **Fusion de canaux** (`channels.merge`).

Rien n'est envoyé pendant un export vidéo.

:::caution
Avant de couper, mettez les valeurs à 0 si vous voulez un noir franc : en Art-Net, les appareils gardent en général la dernière valeur reçue.
:::

## Le Mapping de pixels

- **Ligne** : `count` points répartis entre `start` et `end`.
- **Grille** : `columns` x `rows` dans le rectangle `x`, `y`, `width`, `height` ; `serpentine` inverse une rangée sur deux, comme sur beaucoup de matrices.
- **Liste de positions** : `positions`, écrites `x,y; x,y` de 0 à 1, origine en haut à gauche, avec un point pour les décimales.

Il publie `r1, g1, b1, r2, g2, b2...`, jusqu'à 2048 points, avec une à deux images de retard. Chaque point lit un seul pixel : placez un **Flou** avant pour moyenner une zone, et des **Niveaux** pour corriger la courbe des LED.

## Réseau

Si l'ordinateur a plusieurs cartes réseau, la diffusion part par la carte par défaut. Indiquez plutôt dans `host` l'adresse de l'appareil, ou l'adresse de diffusion du réseau d'éclairage (par exemple `2.255.255.255` ou `192.168.1.255`).
