---
title: Exemple fourni
description: Le projet d'exemple livré avec Projekt et ce qu'il montre.
sidebar:
  order: 9
---

Projekt est livré avec un projet d'exemple, `demo.projekt`, dans le dossier `examples/v3`. Ouvrez-le depuis l'accueil, ou par **Fichier**, **Ouvrir…**. Modifiez-le sans crainte, et utilisez « Enregistrer sous » pour garder vos versions à part.

## Le projet `demo.projekt`

C'est le plus simple possible, et le bon point de départ ([Premier projet](../premier-projet/)) :

| Nœud | Rôle |
|---|---|
| **Bruit** | Une texture de bruit animé. |
| **Ondes** | Un **Shader** WGSL qui dessine des ondes circulaires à partir du centre, teintées par le bruit. |
| **Mélange** | Mêle les deux images. |
| **Sortie** | Envoie le résultat vers l'écran ou le projecteur. |

Le code du shader « Ondes » est court : ouvrez-le avec le bouton de code du nœud pour le lire et le modifier (voir [Écrire un shader](../shader/)).

Pour obtenir l'image sans ouvrir de fenêtre :

```
projekt --snapshot examples/v3/demo.projekt demo.png
```

## Aller plus loin

Les autres pages du guide montrent pas à pas comment construire vos propres projets : vidéo, 3D, son, Ableton Live, rétroaction, texte et formes. Chaque montage décrit s'y reconstruit en quelques nœuds à partir d'un projet vide ou de `demo.projekt`.

## Comment s'en servir

1. Ouvrez l'exemple et **cliquez sur chaque nœud** : le panneau de droite dit ce qu'il règle.
2. Déliez un nœud (clic droit, « Délier les entrées ») puis Ctrl+Z : l'image change, vous voyez ce qu'il apportait.
3. Copiez des nœuds dans un projet à vous : sélectionnez-les, **Ctrl+C**, puis **Ctrl+V** dans l'autre projet.
