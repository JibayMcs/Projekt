---
title: Manettes et réseau
description: "Jouer avec une manette de jeu, recevoir et envoyer des valeurs en WebSocket, et piloter Projekt depuis un téléphone ou un script en HTTP."
sidebar:
  order: 26
  hidden: true
---

Ces quatre nœuds font entrer et sortir des **canaux** : on les lie aux réglages comme n'importe quelle autre modulation.

| Nœud | Rôle |
|---|---|
| **Manette de jeu** (`channels.gamepad`) | sticks, gâchettes et boutons |
| **Entrée WebSocket** (`channels.websocket_in`) | reçoit les valeurs d'un serveur |
| **Sortie WebSocket** (`output.websocket`) | envoie des canaux à un serveur |
| **Entrée HTTP** (`channels.http_in`) | petit serveur pour un téléphone ou un script |

## Manette de jeu

Branchez la manette, ajoutez le nœud, c'est tout. `device` filtre par une partie du nom (vide : toutes), `number` choisit la deuxième ou la troisième, `deadzone` ignore le jeu autour du centre des sticks.

Canaux, à 0 sans manette :

- `connected` ;
- `left_x`, `left_y`, `right_x`, `right_y` : de -1 à 1, droite et haut positifs ;
- `left_trigger`, `right_trigger` : de 0 à 1 ;
- `button_a`, `button_b`, `button_x`, `button_y`, `button_lb`, `button_rb`, `button_back`, `button_start`, `button_guide`, `button_left_stick`, `button_right_stick`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right` : 0 ou 1.

Les noms suivent la disposition Xbox : sur une manette PlayStation, `button_a` est la croix. Sous Windows, seules les manettes Xbox et compatibles sont reconnues (4 au plus) ; les autres passent par un émulateur comme Steam Input ou DS4Windows.

## Format des messages

L'Entrée WebSocket et l'Entrée HTTP lisent les mêmes messages :

- du JSON : `{"fader": 0.8, "go": true}` (`true` vaut 1) ;
- ou du texte : `fader=0.8; go=1`.

Les noms gardent les lettres sans accent, les chiffres et `_` (`fader/1` devient `fader_1`). Un message qui ne cite que certains canaux ne retire pas les autres.

## WebSocket

Projekt se **connecte** à un serveur : `url` s'écrit `ws://hôte:port` (les connexions chiffrées `wss://` ne sont pas prises en charge). La reconnexion est automatique, et les dernières valeurs sont gardées pendant la coupure.

La **Sortie WebSocket** envoie un objet JSON avec tous les canaux de son entrée quand ils changent, au plus `rate` fois par seconde. Elle ne reçoit rien : ajoutez une Entrée WebSocket pour cela.

## Piloter depuis un téléphone (HTTP)

L'Entrée HTTP écoute sur le `port` 9100 par défaut.

```sh
curl http://127.0.0.1:9100/channels -d '{"level": 0.8, "go": true}'
curl http://127.0.0.1:9100/channels
```

La première commande change les canaux, la seconde les lit.

Par défaut, seul l'ordinateur lui-même peut écrire. Pour un téléphone, cochez `network`, puis envoyez à `http://<adresse de l'ordinateur>:9100/channels` avec une application de raccourcis ou de télécommande HTTP. Sous Windows, le pare-feu demande une autorisation la première fois.

:::caution
Il n'y a ni mot de passe ni chiffrement : ne cochez `network` que sur un réseau de confiance.
:::
