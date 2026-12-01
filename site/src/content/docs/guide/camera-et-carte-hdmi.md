---
title: Caméra et carte HDMI
description: "Afficher une webcam ou une carte d'acquisition HDMI en direct avec le nœud Caméra : choisir le périphérique et le mode, corriger les couleurs, gérer une déconnexion."
sidebar:
  order: 18
---

Le nœud **Caméra** (`texture.camera`, catégorie Texture) affiche en direct l'image d'une webcam ou d'une carte d'acquisition HDMI : un Elgato Cam Link, un boîtier HDMI vers USB, la sortie d'une console, d'un caméscope ou d'un autre ordinateur. Linux passe par V4L2, Windows par Media Foundation ; tout périphérique UVC convient.

## Réglages

| Paramètre | Rôle |
|---|---|
| `device` | Le périphérique, choisi dans une liste (« Première caméra disponible » par défaut). Un nom absent est gardé et marqué « (indisponible) » : le nœud attend son retour. |
| `format` | Le mode demandé, chaque partie facultative : `1920x1080@60 MJPEG`, `1280x720`, `@30`, `NV12`. Vide : le meilleur mode. |
| `active` | Capture en marche. Désactivée, le périphérique est libéré et la dernière image reste affichée. |
| `mirror` | Miroir horizontal, pour un retour de scène ou une webcam face à l'artiste. |
| `fit` | Remplir, Tout montrer ou Étirer dans la taille de sortie. |
| `color_matrix`, `color_range` | Matrice de couleur (BT.601 ou BT.709) et plage (limitée ou complète). En Automatique, Projekt suit le pilote, sinon BT.601 sous 720 lignes et BT.709 au-delà. |

Sans taille demandée, Projekt prend la plus grande parmi les modes d'au moins 25 images par seconde. Un format imposé que le périphérique ne propose pas est une erreur qui liste les formats disponibles.

La sortie `channels` publie `fps` (images reçues par seconde) et `connected` (1 pendant la capture, 0 sinon). Liez `connected` à l'opacité d'un **Composite** pour afficher un écran de secours quand le signal tombe.

## Quand le signal disparaît

Si la caméra est débranchée, le nœud affiche « Caméra déconnectée », garde la dernière image et le rendu continue. Il cherche le périphérique chaque seconde et reprend tout seul à son retour. Sans aucun périphérique, le texte d'information du nœud liste ceux qui sont présents.

## Exemple : une caméra qui pilote l'image

1. Ajoutez une **Caméra** et réglez `format` sur `1280x720@30` pour économiser la machine.
2. Reliez-la à un **Flux optique** : le mouvement devant l'objectif devient une carte de déplacement et des canaux.
3. Reliez la sortie `flow` du Flux optique (`encoding` « Coordonnées normalisées (uv) ») à la carte d'une **Déformation par carte** dont l'entrée est un titre : le texte ondule quand vous bougez.
4. Envoyez le tout vers [une sortie NDI, Spout ou webcam virtuelle](../partage-image/), ou [enregistrez-le](../enregistrer-exporter-video/).

Voir aussi [Image avancée](../image-avancee/).
