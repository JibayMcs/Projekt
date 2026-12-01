---
title: Logique et tempo
description: "Les nœuds Enveloppe, Compteur, Logique, Tempo et Texture vers canaux pour fabriquer des signaux de contrôle."
sidebar:
  order: 16
---

Ces nœuds transforment des canaux en d'autres canaux : on les place entre la source (musique, MIDI, image) et le paramètre à animer.

## Enveloppe

L'**Enveloppe** (`channels.envelope`) est un ADSR déclenché quand le canal `channel` dépasse `threshold`. Elle monte en `attack` secondes, redescend en `decay` jusqu'au palier `sustain` (tenu tant que le canal reste au-dessus du seuil), puis s'éteint en `release`. Canaux : `envelope`, `slope` (sa pente) et `integral` (son cumul, borné par `bound`).

## Compteur

Le **Compteur** (`channels.counter`) compte les fronts montants de `channel` (chaque franchissement de `threshold`). `modulo` fait revenir le compte à 0 (0 : pas de limite). L'entrée optionnelle `reset` ou le bouton `reset_button` remet à zéro. Canaux : `count` et `count_mod`.

## Logique

La **Logique** (`channels.logic`) combine deux canaux (`a` et `b`) : Et, Ou, Ou exclusif, Non, Supérieur, Inférieur, Égal, Entre. Avec `hold`, le résultat est maintenu. Canaux : `result` et `held`.

## Tempo

Le **Tempo** (`channels.beat`) donne un tempo sans Ableton, à partir de frappes : le bouton `tap` (source Bouton), ou les attaques d'un canal (source Canal, avec `channel` et `threshold`). Sans frappe, il suit `bpm`. Canaux : `bpm`, `beat`, `bar`, `pulse` (1 sur le temps, qui décroît sur `release`) et `phase` (position dans le temps, de 0 à 1). `numerator` et `denominator` règlent la mesure.

## Texture vers canaux

**Texture vers canaux** (`texture.to_channels`) fait l'inverse : il lit une zone de l'image (`x`, `y`, `width`, `height`) et publie des canaux : couleur moyenne, luminance et position du point le plus lumineux. `smoothing` adoucit les valeurs. L'image pilote alors d'autres paramètres.

## Exemple : changer d'image tous les trois temps

1. Ajoutez un **Tempo** (`bpm` 120). Pour imposer le rythme, tapez sur `tap`, ou passez en source Canal.
2. Reliez sa sortie à un **Compteur** : `channel` = `pulse`, `modulo` = 3. Le canal `count_mod` boucle 0, 1, 2.
3. Liez le paramètre `index` d'un **Sélecteur de textures** au canal `count_mod` du Compteur.
4. Reliez trois images aux entrées `input_0`, `input_1` et `input_2` du Sélecteur.

L'image change à chaque temps, en cycle de trois. Le projet `p1-showcase.projekt` fait exactement cela.
