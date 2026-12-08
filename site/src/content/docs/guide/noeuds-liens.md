---
title: Les nœuds et les liens
description: Types de ports, liens, paramètres et modulations (valeur = canal x échelle + décalage).
sidebar:
  order: 5
---

## Les quatre types de ports

Chaque entrée et chaque sortie d'un nœud a un type. On ne peut relier que des ports du même type. Les couleurs des fils vous guident.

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
2. Cliquez sur le nœud **Flou**. Dans le panneau de droite, sous le paramètre **Rayon**, cliquez sur **Lier à un canal**.
3. Choisissez le nœud source (votre LFO) et son canal.
4. Réglez **Échelle** et **Décalage**. Si le LFO va de -1 à 1, une échelle de 14 et un décalage de 16 donnent : -1 x 14 + 16 = 2, et 1 x 14 + 16 = 30. Le rayon oscille entre 2 et 30.
5. Cochez **Borner** pour être sûr de ne jamais dépasser les limites du paramètre.

Pour retirer la modulation, cliquez sur **Délier** : le paramètre reprend sa valeur de base.

![Panneau Modulations : un paramètre lié à un canal, avec échelle et décalage](../../../assets/guide/modulations.png)

Un paramètre modulé est affiché en vert dans la liste « Modulations » du panneau, et le nœud montre un petit bandeau vert.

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
