---
title: Lecteur audio
description: Lire un fichier mp3, wav, flac ou ogg avec position, bpm et temps, et l'analyser.
sidebar:
  order: 4
---

Le nœud **Lecteur audio** (`audio.player`) lit un fichier mp3, wav, flac ou ogg (un fichier par nœud), le joue sur une sortie audio et l'analyse. Contrairement à l'Analyse audio, il connaît le **tempo**, les **temps** et la **position** : vous pouvez caler des moments précis du morceau.

## Quand l'utiliser

| Besoin | Nœud |
| --- | --- |
| Lire un fichier avec transport (lecture, pause, position, bpm, temps) | `audio.player` |
| Analyser ce que joue la machine, une carte externe ou un micro | `audio.analysis`, source Périphérique |
| Analyser un fichier sans transport | `audio.analysis`, source Fichier |

## Mise en route

1. Ajoutez un nœud **Lecteur audio**.
2. Réglez `fichier` avec **Parcourir...**.
3. Renseignez le `tempo` réel du morceau (en bpm) : il sert à calculer les temps.
4. Si le premier temps n'est pas à 0 s, réglez le `decalage`.
5. Reliez ses canaux aux paramètres à animer, comme pour l'[Analyse audio](../reagir-au-son/).

## Réglages

| Réglage | Rôle |
| --- | --- |
| `fichier` | chemin relatif au projet (ou absolu) |
| `lecture`, `boucle`, `vitesse` | transport (la hauteur suit la vitesse) |
| `tempo` | bpm du fichier (de 20 à 400) |
| `decalage` | instant, en secondes, du premier temps |
| `signature` | temps par mesure (pour `bar`) |
| `depart` | position de départ : changer la valeur fait « aller à » |
| `volume`, `muet` | niveau de sortie |
| `device` | sortie audio (vide : sortie par défaut) |
| `relache` | durée de décroissance de `pulse` |

## Les canaux

**Transport** (mêmes noms que `ableton.transport`, le lecteur peut donc le remplacer dans un graphe) :

| Canal | Valeur |
| --- | --- |
| `playing` | 1 si la lecture est en cours |
| `bpm` | tempo multiplié par la vitesse |
| `beats` | position en temps (noires) |
| `beat` | phase dans le temps (0 à 1) |
| `bar` | phase dans la mesure |
| `pulse` | 1 à chaque temps, puis décroît |
| `position` | position en secondes |
| `duree` | durée du fichier en secondes |

**Analyse** : `basses`, `mediums`, `aigus`, `niveau`, `attaque_basses`, `attaque_mediums`, `attaque_aigus`. En pause, les valeurs retombent.

## Sans carte son

Si la sortie ne peut pas s'ouvrir, le nœud ne plante pas : une horloge interne fait avancer la position, les canaux restent valables et l'info du nœud indique « sans son, horloge interne ». La sortie est réessayée toutes les 5 secondes.

Pendant le décodage, ou sans fichier, les canaux valent 0. Un fichier illisible met le nœud en erreur.

## Exemple : un flash sur chaque temps

1. Lecteur audio réglé sur votre morceau, `tempo` à 120.
2. Reliez le canal `pulse` à la luminosité d'un nœud.
3. Réglez `relache` à 0,25 s : le flash retombe en un quart de seconde.

Un assistant branché au [serveur MCP](../../ia/) peut aussi lire la `position` avec `get_canaux` et déplacer la lecture avec l'outil `transport` (`lecture`, `pause`, `aller_a`).
