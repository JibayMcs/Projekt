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
5. **Lancez la musique** et regardez le **vumètre** du panneau : il doit bouger. Les canaux (`basses`, `attaque_basses`...) vivent, et l'image réagit.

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
| L'image réagit mollement | Montez le `gain` du nœud, ou baissez le `lissage`. |
| Je ne veux pas dépendre de la carte | Utilisez la source Fichier, ou le [Lecteur audio](../lecteur-audio/). |

:::tip
Pour tester sans musique externe : passez le nœud en source Fichier avec `muet`. Si l'image réagit, l'analyse fonctionne, et le souci vient du choix de la sortie.
:::

## Cas du clip Deus Ex Solaris

Dans le clip d'exemple Deus Ex Solaris, les nœuds d'analyse écoutent par défaut la `sortie système`. Si la musique sort chez vous par une carte externe, réglez leur `device` sur `sortie : <nom de la carte>`.
