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
| `portal`, `portal: 2` | Linux : ce que vous choisissez dans la fenêtre de partage du système |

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

- **Linux en session X11** : écrans et fenêtres. Une fenêtre recouverte reste capturée avec les bureaux courants.
- **Linux en Wayland** : seul le système donne accès à l'écran. Une source vide, `portal` ou un écran ouvre la fenêtre de partage du bureau ; `window:` ne vise que les logiciels passés par XWayland.
- **Windows** : écrans et fenêtres. Les vidéos protégées apparaissent en noir. La version Windows n'a pas encore été essayée sur une vraie machine.

### La fenêtre de partage (Wayland)

Elle s'ouvre **une fois** à l'activation du nœud. Le choix est retenu sur votre machine (jamais dans le projet) et redonné au lancement suivant quand le bureau le permet. Un refus ou un partage arrêté depuis le bureau est définitif : désactivez puis réactivez `active`, ou changez la source, pour que la question soit reposée. Il faut `xdg-desktop-portal` avec le module de votre bureau, et PipeWire ; sans eux le nœud affiche une erreur et le reste de Projekt fonctionne. Sur un écran immobile, le canal `fps` tombe à 0 : c'est normal.

:::caution[Ce qui n'a pas été essayé]
La capture par la fenêtre de partage a été vérifiée avec un faux portail sur une session X11, **jamais sur une vraie session Wayland**. N'ont pas été essayés : la vraie fenêtre de partage (GNOME, KDE Plasma, Sway, Hyprland), la reprise du choix après redémarrage, le refus et l'arrêt du partage, le curseur, une fenêtre redimensionnée, un écran tourné, la cadence en 4K, une machine sans PipeWire et les paquets Flatpak ou Snap. Essayez avant un spectacle ; une session X11 reste la voie éprouvée. Non pris en charge : DMA-BUF, HDR, rotation d'écran.
:::
