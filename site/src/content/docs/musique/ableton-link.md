---
title: Ableton Live avec Projekt Link
description: Installer les plugins VST3 Projekt Link, les poser dans Live et piloter l'image avec le tempo, les notes, les macros et le niveau des pistes.
sidebar:
  order: 5
---

**Projekt Link** relie Ableton Live à Projekt. Des plugins VST3 posés sur vos pistes envoient en temps réel à Projekt les notes, des macros automatisables, le niveau de chaque piste et la position du morceau. Projekt s'en sert pour animer l'image, avec une précision que l'écoute du son ne donne pas : vous savez **quelle** piste, **quelle** note, **quand**.

:::note
Les plugins sont des VST3 pour Windows 64 bits. Projekt et Ableton tournent sur la même machine : les messages passent en local, sur le port 47810.
:::

## Les trois plugins

Le fichier `Projekt Link.vst3` contient trois plugins :

| Plugin | Type | Rôle |
| --- | --- | --- |
| **Projekt Link Notes** | instrument | reçoit les notes MIDI d'une piste et les envoie à Projekt (il ne produit aucun son) |
| **Projekt Link FX** | effet audio | laisse passer le son tel quel et envoie le niveau de la piste, et son analyse (basses, médiums, aigus, attaques) |
| **Projekt Link Master** | effet audio | à poser **une seule fois sur la piste Master** : scène, noir, capture, export |

Tous ont un paramètre **Slot** (1 à 16), 8 macros automatisables (`Macro 1` à `Macro 8`) et envoient la position du transport.

## Installer

1. Récupérez le dossier **`Projekt Link.vst3`** (il est fourni avec le paquet Windows de Projekt).
2. Copiez-le dans `C:\Program Files\Common Files\VST3`.
3. Lancez Projekt, puis Ableton Live.
4. Dans Live, ouvrez **Préférences**, onglet **Plug-ins**, et activez **Utiliser les dossiers de plug-ins VST3** (et le dossier système VST3 si besoin).
5. Cliquez sur **Rescanner**. Les plugins apparaissent dans Plug-ins : « Projekt Link Notes » parmi les instruments, « Projekt Link FX » et « Projekt Link Master » parmi les effets.

## Notion de slot

Chaque instance de plugin a un **Slot** : c'est l'identité de la piste côté Projekt. Mettez par exemple le slot 1 sur le kick, le slot 2 sur la basse. Projekt vous permet de nommer les slots (« Kick », « Basse »...) dans la fenêtre des slots, accessible en cliquant sur l'indicateur Ableton.

La fenêtre des slots contient aussi la liste des **scènes** (fichiers `.projekt`) que le plugin Master charge par leur numéro. Chaque scène a un champ de chemin et un bouton **Parcourir…** qui ouvre l'explorateur dans le dossier du projet : enregistrez le projet d'abord, car les chemins sont relatifs à ce dossier.

- Un slot par piste. Utilisez le même slot pour le Notes et le FX d'une même piste.
- Deux instances sur le même slot voient leurs messages se mélanger.

## Poser les plugins

### Niveau d'une piste (FX)

1. Sur la piste audio, glissez **Projekt Link FX** dans la chaîne d'effets.
2. Réglez son **Slot**.

Le son n'est pas modifié. Projekt reçoit le niveau de la piste et, tant que le paramètre **Analyse audio** est actif (par défaut), son analyse par bandes : voir plus bas.

### Notes d'une piste (Notes)

Ableton ne transmet pas le MIDI aux effets audio VST. C'est pour cela qu'il y a un instrument. Deux façons de faire :

- **Instrument Rack** : sur la piste MIDI à suivre, mettez votre synthé et **Projekt Link Notes** dans deux chaînes parallèles d'un Instrument Rack.
- **Piste dédiée** : créez une piste MIDI avec Projekt Link Notes, et réglez son entrée **MIDI From** sur la piste à suivre.

### Master

Posez **Projekt Link Master** sur la piste Master, une seule fois. Ses paramètres sont automatisables dans l'arrangement :

| Paramètre | Valeurs | Effet |
| --- | --- | --- |
| `Scène` | 0 à 16 | 0 ne change rien, n charge la scène n de Projekt |
| `Noir` | 0 à 1 | fondu au noir de la sortie |
| `Capture` | interrupteur | armé : Projekt enregistre tant que le transport joue |

La fenêtre du plugin montre l'état de la connexion (pastille verte quand Projekt répond), la scène en cours, un bouton **Lancer Projekt**, la bascule du plein écran projecteur et l'export du clip.

Le bouton **Parcourir…** de cette fenêtre indique l'exécutable de Projekt (fichier `.exe`) que **Lancer Projekt** démarre.

### Macros

Les paramètres `Macro 1` à `Macro 8` (0 à 1) se dessinent en automation ou s'assignent à un bouton MIDI. Projekt les reçoit sur le nœud `ableton.macros`.

## Les nœuds Ableton dans Projekt

Ajoutez ces nœuds (catégorie Ableton) et reliez leurs canaux aux paramètres à animer.

| Nœud | Réglages | Canaux |
| --- | --- | --- |
| `ableton.transport` | `release` (durée de décroissance du `pulse`) | `playing`, `bpm`, `beats`, `beat`, `bar`, `pulse` |
| `ableton.level` | `slot` | `rms`, `peak` |
| `ableton.notes` | `slot`, `note`, `mode`, `attack`, `release` | `value`, `velocity`, `note` |
| `ableton.macros` | `slot` | `macro1` à `macro8` |
| `ableton.presence` | `slot` | `presence` (1 si le plugin du slot répond) |

### ableton.transport

Le tempo et la position du morceau. `beat` fait un tour de 0 à 1 à chaque temps, `bar` à chaque mesure, `pulse` vaut 1 à chaque temps puis retombe en `release` secondes.

### ableton.level

Le niveau de la piste du slot choisi (il faut un Projekt Link FX sur cette piste). `rms` est le niveau moyen, `peak` la crête.

### ableton.notes

| Réglage | Effet |
| --- | --- |
| `slot` | la piste à suivre |
| `note` | la hauteur à suivre (0 à 127), ou -1 pour toutes les notes |
| `mode` | **Enveloppe** : monte pendant `attack`, tient tant que la note est tenue, redescend en `release`. **Frappe** : saute à 1 à chaque note puis décroît en `release`, même si la note est tenue. |
| `attack` | durée de montée en secondes (mode Enveloppe) |
| `release` | durée de descente en secondes |

Canaux : `value` (l'enveloppe, multipliée par la vélocité), `velocity` et `note` (la hauteur jouée, -1 si aucune).

## Ableton en ASIO : analyser le son dans Ableton

Avec un pilote **ASIO** (fréquent avec une carte son externe), Ableton envoie le son directement à la carte, sans passer par Windows : le nœud **Analyse audio** réglé sur une sortie de la machine ne l'entend jamais (voir [Carte son externe](../carte-son-externe/)). La solution : laisser le plugin **Projekt Link FX** analyser le son **dans Ableton** et envoyer le résultat à Projekt. Le pilote de la carte n'a alors plus d'importance, et les valeurs sont les mêmes qu'avec les autres sources (même calcul).

1. **Réinstaller le plugin** : l'analyse demande la version de Projekt Link fournie avec cette version de Projekt. Relancez l'installateur Windows de Projekt et cochez la case **« Plugin VST3 Projekt Link »**, puis redémarrez Ableton (ou rescannez les plug-ins).
2. Dans Ableton, **posez Projekt Link FX** sur la piste **Master** (tout le morceau) ou sur une piste précise (la batterie, la basse...). Il laisse passer le son tel quel et analyse le son à l'endroit où il est posé.
3. **Choisissez son slot** (paramètre **Slot**, 1 à 16). Laissez actif son paramètre **Analyse audio** (il l'est par défaut).
4. Dans Projekt, sur le nœud **Analyse audio**, ouvrez la liste **« Son à analyser »** et choisissez, dans le groupe **« Ableton (Projekt Link) »**, la ligne de votre slot (« Ableton, slot 1 », avec son nom si vous l'avez nommé).
5. Lancez la lecture : les canaux bougent. Le **lissage** et le **gain** du nœud s'appliquent comme d'habitude.

:::note
Si le nœud affiche « en attente du plugin Projekt Link FX sur le slot N », aucun plugin n'envoie d'analyse sur ce slot : vérifiez le slot du plugin, qu'il s'agit bien de Projekt Link FX (pas Notes ni Master) et que son paramètre « Analyse audio » est actif. Si le message dit que le plugin du slot « n'envoie pas d'analyse », réinstallez le plugin (étape 1).
:::

Quand une source silencieuse attend du son alors qu'Ableton est connecté, l'alerte « aucun son capté » du nœud propose directement cette source.

## Exemple : un flash sur le kick

1. Dans Ableton, posez **Projekt Link Notes** sur la piste MIDI du kick (Instrument Rack, ou piste dédiée dont l'entrée MIDI est le kick), avec le **Slot 1**.
2. Dans Projekt, ajoutez un nœud **Ableton notes** : `slot` 1, `note` -1 (toutes), `mode` **Frappe**, `release` 0,15.
3. Ajoutez une image (par exemple un nœud couleur ou un shader) relié à une **Sortie écran**.
4. Sur le paramètre de luminosité, icône de lien au bout de la ligne (**Lier à un canal**) : nœud Ableton notes, canal `value`, échelle 1.
5. Lancez la lecture dans Ableton : l'image flashe à chaque kick et retombe en 0,15 s.

Variante sans plugin Notes : réglez un nœud **Ableton niveau** sur le slot du kick et reliez `peak` à la luminosité.

## Tester sans Ableton

Le projet fournit un simulateur, `projekt-link-sim`, qui envoie un tempo à 120 bpm, une note par temps sur le slot 1, les 8 macros, un niveau et une analyse par bandes sur le slot 2. Utile pour construire un graphe avant le concert.

## Dépannage

| Symptôme | Cause probable et solution |
| --- | --- |
| Les plugins n'apparaissent pas dans Live | Dossier non copié dans `C:\Program Files\Common Files\VST3`, ou dossiers VST3 non activés dans les préférences. Rescannez. |
| Rien ne bouge dans Projekt | Projekt doit être lancé. Vérifiez la pastille verte dans la fenêtre du Master. Les messages sont en local (port 47810). |
| Pas de notes reçues | Le plugin Notes doit recevoir le MIDI de la piste (Instrument Rack ou MIDI From), pas être placé comme un effet audio. |
| Un nœud reste à 0 | Le `slot` du nœud ne correspond pas à celui du plugin. |
| Analyse audio « en attente du plugin » | Pas de Projekt Link FX avec « Analyse audio » actif sur ce slot, ou plugin d'une version antérieure : réinstallez-le (case Projekt Link de l'installateur Windows). |
| Autre port | Définir la variable `PROJEKT_LINK_PORT` à la fois pour Projekt et pour Live (avant son lancement). |
