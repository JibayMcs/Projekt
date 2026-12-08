---
title: Replicator
description: "Fabriquer jusqu'à 64 copies d'un composant, chacune avec son numéro, sans les dupliquer à la main."
sidebar:
  order: 30
  hidden: true
---

Le **Replicator** (`component.replicator`) fait N copies d'un composant : huit anneaux de couleurs différentes, seize vignettes, une rangée d'objets. Vous ne modifiez que le modèle, toutes les copies suivent.

## Pas à pas

1. Groupez en composant les nœuds à répéter : c'est le **modèle**.
2. Dans le modèle, ajoutez un nœud **Index de copie** (`component.replicator_index`) et liez ses canaux aux réglages qui doivent varier :
   - `index` : 0 à N-1 ;
   - `count` : N ;
   - `fraction` : de 0 pour la première copie à 1 pour la dernière, pratique pour un dégradé.
3. À côté du modèle, ajoutez un **Replicator**, choisissez le modèle et le nombre de `copies` (1 à 64).

## Les sorties

Le Replicator a les mêmes entrées que le modèle (chacune alimente toutes les copies). Pour chaque sortie du modèle, il donne :

- une sortie par copie (`output0`, `output1`... pour une sortie nommée `output`) ;
- une sortie qui les réunit : les images en grille, les géométries ensemble. Pour les canaux, elle ne reprend que la première copie.

Le fichier du projet ne contient que le modèle et le Replicator. Changer le nombre de copies s'annule, et les copies déjà là gardent leur état (vidéo, rétroaction, particules).

## Limites

- Le modèle doit être au même niveau que le Replicator. S'il disparaît, le Replicator attend son retour.
- Le nombre de copies ne se lie pas à un canal, et les presets ne l'enregistrent pas.
- Si vous renommez une sortie du modèle, refaites les liens depuis le Replicator.
- Une **Rétroaction** placée dans le modèle, qui vise un autre nœud du modèle, continue de viser le modèle et non la copie.
