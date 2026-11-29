---
title: Exemples et bonnes pratiques
description: Quoi demander à Claude, comment vérifier ses changements par capture et comment annuler.
sidebar:
  order: 5
---

## Exemples de demandes

**Comprendre**

> Décris le graphe ouvert dans Projekt, puis fais une capture de la sortie.

> Quels nœuds coûtent le plus cher en GPU ?

**Brancher la musique**

> Fais flasher l'image sur chaque kick.

> Lie la taille de la forme aux basses, avec un lissage doux.

> Montre-moi les valeurs des canaux de l'analyse audio pendant que la musique joue.

**Créer**

> Crée un shader de plasma orangé qui réagit aux médiums, puis montre-moi une capture.

> Crée une scène 3D avec une sphère émissive et un cube, vue à 40 degrés d'azimut.

> Ajoute des traînées (rétroaction) à l'image.

**Ranger et corriger**

> Range les nœuds de ce graphe de gauche à droite.

> Regroupe ces trois nœuds de flou dans un composant « Flou doux » et expose le rayon.

> Il y a une erreur sur mon shader, trouve-la et corrige-la.

**Avec Ableton**

> Utilise le niveau de la piste du slot 2 pour piloter la luminosité.

## Bonnes pratiques

### Demandez des captures

Un graphe peut être correct sur le papier et laid à l'écran. Demandez toujours une **capture** après un changement : « montre-moi une capture ». Claude regarde l'image rendue par Projekt (le vrai rendu, pas une approximation) et peut corriger de lui-même. Pour voir un moment précis du morceau, demandez une capture « à 50 secondes » (`snapshot_at`).

### Faites des demandes précises

« Rends ça plus beau » donne des résultats au hasard. Préférez : « fais pulser la couleur sur `attaque_basses`, avec un flash court ». Donnez les noms des nœuds ou leurs numéros quand vous les connaissez.

### Un sujet à la fois

Une demande, un résultat, une capture. Vous gardez la main et Ctrl+Z revient en arrière d'un pas net.

### Annuler

- **Ctrl+Z** dans Projekt défait la dernière modification de Claude. Un lot entier = un Ctrl+Z.
- Claude peut aussi annuler ses propres modifications (`undo`). Il ne défait pas vos gestes sans votre accord.
- Pour essayer librement, enregistrez avant (**Ctrl+S**) ou travaillez sur une copie du projet.

### Vérifier les erreurs

Après un lot, Claude doit vérifier les erreurs (`get_errors`) : shader qui ne compile pas, fichier manquant. Si une image est noire, demandez-lui de regarder les erreurs.

### Tester sans musique

Les canaux audio valent 0 quand rien ne joue. Pour juger un rendu « au plus fort », demandez de remplacer temporairement une modulation par une valeur fixe, de faire la capture, puis de remettre la liaison.

### Ne pas écraser

Claude n'enregistre que si vous le demandez, et n'écrase un autre fichier qu'avec votre accord explicite. Si vous voulez garder l'original d'un clip, demandez d'enregistrer sous un autre nom.

### Garder Projekt ouvert

Les outils agissent sur la fenêtre ouverte. Si Projekt est fermé, les outils sont en erreur. Lancez Projekt avant Claude.

### Quelques limites

- Sans carte graphique exploitable, les captures et la détection d'erreurs de rendu renvoient une erreur claire. Les modifications et l'annulation restent disponibles.
- Le MCP ne liste pas les sorties audio de la machine : donnez à Claude le nom exact affiché dans la liste « Son à analyser » (voir [Carte son externe](../../musique/carte-son-externe/)).
- Ouvrir un autre projet est refusé tant que le projet courant a des modifications non enregistrées.
