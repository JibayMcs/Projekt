---
title: Presets et cues
description: "Mémoriser des états de la scène, les rappeler avec un fondu et les enchaîner avec GO, depuis la souris, un contrôleur MIDI ou un canal."
sidebar:
  order: 24
  hidden: true
---

En live, on passe d'un état de la scène à un autre : l'intro calme, le refrain, le noir. Projekt retient ces états et passe de l'un à l'autre en fondu.

- Un **preset** est un instantané nommé des réglages d'un ensemble de nœuds.
- Un **cue** rappelle un preset avec une durée de fondu (de 0 à 3600 secondes, 0 pour une coupe franche) et une courbe : Linéaire, Douce, Accélérée ou Ralentie.
- La **liste de cues** se joue dans l'ordre avec **GO**.

## La fenêtre Presets et cues

Ouvrez-la par le menu **Vue**, **Presets et cues**.

1. Réglez vos nœuds comme vous voulez les retrouver.
2. Sélectionnez-les, saisissez un nom, puis **Capturer**. Sans sélection, c'est tout le composant ouvert qui est capturé. Capturer un composant emporte tout son contenu.
3. Cliquez **+ Cue** sur le preset pour l'ajouter à la liste, avec le **Fondu** choisi en haut.
4. En jeu, **GO ▶** passe au cue suivant et **◀ Précédent** revient en arrière. Un clic sur un cue y va directement.

Sur chaque preset : double-clic pour le renommer, **Rappeler** (hors de la liste), **Recapturer** (mêmes nœuds, valeurs actuelles), les flèches pour le déplacer et la croix pour le supprimer, avec les cues qui l'utilisent.

Presets et cues sont enregistrés dans le fichier `.projekt`.

Pour piloter ces cues depuis un contrôleur et jouer le set dans la vue de performance (F10), voir [Jouer en live](../jouer-en-live/).

## Ce que fait le fondu

| Réglage | Pendant le fondu |
|---|---|
| Nombres, positions, couleurs | glissent progressivement, selon la courbe |
| Entiers, listes de choix, cases à cocher, textes | basculent d'un coup à mi-fondu |

- Un réglage **lié à un canal** continue de suivre son canal.
- Si vous touchez un réglage pendant le fondu, il sort du fondu et prend votre valeur.
- Un nouveau GO pendant un fondu repart de ce qui est affiché à cet instant.
- **Une seule annulation** (Ctrl+Z) revient à l'état d'avant le rappel et arrête le fondu.
- Un nœud supprimé depuis la capture est simplement ignoré.

## Déclencher au pied ou au contrôleur

Le nœud **Cues** (`channels.cue`) avance dans la liste quand une valeur dépasse le `threshold` (0,5) : ses réglages `next` et `previous`, liés à un canal, ou les canaux `next_channel` et `previous_channel` de son entrée.

Pour un bouton MIDI :

1. Ajoutez un nœud **Entrée MIDI** (`channels.midi_in`) et reliez-le au nœud **Cues**.
2. Dans `next_channel`, écrivez le nom du canal du contrôleur (par exemple `cc_20`, `learned` après un apprentissage, ou `gate` pour une note).
3. Appuyez : le cue suivant se lance.

Le nœud publie aussi `cue` (numéro du cue courant, 0 si aucun), `progress` (avancement du fondu, 1 au repos), `fading` (1 pendant un fondu) et `count`. Il fonctionne même si aucune sortie ne l'utilise.

Un assistant relié par [MCP](../../ia/) peut lui aussi créer des presets et jouer les cues.
