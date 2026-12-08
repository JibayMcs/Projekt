---
title: Capture d'écran
description: "Utiliser en direct l'image d'un écran ou d'une fenêtre, par exemple un navigateur ou un autre logiciel, avec le nœud Capture d'écran."
sidebar:
  order: 28
  hidden: true
---

Le nœud **Capture d'écran** (`texture.screen_capture`) donne en direct l'image d'un écran ou d'une fenêtre : un navigateur, un logiciel de dessin, un autre programme visuel.

## Choisir la source

Écrivez dans `source` :

| Valeur | Ce qui est capturé |
|---|---|
| vide | l'écran principal |
| `screen: 2` | le deuxième écran |
| `screen: DP-1` | l'écran de ce nom |
| `window: firefox` | la fenêtre dont le titre contient « firefox » |

L'information du nœud liste les sources disponibles.

## Réglages

| Réglage | Effet |
|---|---|
| `active` | arrête la capture et garde la dernière image |
| `cursor` | affiche le curseur de la souris |
| `max_fps` | cadence maximale (30 par défaut) |
| `region_x`, `region_y`, `region_width`, `region_height` | ne garde qu'une partie, en pixels ; 0 pour aller jusqu'au bord |
| `fit` | remplir, tout montrer ou étirer dans la résolution du nœud |

La sortie `channels` donne `fps` et `connected`.

Si la fenêtre est fermée ou réduite, le nœud le signale, garde la dernière image et reprend seul quand elle revient.

## Selon le système

- **Linux avec une session X11** : écrans et fenêtres. Une fenêtre recouverte reste capturée avec les bureaux courants.
- **Linux avec Wayland** : seules les applications qui passent par XWayland peuvent être capturées ; les autres restent noires ou absentes. Pour tout capturer, ouvrez une session X11 (« GNOME sur Xorg », « Plasma (X11) »).
- **Windows** : écrans et fenêtres. Les vidéos protégées apparaissent en noir. La version Windows n'a pas encore été essayée sur une vraie machine.
