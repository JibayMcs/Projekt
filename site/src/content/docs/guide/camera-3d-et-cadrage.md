---
title: "Caméra 3D et cadrage"
description: "Placer la caméra d'une scène 3D en volant ou en tournant autour, enregistrer des points de vue, animer la caméra par images clés et régler le roulis."
sidebar:
  order: 31
---

La **Caméra 3D** (nœud `channels.camera3d`) décrit où se trouve la caméra d'une scène : son azimut, son élévation, sa distance, son champ de vision, le point visé et le roulis. Ce sont des canaux : on peut les moduler comme n'importe quel réglage. La fenêtre **Cadrage** sert à placer la caméra en se déplaçant dans la scène, plutôt qu'en tapant des valeurs.

Cette page complète [3D : formes, texte et matériaux](../3d-formes-texte-materiaux/) et [Ombres, environnement et projections 3D](../ombres-environnement-projections-3d/).

## Ouvrir la fenêtre Cadrage

Cliquez sur un nœud **Rendu 3D**, **Relief 3D**, **Lidar** ou **Caméra 3D** : son panneau de réglages affiche le bouton **Cadrage** (icône de caméra). La fenêtre s'ouvre à côté de l'éditeur. Son bouton **Agrandir la fenêtre** la remplit.

Ce que la fenêtre écrit dépend du nœud ouvert :

- **Une Caméra 3D reliée à l'entrée `camera` d'un Rendu 3D** : c'est elle qui reçoit les valeurs. La ligne **Écrit dans** l'indique.
- **Un Rendu 3D sans Caméra 3D** : ses propres réglages de caméra sont écrits.
- **Un paramètre relié à un canal** : il n'est pas modifié par la navigation. Un avertissement liste ces paramètres.

Un geste complet, du clic jusqu'au relâchement (ou une rafale de crans de molette), s'annule d'un seul **Ctrl+Z**, souris hors de la vue : souris sur la vue, les raccourcis Ctrl de Projekt sont coupés, car Ctrl ralentit le vol.

## Guizmo

En haut à droite de la vue, le guizmo se manipule entièrement à la souris, sans raccourci :

| Élément | Effet |
|---|---|
| Boule des axes, glissée | Tourner autour de la cible |
| Clic sur un axe (X, Y, Z ou leur opposé) | Regarder le long de cet axe : vue de face, de côté ou de dessus |
| Œil, glissé | Regarder autour de la caméra sans la déplacer : pan à gauche et à droite, tilt en haut et en bas |
| Main, glissée | Déplacer la caméra et sa cible dans le plan de l'écran |
| Loupe, glissée vers le haut ou le bas | Se rapprocher ou s'éloigner de la cible |
| Flèche circulaire, glissée à gauche ou à droite | Incliner l'horizon (roulis) |

Chaque glisser s'annule d'un seul **Ctrl+Z**. Le guizmo se cache pendant le vol.

## Mode vol

Le vol fonctionne comme dans Blender ou Unreal.

| Action | Effet |
|---|---|
| Clic gauche dans la vue | Entrer en vol : le curseur est capturé et caché, la souris dirige le regard |
| **Échap** ou clic droit pendant le vol | Sortir du vol |
| Clic gauche maintenu | Voler seulement tant que le bouton est tenu |
| **Z Q S D** (AZERTY) ou **W A S D** (QWERTY) | Avancer, aller à gauche, reculer, aller à droite |
| Espace | Monter |
| Maj | Descendre |
| **A / E** (AZERTY) ou **Q / E** (QWERTY) | Rouler : incliner l'horizon à gauche ou à droite |
| Molette, pendant le vol | Changer la vitesse |
| Ctrl maintenu | Aller cinq fois plus lentement |

Les touches sont lues là où elles sont sur le clavier : ce sont les touches physiques qui comptent, pas la lettre imprimée. La distance au point visé est conservée pendant le vol. Le déplacement part au quart de la vitesse, pour les petits ajustements, et l'atteint après une seconde et demie de touche tenue ; monter et descendre se font à mi-vitesse. Il suit le temps écoulé, donc il reste le même même si l'image ralentit.

La **Vitesse** se règle aussi dans la colonne de droite, en unités de scène par seconde. La **Sensibilité** règle le nombre de degrés de rotation par point de déplacement de la souris, pour le regard et l'orbite.

## Mode orbite

L'orbite tourne autour du point visé, comme dans Blender.

| Action | Effet |
|---|---|
| Clic molette glissé, ou **Alt** + clic gauche glissé | Tourner autour de la cible |
| Maj + clic molette glissé, ou **Alt + Maj** + clic gauche glissé | Panoramique : déplacer la cible |
| Molette | Zoomer ou dézoomer |
| **F** | Recentrer : ramener la cible à l'origine (0, 0, 0), sans changer la direction ni la distance |

Dans la vue, une ligne en bas à gauche rappelle les raccourcis principaux. L'icône **? Contrôles**, au-dessus de la vue, affiche le détail au survol.

## Points de vue

Un point de vue enregistre la position complète de la caméra pour y revenir d'un clic. Il est stocké dans la Caméra 3D, avec son nom.

1. Placez la caméra, puis cliquez sur **Enregistrer la vue**. Sans nom saisi, la vue s'appelle « Vue 1 », « Vue 2 »… ; sinon elle prend le nom du champ **Nom de la vue**.
2. Cliquez sur une vue pour y aller. Le **Fondu** règle la durée du passage, en secondes : 0 saute directement à la vue.
3. Le crayon renomme une vue (Entrée valide), la corbeille la supprime.

Le fondu suit une courbe douce : la caméra ralentit en arrivant.

## Images clés : animer la caméra

Une trajectoire enregistre la caméra à des moments du projet. La Caméra 3D la joue pendant la lecture.

1. Placez le temps du projet où vous voulez (Espace pour lire ou arrêter le temps, la sortie reste affichée).
2. Placez la caméra, puis cliquez sur **Image clé**. Elle pose une clé au temps courant, avec les réglages actuels. Une clé déjà présente à ce temps est remplacée.
3. Répétez pour les moments suivants. Entre deux clés, la caméra passe d'une position à l'autre.
4. **Aller à ce temps** revient au moment de la clé, et **Supprimer cette clé** l'enlève.

Avant la première clé et après la dernière, la caméra garde la valeur de la clé la plus proche. Chaque clé stocke aussi l'interpolation du segment qui part d'elle : linéaire par défaut, lissée ou constante. La fenêtre pose des clés linéaires ; les autres modes se règlent dans le texte du paramètre **Trajectoire**.

Quand une trajectoire pilote la caméra, la navigation n'est qu'un **aperçu** tant qu'aucune clé n'est posée : le message le dit, et **Revenir à la trajectoire** rend la main à l'animation. Une navigation sans clé n'est pas enregistrée.

Si le nœud ouvert n'a pas de Caméra 3D, Projekt propose d'en créer une. Elle est reliée à l'entrée `camera` du nœud, réglée sur la vue actuelle, et la première clé y est posée.

## Le roulis

Le roulis incline l'horizon, comme une caméra qui penche sur le côté. Il existe deux façons de le régler :

- en vol, avec **A / E** (ou **Q / E** en QWERTY) ;
- sur le canal `roll` de la Caméra 3D, pour le moduler ou l'animer avec une modulation ou une trajectoire.

Les points de vue et les clés gardent le roulis avec le reste de la position.

## Les canaux de la Caméra 3D

| Canal | Rôle |
|---|---|
| `azimuth` | Angle autour de la cible, en degrés |
| `elevation` | Hauteur au-dessus de la cible, en degrés |
| `distance` | Éloignement de la cible |
| `fov` | Champ de vision |
| `target_x`, `target_y`, `target_z` | Le point visé |
| `roll` | L'inclinaison de l'horizon |

Un paramètre relié à un canal n'est pas écrit par la fenêtre Cadrage, et un avertissement le signale. Si l'entrée `camera` d'un Rendu 3D est reliée à un nœud qui n'est pas une Caméra 3D, ses canaux remplacent les réglages écrits ici, et la fenêtre le signale aussi.

## Exemple : un travelling autour d'une forme

1. Ajoutez un **Rendu 3D** avec une forme (par exemple un tore) et une **Caméra 3D** reliée à son entrée `camera`.
2. Ouvrez **Cadrage** depuis la Caméra 3D. Volez jusqu'à une vue d'ensemble, puis cliquez sur **Image clé** à `0 s`.
3. Déplacez le temps à `4 s`, tournez autour de la forme avec le clic molette, puis cliquez sur **Image clé**.
4. Lisez le projet : la caméra tourne de la première vue à la seconde.

## Ensuite

[Les nœuds et les liens](../noeuds-liens/) explique comment faire bouger un réglage avec une modulation, et [Vidéo, scène 3D, rétroaction et datamosh](../video-3d-datamosh/) montre la scène 3D dans un exemple complet.
