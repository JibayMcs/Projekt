---
title: Caméra de profondeur
description: "Utiliser une profondeur simulée ou enregistrée comme texture et nuage de points. Aucun capteur réel n'est pris en charge."
sidebar:
  order: 33
  hidden: true
---

:::caution[Aucun capteur réel]
Projekt ne prend en charge **aucune caméra de profondeur** (Kinect, RealSense, iPhone ou autre) et ne contient aucun pilote. Le nœud lit une scène **simulée** ou un **enregistrement** au format `.pjdepth`. Il sert à préparer un montage, pas à filmer des personnes en direct.
:::

## Caméra de profondeur (`texture.depth_camera`)

**Source** : *Simulée* (une scène de synthèse qui suit la timeline) ou *Enregistrement* (un fichier `.pjdepth`, rejoué en boucle).

| Sortie | Contenu |
|---|---|
| `output` | la profondeur en niveaux de gris : `near` noir, `far` blanc |
| `color` | l'image couleur alignée sur la profondeur |
| `channels` | état, images par seconde et optique de la caméra |

Réglages : **Proche**, **Loin**, **Inverser**, **Boucher les trous**, **Miroir horizontal**, **Ajustement**.

## En faire quelque chose

- **Points de profondeur** (`geometry.depth_points`) : reliez `output` à `depth`, `color` à `color` et `channels` à `optics` : vous obtenez un nuage de points en 3D, à envoyer au **Rendu 3D** ou aux nœuds de [points](../nuages-de-points-et-splats/). Le nuage a une ou deux images de retard.
- **Occlusion ambiante** : reliez `output` à `depth` et reportez `near`, `far` et le champ vertical affiché sur le nœud.
- **Relief 3D** : reliez `output` à `depth` et `color` à `color`, puis cochez **Inverser** pour que le proche ressorte.
