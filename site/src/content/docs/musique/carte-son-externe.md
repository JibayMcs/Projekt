---
title: Carte son externe
description: "Analyser la musique qui sort par une interface audio USB, avec « sortie : <carte> »."
sidebar:
  order: 3
---

Vous jouez votre musique vers une **carte son externe** (interface audio USB, carte de sortie dédiée) alors que la sortie par défaut de Windows reste sur autre chose (haut-parleurs, casque, écran HDMI) ? Le réglage par défaut `sortie système` ne voit alors pas votre musique. La solution est `sortie : <nom de la carte>`.

## Comment ça marche

Projekt capte, en « loopback », **ce qui est joué sur une sortie précise**. Il n'envoie aucun son vers la carte : il écoute seulement. C'est le lecteur de musique (ou Windows) qui doit diriger le son vers la carte.

## Pas à pas

1. **Vérifiez que Windows voit la carte** : Paramètres, Système, Son. La carte doit apparaître dans les sorties.
2. **Ouvrez le projet dans Projekt** et sélectionnez le nœud **Analyse audio** (source Périphérique).
3. **Ouvrez la liste « Son à analyser »** et, dans le groupe « Son joué par la machine », choisissez **`sortie : <nom de votre carte>`**.
4. **Envoyez la musique vers la carte** : dans VLC, votre navigateur, Ableton ou autre, réglez la sortie audio sur la carte. Windows ne redirige rien tout seul.
5. **Lancez la musique** et regardez le **vumètre** du panneau : il doit bouger. Les canaux (`bass`, `bass_attack`...) vivent, et l'image réagit.

Le nom de la liste est celui que Windows donne à la sortie (par exemple « Speakers (nom de la carte) »). Si deux cartes portent le même nom, la seconde s'affiche `(2)`.

## À retenir

- `sortie système` suit la sortie **par défaut** de Windows. Il ne voit pas la carte si ce n'est pas la sortie par défaut. C'est précisément pour ça que `sortie : <nom>` existe.
- Si la carte est la sortie par défaut de Windows, `sortie système` convient aussi.
- Si vous changez de carte, choisissez la nouvelle dans la liste.
- Quand le nœud a une alerte « aucun son capté depuis 4 s sur sortie : ... », c'est une invitation à vérifier que la musique part bien vers cette carte.

## Dépannage

| Symptôme | Cause probable et solution |
| --- | --- |
| Le vumètre reste à zéro | La musique ne sort pas par cette carte. Réglez la sortie du lecteur sur la carte. |
| La carte n'est pas dans la liste | Elle n'est pas vue par Windows : vérifiez le câble et les pilotes. La liste se rafraîchit toutes les 5 secondes. |
| Le nom affiche « (indisponible) » | La carte a été débranchée ou renommée. Rebranchez-la, puis choisissez-la à nouveau dans la liste. |
| Ça marchait, plus rien après un changement de matériel | Le nom de la sortie a changé : reprenez la bonne entrée dans la liste. |
| L'image réagit mollement | Montez le `gain` du nœud, ou baissez le `smoothing`. |
| Je ne veux pas dépendre de la carte | Utilisez la source Fichier, ou le [Lecteur audio](../lecteur-audio/). |

:::tip
Pour tester sans musique externe : passez le nœud en source Fichier avec `muted`. Si l'image réagit, l'analyse fonctionne, et le souci vient du choix de la sortie.
:::

## Ableton en ASIO

Si Ableton Live (ou un autre logiciel de musique) envoie le son à la carte par un **pilote ASIO**, ce son **contourne le mélangeur de Windows** : la capture « sortie système » ou « sortie : <carte> » (loopback) ne le voit pas, et le vumètre reste à zéro alors que vous entendez la musique. Trois solutions :

1. **Entrée de la carte, retour par câble** : reliez une sortie de la carte à une de ses entrées par un câble (OUT vers IN), envoyez la musique d'Ableton sur cette sortie, puis choisissez l'**entrée de la carte** (par exemple « IN 1-2 (...) ») dans la liste « Son à analyser ».
2. **Pilote Windows au lieu d'ASIO** : dans Ableton, choisissez le pilote WASAPI ou MME (au prix d'une latence plus grande) : le loopback voit alors le son.
3. **Source Ableton (Projekt Link)** : la version suivante analysera directement le son d'Ableton par le plugin Projekt Link, sans passer par la carte.

## Envoyer un journal

Projekt écrit un journal dans le dossier de configuration : `~/.config/projekt/logs/projekt.log` sous Linux, `%APPDATA%\projekt\logs\projekt.log` sous Windows. Il tourne tout seul (5 fichiers de 2 Mo : `projekt.log`, `projekt.log.1`... `.4`), chaque ligne est horodatée (UTC), et chaque session commence par la version, le système, la carte graphique et son backend, et le projet ouvert.

- **Menu Aide, « Ouvrir le journal »** : ouvre le dossier avec l'application du système. Joignez `projekt.log` à votre message.
- **Menu Aide, « Copier le diagnostic audio »** : copie dans le presse-papiers la partie audio (hôtes audio, périphériques et leurs formats, source choisie, xruns, niveau reçu) : collez-la dans votre message.
- **Niveau de détail** : la variable d'environnement `PROJEKT_LOG` (`error`, `warn`, `info` par défaut, `debug`, `trace`, `off`).

Rien de sensible n'y figure : pas de contenu de projet, pas de clé, pas de variables d'environnement. Le nom d'utilisateur dans les chemins est remplacé par `~` (Linux) ou `%USERPROFILE%` (Windows).

Ce que le journal dit de l'audio : à chaque démarrage et à chaque changement de source, la liste des hôtes (WASAPI, ASIO s'il est présent, ALSA, PulseAudio, PipeWire), des périphériques d'entrée et de sortie (nom exact, format par défaut, périphérique par défaut), la sortie par défaut du système, le périphérique réellement ouvert avec son format, les erreurs d'ouverture, le nombre de **xruns** (dépassements de tampon, passagers : ils ne ferment pas le flux), et toutes les 10 s le niveau reçu. Si une sortie captée en loopback ne reçoit que du silence numérique pendant plus de 10 s, un avertissement explique le cas ASIO ci-dessous.

## Cas du clip Deus Ex Solaris

Dans le clip d'exemple Deus Ex Solaris, les nœuds d'analyse écoutent par défaut la `sortie système`. Si la musique sort chez vous par une carte externe, réglez leur `device` sur `sortie : <nom de la carte>`.
