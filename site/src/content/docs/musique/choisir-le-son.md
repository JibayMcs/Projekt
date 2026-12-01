---
title: Choisir ce que Projekt écoute
description: "Sortie système, sortie précise, micro ou fichier : régler la source du nœud Analyse audio, avec dépannage."
sidebar:
  order: 2
---

Le nœud **Analyse audio** ne joue rien par lui-même (sauf en source Fichier) : il **écoute**. Tout se règle dans la liste **Son à analyser** de son panneau.

## Les choix de la liste

### Son joué par la machine

- **`sortie système`** : tout ce que joue votre ordinateur sur sa sortie par défaut (haut-parleurs, casque...). C'est le réglage par défaut. Sous Windows, c'est le loopback de la sortie par défaut.
- **`sortie : <nom>`** : une sortie précise, par exemple une interface audio USB. Projekt capte ce qui est joué **sur cette sortie**. Voir [Carte son externe](../carte-son-externe/).

### Entrées (micro, carte son)

- L'entrée par défaut du système.
- Chaque entrée disponible : micro, entrée de carte son.

### Fichier

Le choix **Fichier** bascule le nœud en source Fichier : il analyse un mp3, un wav, un flac ou un ogg.

## Écouter une sortie ou un micro

1. Sélectionnez le nœud **Analyse audio**.
2. Dans **Son à analyser**, choisissez la sortie ou l'entrée voulue.
3. Lancez la musique (ou parlez dans le micro).
4. Regardez le **vumètre** sous la liste : il bouge avec le son capté.

La liste se met à jour toute seule toutes les 5 secondes : brancher une carte son la fait apparaître.

Si l'appareil choisi est débranché ou renommé, le panneau affiche « (indisponible) » et le nœud signale une erreur. Projekt réessaie de l'ouvrir toutes les 2 secondes : rebranchez-le et c'est reparti, ou choisissez-le à nouveau dans la liste.

Si vous avez deux appareils au même nom (deux cartes identiques), le second s'affiche `sortie : <nom> (2)`, le troisième `(3)`, dans un ordre stable.

## Analyser un fichier

1. Dans **Son à analyser**, choisissez **Fichier**.
2. Cliquez sur **Parcourir...** et choisissez votre mp3, wav, flac ou ogg. S'il est dans le dossier du projet, le chemin est gardé relatif : le projet reste transportable.
3. Réglez le transport :

| Réglage | Effet |
| --- | --- |
| `playing` | lit le fichier, ou le met en pause |
| `loop` | reprend au début en fin de fichier |
| `muted` | analyse seule, **sans son** : une horloge interne fait avancer le fichier |

Sans `muted`, le fichier est joué sur la **sortie audio par défaut** de la machine et l'analyse suit ce son. Le décodage se fait en arrière-plan : l'image n'est jamais bloquée. Un fichier introuvable ou illisible affiche une erreur sur le nœud.

Sans carte son disponible, le nœud fonctionne comme en mode muet et l'indique.

:::note
En source Fichier, seuls les sept canaux d'analyse sont publiés. Pour obtenir aussi le tempo, les temps et la position, utilisez le [Lecteur audio](../lecteur-audio/).
:::

## Le vumètre ne bouge pas

Le vumètre apparaît en source Périphérique. Si Projekt ouvre l'appareil mais ne capte aucun son pendant 4 secondes, il affiche « aucun son capté depuis 4 s ». C'est une invitation à vérifier, pas forcément une panne : une sortie sur laquelle rien ne joue reste silencieuse.

Parcourez cette liste dans l'ordre :

1. **La musique joue-t-elle vraiment ?** Vérifiez le volume et que le lecteur n'est pas en pause.
2. **Est-ce bien la bonne sortie ?** Si la musique passe par une carte son externe et que vous avez choisi `sortie système`, Projekt n'entend rien : choisissez `sortie : <nom de la carte>`. Voir [Carte son externe](../carte-son-externe/).
3. **Le lecteur envoie-t-il son vers cette sortie ?** Projekt écoute, il ne redirige rien. Réglez la sortie dans VLC, votre navigateur ou Ableton.
4. **Micro : l'entrée est-elle la bonne ?** Une entrée vide ou « par défaut » suit le réglage de Windows.
5. **Le nom affiche-t-il « (indisponible) » ?** L'appareil a été débranché ou renommé. Rebranchez-le, puis resélectionnez-le.
6. **Le niveau est trop faible ?** Montez le `gain` du nœud (jusqu'à 8). L'alerte « aucun son » mesure le son **avant** le gain : si elle persiste, c'est que rien n'arrive jusqu'à Projekt.
7. **Essayez la source Fichier avec `muted`.** Si l'image réagit, l'analyse marche et le problème vient du choix de la sortie.

## Choisir la bonne source en bref

| Situation | Source conseillée |
| --- | --- |
| Je lance de la musique sur mon ordinateur | `sortie système` |
| Ma musique sort par une interface audio externe | `sortie : <carte>` |
| Je veux réagir à un micro ou une entrée ligne | entrée correspondante |
| Je veux tester sans rien jouer | Fichier + `muted` |
| Je veux le tempo et la position du morceau | [Lecteur audio](../lecteur-audio/) |
