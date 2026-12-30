---
title: Canaux avancés
description: "Motifs, courbes à clés, canaux vers texture, ressort, retard, limites, sélecteur, fusion, éclatement, clavier et souris : produire et transformer les canaux de modulation."
sidebar:
  order: 16
---

Un **canal** est une valeur qui change dans le temps (le grave de la musique, la position d'un lecteur, un fader MIDI). Un paramètre se lie à un canal par la modulation. Les nœuds de la catégorie **Canaux** fabriquent et transforment ces valeurs sans passer par Ableton.

## Produire des canaux

- **Motif** (`channels.pattern`) : un oscillateur. `shape` : Sinus, Triangle, Carré, Rampe, Aléatoire lissé ou Pas (une suite de valeurs dans `steps`, par exemple `0 1 0.5 1`). Il tourne sur le temps du projet, les beats du projet (`tempo`), les beats d'Ableton ou un canal reçu en entrée. `frequency`, `phase_offset`, `min`, `max` règlent le cycle. Sorties : `value`, `step`, `phase`.
- **Clés d'animation** (`channels.keyframes`) : une courbe dessinée par des clés dans `keys`, au format JSON `[{"t":0,"v":0,"i":"linear"}, {"t":4,"v":1,"i":"linear"}]` (`t` le temps, `v` la valeur, `i` l'interpolation). `source` choisit ce qui avance la courbe : le temps du projet, le transport d'Ableton, ou un canal d'entrée (par exemple `position` d'un lecteur audio). `unit` compte les clés en secondes ou en beats, `loop` reboucle, `offset` décale. Sorties : `value`, `time`, `progress`.
- **Clavier** (`channels.keyboard`) : un canal par touche listée dans `keys` (`a s d w space`). Mode Bascule (un appui change l'état) ou Maintien (1 tant que la touche est enfoncée).
- **Souris** (`channels.mouse`) : la position du pointeur sur la fenêtre de sortie, de 0 à 1 (`x`, `y`), et l'état des boutons (`left`, `right`, `middle`). `invert_y` retourne l'axe vertical. Le clavier et la souris ne répondent que lorsque la fenêtre de sortie ou l'éditeur a le focus.

## Transformer des canaux

- **Maths** (`channels.math`) : opère sur chaque canal de `a` avec un opérande. Sans entrée `b`, l'opérande est le paramètre `operand` ; avec `b`, il vient des canaux de `b`. Le paramètre `association` choisit lequel : **Par nom** (défaut, le canal de même nom, sinon le premier canal de `b`), **Par position** (le premier canal de `a` avec le premier de `b`, le deuxième avec le deuxième, et ainsi de suite) ou **Un canal de b pour tous** (le canal nommé dans `b_channel` multiplie, divise ou ajoute à tous les canaux de `a` ; `b_channel` vide, ou absent de `b`, donne le premier canal de `b`). Les canaux de sortie gardent les noms de `a`.
- **Ressort** (`channels.spring`) : la valeur suit sa cible avec un rebond amorti (`stiffness`, `damping`, `mass`). Idéal pour adoucir un à-coup de kick.
- **Retard** (`channels.delay`) : renvoie les canaux avec un décalage en secondes ou en beats.
- **Bornes** (`channels.limit`) : Serrer (borne entre `min` et `max`), Boucler ou Miroir ; `step` arrondit par paliers.
- **Aiguillage** (`channels.switch`) : quatre entrées (`input_0` à `input_3`), `index` choisit laquelle sort, avec un fondu `fade` en secondes.
- **Fusion de canaux** (`channels.merge`) : réunit les canaux de quatre entrées en un seul jeu ; `prefix` évite les doublons de noms.
- **Éventail** (`channels.fan`) : mode Éclater, un index entier devient `count` canaux 0 ou 1 dont un seul est actif ; mode Rassembler, l'inverse. Les canaux portent le préfixe `prefix`.
- **Canaux vers texture** (`channels.to_texture`) : dessine les canaux en barres, en courbe ou en historique défilant (`layout`, `display`, `history`, `window`). Pratique pour voir ce qui se passe, ou pour envoyer des valeurs à un shader.

## Tableau (`channels.table`)

Un tableau CSV ou TSV, saisi dans **Contenu** ou lu dans un fichier `.csv`, `.tsv` ou `.txt` (relu quand il change), pilote des canaux et fournit des textes : paroles, titres, crédits, listes de valeurs.

- **Ligne** (à partir de 0) choisit la ligne lue, par une liaison, une expression ou l'entrée de canaux. **Boucle** revient au début après la dernière ; **Interpoler entre deux lignes** mélange les valeurs.
- Une colonne dont toutes les cellules sont des nombres donne un canal de son nom. S'ajoutent `row` (la ligne lue) et `rows` (le nombre de lignes).
- Les textes se lisent par `cell` dans une [expression](../expressions/) : sur le réglage **Texte** d'un nœud Texte, `cell("Paroles", ch("Paroles", "row"), "texte")`, avec un Tableau nommé `Paroles`.

Exemple de contenu, un texte et une intensité par ligne :

```text
texte;force
Bonsoir;0.2
On commence;1
```

Le séparateur est détecté sur la première ligne. Limites : 10 000 lignes, 128 colonnes, 4 Mio.

## Compter, intégrer et retenir dans le temps

Ces nœuds mesurent le temps écoulé, jamais le nombre d'images : ils donnent le même résultat à 30, 60 ou 144 images par seconde et en export vidéo. Un retour en arrière du temps les remet à zéro.

- **Minuteur** (`channels.timer`) : compte une durée `duration`, ou une suite de segments écrits dans `segments` (`2 4 1`, en secondes). `start` lance, `stop` met en pause, `reset` arrête et revient à zéro, par les boutons ou par les canaux `start_channel`, `stop_channel`, `reset_channel` de l'entrée. `autostart` le lance dès le début, `loop` le fait recommencer. Sorties : `progress` (0 à 1), `time`, `done`, `loops`, `segment`, `segment_progress`.
- **Vitesse** (`channels.speed`) : additionne chaque canal dans le temps (1 donne une montée d'une unité par seconde). `limit` laisse libre, serre, boucle ou renvoie en miroir entre `min` et `max` ; le bouton ou l'entrée `reset` revient à `initial`. Pratique pour une rotation dont un fader règle la vitesse.
- **Inertie** (`channels.lag`) : retard exponentiel avec un temps de montée `rise` et de descente `fall`, plus une vitesse maximale dans chaque sens (`max_rise`, `max_fall`, en unités par seconde, 0 pour aucune). Sans limite de vitesse, un **Lissage** (`channels.smoothing`) fait la même chose.
- **Maintien** (`channels.hold`) : copie les canaux à chaque front montant du canal `channel` (pris sur l'entrée `trigger`, sinon sur l'entrée principale) et les garde jusqu'au suivant.
- **Onde** (`channels.wave`) : oscillateur Sinus, Triangle, Carré, Dent de scie ou Impulsion, avec `frequency`, `phase`, `amplitude`, `offset`, en hertz, au tempo du projet ou calé sur Ableton. Ce qu'il ajoute au LFO et au **Motif** : changer la fréquence ou le tempo, même par modulation, ne fait pas sauter la phase.

## Trier, renommer et garder l'historique

- **Sélection de canaux** (`channels.select`) : ne garde que les canaux dont le nom correspond à `pattern`, une liste séparée par des virgules. `*` remplace n'importe quel texte (`kick_*`), `ch[1-8]` désigne une plage et `^ch3` exclut un canal.
- **Renommage de canaux** (`channels.rename`) : `from` désigne les canaux à renommer. `mode` : **Motif vers nouveau nom** (`from` `ch*`, `to` `led*`), **Préfixe et suffixe**, ou **Numérotation** à partir de `start`, sur au moins `digits` chiffres.
- **Traîne de canaux** (`channels.trail`) : garde les `window` dernières secondes de chaque canal, en `samples` instants. La sortie `output` est une image (une ligne par canal, le plus récent à droite) à lire dans un shader pour dessiner des courbes ; la sortie `stats` donne le minimum, le maximum et la moyenne de chaque canal (`nom_min`, `nom_max`, `nom_mean`).

## Exemple : multiplier des clés par un niveau

Pour qu'une courbe d'animation soit modulée par un niveau sonore, sans passer par un shader :

1. Un nœud **Clés d'animation** fournit le canal `value` (la courbe, entre 0 et 1).
2. Un autre nœud fournit le canal `level` (par exemple le niveau d'un **Analyse audio**).
3. Un **Maths** reçoit la courbe sur `a` et le niveau sur `b`. Opération **Multiplication**, `association` à **Un canal de b pour tous**, `b_channel` = `level`.
4. La sortie porte le canal `value`, égal à la courbe multipliée par le niveau à chaque instant.

## Exemple : une rotation calée sur la position du lecteur audio

1. Un **Lecteur audio** (`audio.player`) joue `audio/ton.wav` en boucle.
2. Reliez-le à des **Clés d'animation** : `source` « Canal en entrée », `channel` `position`, clés `0 -> 0`, `4 s -> 1`, `loop` activé. La courbe repart à zéro avec le fichier.
3. Sur un nœud **Transformation 3D**, liez `rotation_y` au canal `value` des Clés d'animation, échelle 360 : l'objet fait un tour complet pendant les quatre premières secondes, à chaque boucle du son.
4. Intercalez un **Ressort** entre les deux pour un mouvement qui rebondit, ou des **Bornes** en mode Boucler pour garder l'angle entre 0 et 360.

Pour allumer un objet à la fois, réglez un **Éventail** sur `count` 4 : en liant son `index` à un compteur, un seul des quatre canaux de sortie vaut 1 à tour de rôle, et chacun s'attache à l'opacité ou à l'échelle d'un objet.

Voir aussi [Logique et tempo](../logique-et-tempo/) et la [Référence des nœuds](../../reference/).
