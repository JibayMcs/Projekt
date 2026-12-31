---
title: Calage 3D d'un projecteur
description: "Retrouver la position et l'optique d'un projecteur à partir de points d'un modèle 3D du bâtiment, placés à la souris ou cliqués sur la photo."
sidebar:
  order: 17
  hidden: true
---

Si vous avez un **modèle 3D** du bâtiment ou de l'objet, Projekt retrouve où se trouve le projecteur et comment est réglée son optique : le **Rendu 3D** du modèle tombe alors sur la façade. Le nœud **Projecteur calé** (`channels.projector_align`) se relie à l'entrée `camera` d'un Rendu 3D.

:::caution[Pas essayé sur un vrai projecteur]
Le calcul a été vérifié en simulation (bâtiment, projecteur et caméra de poses connues). Il n'a pas encore été essayé avec un vrai projecteur sur une vraie façade.
:::

## Le déroulé

1. Placez le modèle avec ses nœuds **Transformation** dans un **Rendu 3D**, relié à la **Sortie écran** du projecteur en plein écran.
2. Sur le Rendu 3D, **Caler sur la façade...** : le nœud Projecteur calé est créé et relié à `camera`.
3. Dans la fenêtre du modèle, cliquez un **sommet** facile à reconnaître sur la vraie façade (coin de fenêtre).
4. Sur la sortie, en mode mapping (**M** dans la fenêtre de sortie, ou **Caler à la souris** sur le nœud), cliquez le même endroit de la vraie façade. Flèches : 1 px, **Maj** : 0,1 px ; **F** superpose le fil de fer du modèle.
5. Recommencez jusqu'à obtenir un résultat, et regardez l'erreur moyenne. Un point signalé **suspect** contredit les autres : mauvais sommet ou croix mal placée.

![La fenêtre du modèle avec les points choisis et la photo de la façade](../../../assets/guide/calage-3d.png)

## Combien de points

| À trouver | Points distincts au moins |
|---|---|
| Position et focale (décalage d'optique connu) | 4 |
| Position et décalage d'optique (focale connue) | 5 |
| Tout | 6, dont au moins un hors du plan des autres |

Quelques points de plus donnent un contrôle : sans eux, un point faux ne peut pas être repéré.

## Façade plate

Une façade plate ne permet pas de trouver à la fois la focale et le décalage d'optique : cochez **Champ de vision connu** (relevé sur la fiche du projecteur) ou **Décalage d'optique connu**. Projekt refuse plutôt que de deviner, et dit pourquoi : points alignés, façade vue de face avec focale libre, deux projecteurs possibles, etc. Avec des points tous dans un plan, une image en miroir est indiscernable d'une rétroprojection : vérifiez la position affichée sur le nœud.

Une erreur moyenne au-delà de **Erreur moyenne admise** (5 px par défaut) est montrée mais le calage est déclaré non valide.

## Repères sur la photo

Si le projet contient une [mesure par caméra](../calibrage-camera/) de cette sortie, **Placer sur la photo** évite d'aller cliquer sur la façade : choisissez un sommet sur le modèle, puis cliquez le même endroit sur la photo. La mesure donne le pixel du projecteur. Les deux méthodes se mélangent et se corrigent.

Un endroit non éclairé, saturé, contradictoire ou hors de l'image est **refusé**, avec la raison. Sur le bord d'un relief, la mesure écarte une bande de quelques pixels : préférez des sommets à plat, ou placez ce point à la souris. Projekt ne détecte pas qu'un projecteur ou une caméra a bougé depuis la mesure : la date est affichée, refaites la mesure au besoin.
