---
title: Contrôleurs MIDI et OSC
description: "Piloter l'image avec un contrôleur MIDI ou une application OSC, et envoyer des valeurs vers d'autres logiciels."
sidebar:
  order: 6
---

Sans passer par Ableton, Projekt reçoit les gestes d'un contrôleur MIDI (potards, pads, clavier) ou les messages d'une application OSC (TouchOSC, Max, un téléphone). Ils deviennent des **canaux**, utilisables comme n'importe quelle modulation.

## Entrée MIDI

Le nœud **Entrée MIDI** (`channels.midi_in`) lit un périphérique MIDI.

| Paramètre | Ce qu'il fait |
|---|---|
| `device` | le périphérique à lire (vide : le premier trouvé) |
| `channel` | le canal MIDI, de 1 à 16 (0 : tous) |
| `learn` | apprentissage : le prochain contrôleur que vous bougez est mémorisé |
| `learned_cc` | le numéro du contrôleur mémorisé (-1 : aucun) |

Canaux publiés : `cc_<n>` pour chaque contrôleur reçu (de 0 à 1, par exemple `cc_74`), `note`, `velocity` et `gate` (1 tant qu'une touche est tenue), `pitch_bend`, `mod_wheel`, et `learned` (la valeur du contrôleur mémorisé).

**Exemple : un potard sur le bloom.** Ajoutez une **Entrée MIDI**, cochez `learn`, bougez le potard : `learned_cc` prend son numéro. Décochez `learn`, puis liez le paramètre `intensity` d'un **Bloom** au canal `learned` (échelle 4 pour aller jusqu'à 4).

## Entrée OSC

Le nœud **Entrée OSC** (`channels.osc_in`) écoute un port UDP (`port`, 9000 par défaut). Chaque adresse reçue devient un canal : `/fader/1` devient `fader_1`. Le paramètre `filter` ne garde que les adresses qui commencent par ce texte.

Dans l'application OSC, envoyez vers l'adresse IP de la machine de Projekt et le port choisi.

Par défaut, le port n'écoute que sur cette machine (`127.0.0.1`) : seule une application qui tourne sur le même ordinateur peut piloter les visuels. Pour une tablette ou un téléphone du réseau local, activez **Écouter sur le réseau local** (`network`). Le port écoute alors toutes les interfaces, et n'importe quel appareil du réseau local peut envoyer des messages : n'activez cette option que sur un réseau de confiance. Si le port est déjà occupé, Projekt réessaie toutes les deux secondes au lieu de le tenter à chaque image.

## Sortie OSC

Le nœud **Sortie OSC** (`channels.osc_out`) envoie les canaux de son entrée vers `host` et `port`, avec `prefix` devant chaque adresse (par exemple `/projekt/bass`). Il n'envoie que lorsqu'une valeur change, et au plus `max_rate` fois par seconde. Pratique pour piloter un autre logiciel avec les canaux d'une **Analyse audio**.

:::note
Les ports OSC sont distincts des ports 47810 et 47811, réservés à Projekt Link et au serveur MCP.
:::
