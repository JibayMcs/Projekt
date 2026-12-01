---
title: Premier projet en 10 minutes
description: Ouvrir un exemple, comprendre les nœuds, les liens et la sortie, puis passer en plein écran.
sidebar:
  order: 3
---

Dans cette page, vous ouvrez un petit projet, vous le modifiez, et vous l'envoyez en plein écran. Il n'y a pas besoin de musique ni d'Ableton.

## 1. Lancer Projekt

Lancez `projekt` (ou `projekt.exe`). Un projet vide affiche un accueil : des gestes de départ, et des boutons pour ouvrir un exemple.

![Accueil d'un projet vide](../../../assets/guide/etat-vide.png)

## 2. Ouvrir l'exemple « demo »

1. Sur l'accueil, cliquez sur l'exemple `demo`. Ou bien : menu **Fichier**, **Ouvrir…**, puis le dossier `examples/v3` et le fichier `demo.projekt`.
2. Quatre nœuds apparaissent, reliés de gauche à droite. Chacun montre une petite image : son résultat.

![Le projet demo : quatre nœuds reliés](../../../assets/guide/demo.png)

## 3. Comprendre ce que vous voyez

- Un **nœud** est une boîte avec un titre, des entrées à gauche et des sorties à droite. Dans `demo`, ce sont **Bruit**, **Ondes** (un shader), **Mélange** et **Sortie**.
- Un **lien** est un fil entre une sortie et une entrée. L'image circule le long des fils, de gauche à droite.
- La **sortie** est le nœud rouge, **Sortie écran** (son identifiant est `output.screen`). Tout ce qui est relié à son entrée `entree` est ce que le public voit. Un projet sans ce nœud n'affiche rien en plein écran.

Lecture de `demo` : le Bruit alimente Ondes, Mélange réunit les deux, et le résultat part vers la Sortie.

## 4. Changer quelque chose

1. Cliquez sur le nœud **Mélange**. Le panneau de droite affiche ses réglages.
2. Faites glisser le curseur **Facteur** (paramètre `facteur`, de 0 à 1). L'image passe progressivement du Bruit aux Ondes. Le nœud Sortie suit en direct.
3. Cliquez sur le nœud **Ondes** et changez **Paramètre 1** (`p1`) : les anneaux se décalent.

Si le résultat ne vous plaît pas, tapez **Ctrl+Z** pour annuler. Aucun réglage n'est définitif.

## 5. Ajouter un nœud

1. Appuyez sur **Tab** : une recherche s'ouvre sous la souris.
2. Tapez `flou`, choisissez **Flou**, validez avec Entrée.
3. Glissez sur un lien existant : le nœud s'y insère. Ou reliez-le à la main : tirez un fil depuis la sortie `sortie` de **Mélange** jusqu'à l'entrée `entree` du **Flou**, puis de la `sortie` du **Flou** jusqu'à la Sortie.
4. Réglez le **Rayon** (`rayon`) du flou.

## 6. Le plein écran

1. Menu **Sortie** : cochez la fenêtre de votre nœud Sortie écran. Une fenêtre s'ouvre.
2. Appuyez sur **F11** : la sortie passe en plein écran.
3. Avec un projecteur ou un second écran, choisissez l'écran dans le même menu **Sortie**. Le bouton « Détecter les écrans » relit la liste si vous avez branché l'écran après le lancement.

Pour revenir, appuyez de nouveau sur F11.

## 7. Enregistrer

**Ctrl+S**. Choisissez un nom, par exemple `mon-premier-projet.projekt`. Au prochain lancement, Projekt rouvre votre dernière séance.

## Et ensuite ?

- Découvrez [l'interface](../interface/) pour gagner du temps.
- Apprenez à [faire bouger un réglage](../noeuds-liens/) avec une modulation.
