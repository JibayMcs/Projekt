---
title: Texte et formes
description: "Afficher un titre avec le nœud Texte et dessiner des formes géométriques avec le nœud Forme."
sidebar:
  order: 13
---

Deux nœuds sans entrée qui produisent une image : un titre et une forme. Ils servent de matière première, à habiller ensuite avec un **Bloom**, un **Miroir** ou un **Composite**.

## Texte

Le nœud **Texte** (`texture.text`) affiche un texte, sur plusieurs lignes si besoin.

| Paramètre | Ce qu'il fait |
|---|---|
| `text` | le texte à afficher |
| `font` | le nom d'une police installée (vide : la police par défaut) |
| `size` | la hauteur, en proportion de l'image |
| `line_spacing`, `align` | l'interligne et l'alignement (Gauche, Centré, Droite) |
| `position` | l'emplacement du texte, de 0 à 1 |
| `color` | la couleur |
| `outline_width`, `outline_color` | le contour |
| `shadow_offset`, `shadow_color` | l'ombre portée (invisible tant que sa couleur est transparente) |

Pour choisir une police sur votre disque, cliquez sur **Parcourir…** à côté de `font` : le chemin est gardé relatif quand la police est dans le dossier du projet. Le bouton **Police intégrée** revient à la police par défaut. Vous pouvez aussi glisser un fichier de police sur un nœud Texte.

Le fond est transparent : posez le texte sur une autre image avec un **Composite**.

## Forme

Le nœud **Forme** (`texture.shape`) dessine un Cercle, un Rectangle, un Polygone régulier, une Étoile ou un Anneau (`shape`).

- `size` et `position` placent la forme, `rotation` la fait tourner.
- Selon la forme : `corner_radius` (rectangle arrondi), `sides` (nombre de côtés), `sharpness` (pointes de l'étoile), `ring_width` (épaisseur de l'anneau).
- `fill` et `fill_color` pour le remplissage, `outline_width` et `outline_color` pour le contour, `softness` pour adoucir les bords.

## Exemple : un titre sur une forme qui pulse

1. Ajoutez un **Dégradé** sombre, puis un **Texte** « MON SET » (`size` 0.18, `color` jaune, `outline_width` 0.01).
2. Reliez le Dégradé à l'entrée `bottom` d'un **Composite** et le Texte à `top`.
3. Ajoutez une **Forme** en Anneau et reliez-la à un deuxième **Composite**, au-dessus du premier.
4. Liez le `size` de la Forme au canal `bass` d'une **Analyse audio** : l'anneau gonfle à chaque basse.
5. Reliez le résultat à la **Sortie écran**.
