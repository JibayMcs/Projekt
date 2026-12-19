---
title: Les nœuds et les liens
description: Types de ports, liens, paramètres et modulations (valeur = canal x échelle + décalage).
sidebar:
  order: 5
---

## Les quatre types de ports

Chaque entrée et chaque sortie d'un nœud a un type. On ne peut relier que des ports du même type, ou des types que Projekt sait convertir (voir [Relier des types différents](#relier-des-types-différents)). Les couleurs des fils vous guident.

| Type | Ce qui circule | Exemple de nœuds |
|---|---|---|
| **Texture** | une image | Bruit, Flou, Mélange, Shader, Vidéo |
| **Canaux** | des nombres qui bougent (basses, tempo, position...) | Analyse audio, LFO, Horloge, Ableton transport |
| **Géométrie** | des objets 3D | Sphère, Transformation 3D, Matériau |
| **Valeur** | un nombre seul | LFO |

Les noms entre parenthèses « (opt.) » sur une entrée indiquent qu'elle est facultative : le nœud marche sans.

## Relier deux nœuds

1. Cliquez sur le rond d'une sortie (à droite d'un nœud) et gardez le bouton enfoncé.
2. Glissez jusqu'au rond d'une entrée (à gauche d'un autre nœud) et relâchez.
3. Pour défaire un lien : clic droit sur le fil, **Délier**.

Une entrée n'accepte qu'un seul fil. Une sortie peut en alimenter autant que vous voulez.

**Exemple.** Relier la `output` d'un nœud **Bruit** à l'entrée `input` d'un nœud **Flou**, puis la `output` du **Flou** à l'entrée `input` de **Sortie écran** : vous obtenez un bruit flou en plein écran.

## Relier des types différents

Certains types se convertissent tout seuls. Quand vous reliez une sortie à une entrée d'un autre type, Projekt insère le nœud convertisseur qui correspond, à mi-chemin entre les deux nœuds, et branche les deux fils. Un seul Ctrl+Z défait l'ensemble. Si l'entrée avait déjà un fil, le convertisseur le remplace.

| Sortie | Entrée | Nœud inséré |
|---|---|---|
| **Texture** | **Canaux** | Texture vers canaux |
| **Canaux** | **Texture** | Canaux vers texture |
| **Géométrie** | **Texture** | Rendu 3D (rend la géométrie en image) |

### Ce qui reste refusé

Les autres paires ne se relient pas : le fil est refusé et un message explique pourquoi. Voici quoi faire à la place :

- **Texture vers géométrie** : branchez la texture sur l'entrée `color` d'un **Matériau**, qui l'applique à la géométrie.
- **Canaux vers géométrie** : liez les canaux à un réglage d'un nœud de géométrie (voir [Lâcher un câble Canaux](#lâcher-un-câble-canaux-sur-un-réglage)), ou passez par une texture.
- **Géométrie vers canaux** : rendez d'abord la géométrie en texture avec **Rendu 3D**, puis convertissez la texture avec **Texture vers canaux**.
- **Toute autre paire** (par exemple une **Valeur** vers une texture) : reliez des ports du même type.

### Les autres convertisseurs

Ces nœuds changent aussi de type, mais ils ne s'insèrent pas tout seuls : ajoutez-les à la main, puis reliez-les.

- **Texture vers canaux** : **Suivi de blobs**, **Flux optique**, **Mapping de pixels**, **Suivi des mains** (image d'une caméra).
- **Canaux vers texture** : **Traîne de canaux**.

### Les ports surlignés pendant le glisser

Quand vous glissez un fil depuis une sortie, les entrées qui peuvent le recevoir restent vives, entourées d'un trait plus épais. Les autres s'estompent. Les ports du même côté que le départ ne changent pas. Le surlignage tient compte des convertisseurs : une sortie **Texture** éclaire ainsi les entrées **Canaux**.

### L'infobulle des ports

Survolez le nom d'un port : la première ligne donne son nom et son type. Dessous, une ligne par convertisseur qui s'insère avec ce port. Sur une sortie : « Lâcher sur une entrée Canaux insère Texture vers canaux ». Sur une entrée : « Une sortie Texture lâchée ici insère Texture vers canaux ». Un port sans convertisseur n'affiche que sa première ligne.

## Les paramètres

Cliquez sur un nœud : ses réglages s'affichent dans le panneau de droite. Un **paramètre** est un réglage : un curseur, une case à cocher, une liste de choix, une couleur, du texte.

Exemples réels :

- **Flou** : `radius` (en pixels), `quality`, `directional`, `angle`.
- **Mélange** : `factor` (0 pour l'entrée `a`, 1 pour l'entrée `b`).
- **Bruit** : `scale`, `speed`, `seed`.
- **Seuil** : `threshold`, `softness`, `low_color`, `high_color`.

### Régler finement un nombre

Un champ numérique se règle de deux façons : cliquez dedans pour taper la valeur, ou glissez la souris pour la faire varier. Pour un réglage précis, maintenez **Maj** pendant le glissement : la variation est dix fois plus fine. Quand la valeur n'est pas un nombre entier, le champ affiche au moins trois décimales.

## Les modulations : faire bouger un réglage

Une **modulation** (on dit aussi une **liaison**) branche un paramètre sur un **canal**. Le paramètre se met alors à suivre ce canal : la musique, un oscillateur ou le temps le fait bouger tout seul.

La valeur du paramètre devient :

```
valeur = canal x échelle + décalage
```

- **canal** : le nombre fourni par le nœud source, à chaque image.
- **échelle** : le multiplicateur. Il règle la force de l'effet. Mettez un nombre négatif pour inverser.
- **décalage** : ce qu'on ajoute après. C'est la valeur de repos.
- **Borner** (facultatif) : un minimum et un maximum, appliqués en dernier.

### Exemple pas à pas : un flou qui pulse

On veut que le rayon du flou varie de 2 à 30 pixels, tout seul.

1. Ajoutez un nœud **LFO** (`value.lfo`, un oscillateur). Il a une `shape` (sinus, triangle, carré, dent de scie), une `frequency` en Hz et une `amplitude`.
2. Cliquez sur le nœud **Flou**. Dans le panneau de droite, cliquez sur l'icône de lien au bout de la ligne **Rayon** (infobulle **Lier à un canal**).
3. Dans le menu qui s'ouvre, choisissez le nœud source (votre LFO), puis son canal.
4. L'icône de lien s'allume en vert. Cliquez-la de nouveau : le menu montre maintenant la source, le canal, et les réglages **Échelle** et **Décalage**. Si le LFO va de -1 à 1, une échelle de 14 et un décalage de 16 donnent : -1 x 14 + 16 = 2, et 1 x 14 + 16 = 30. Le rayon oscille entre 2 et 30.
5. Dans le même menu, cochez **Borner** pour être sûr de ne jamais dépasser les limites du paramètre.

Pour retirer la modulation, ouvrez ce menu et cliquez sur **Délier** : le paramètre reprend sa valeur de base.

![Panneau de paramètres : une couleur dont deux composantes sont liées, et le menu de son icône de lien](../../../assets/guide/modulations.png)

Un paramètre modulé affiche sous son nom une ligne verte qui dit d'où vient sa valeur (par exemple `R <- LFO lent.value`), son icône de lien reste allumée, et le nœud montre un petit bandeau vert. Une **couleur** se lie composante par composante : le menu de son icône de lien propose un sous-menu pour **R**, **G**, **B** et **A**.

Un clic droit sur l'icône de lien ouvre le menu MIDI (**Apprendre MIDI**, **Oublier MIDI**, voir [Jouer en live](../jouer-en-live/)). Un clic droit ailleurs sur la ligne d'un réglage propose **Ajouter au panneau**, pour le placer dans un panneau de contrôle.

### Lâcher un câble Canaux sur un réglage

Au lieu de passer par l'icône de lien, vous pouvez lier un réglage avec un câble :

1. Sélectionnez le nœud qui doit être piloté : le panneau de droite affiche ses paramètres.
2. Glissez depuis la sortie **Canaux** d'un nœud source (par exemple une **Analyse audio**) et lâchez le fil sur un réglage du panneau de droite.
3. Si la source n'a qu'un seul canal, le réglage est lié tout de suite, avec une échelle de 1 et un décalage de 0. Si elle en a plusieurs, un petit menu **Canal à lier** s'ouvre à l'endroit où vous avez lâché le fil : choisissez le canal. Sur une couleur, un menu **Composante à lier** demande d'abord laquelle lier (**R**, **G**, **B**, **A** ou **Toutes**).

Le lâcher est refusé, avec un message, si le réglage ne peut pas être lié à un canal, si la source se trouve à un autre niveau du projet (dans un composant différent du nœud piloté), ou si la source et le nœud sont le même. Réglez ensuite l'**Échelle**, le **Décalage** et **Borner** comme pour une liaison ordinaire.

### D'où viennent les canaux ?

Tous les nœuds de la catégorie Canaux, Ableton ou Audio :

- **Analyse audio** (`audio.analysis`) : `bass`, `mids`, `treble`, `level`, `bass_attack`, `mids_attack`, `treble_attack`.
- **Ableton transport** (`ableton.transport`) : `playing`, `bpm`, `beats`, `beat`, `bar`, `pulse`.
- **Horloge** (`channels.clock`) : un tempo réglable (`tempo`, `numerator`, `denominator`), sans Ableton.
- **Constante** (`channels.constant`) : des valeurs fixes que vous nommez, par exemple `valeur = 1`.
- **Lissage** (`channels.smoothing`) : adoucit un canal trop nerveux (`rise`, `fall`).

Pour la musique, voir la section [Son et Ableton](../../musique/).

**Exemple.** Pour qu'un flash suive les basses : liez le paramètre `factor` d'un **Mélange** au canal `bass` d'un **Analyse audio**, avec une échelle de 0,8 et un décalage de 0.

## La taille d'un nœud

Le corps d'un nœud, son aperçu, a une taille automatique. Pour l'agrandir ou la réduire, glissez la poignée au coin bas-droit du nœud : l'aperçu suit la taille choisie. **Double-cliquez** sur la poignée pour revenir à la taille automatique. Chaque glissé s'annule d'un coup avec Ctrl+Z.

## Se retrouver dans un gros projet

- Donnez un **nom** clair aux nœuds (double-clic sur le titre).
- Entourez des groupes de nœuds d'un **cadre** coloré, ajoutez des **notes**.
- Groupez en **composant** (Ctrl+G) ce qui forme un tout : « Source », « Effets », « Audio ».
- **Ctrl+R** range les nœuds en colonnes de gauche à droite.
- Sélectionnez un groupe par **sélection rectangulaire** (bouton droit maintenu sur le fond, glissé, relâchement), puis groupez-le (Ctrl+G) ou encadrez-le.

## Ensuite

[Écrire un shader](../shader/), pour créer votre propre effet.
