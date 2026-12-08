---
title: "Sous-titres et paroles synchronisées"
description: "Afficher des paroles .srt ou .lrc calées sur la musique, les recaler à l'oreille dans l'éditeur de phrases et déclencher des effets à chaque phrase."
sidebar:
  order: 23
---

Le nœud **Sous-titres** (`texture.subtitles`, catégorie Texture) lit un fichier `.srt` ou `.lrc`,
affiche la phrase en cours avec le même rendu que le nœud **Texte** (police, taille, couleur,
contour, ombre, position, alignement), et publie des **canaux d'événements** qui permettent de
piloter d'autres nœuds à chaque phrase.

Un seul nœud porte les deux sorties : `output` (Texture) et `events` (Canaux). Le moteur accepte
qu'un nœud ait les deux, comme les sources de mains : l'analyse du fichier, l'horloge et le
rendu du texte sont partagés, sans rien à relier entre deux nœuds.

## Formats de fichier

Le paramètre `file` est un chemin relatif au dossier du projet (comme la police du nœud Texte
ou le fichier du nœud Vidéo). Le bouton **Parcourir…** à côté de `file` ouvre l'explorateur de fichiers pour le choisir. Le nœud relit le fichier quand sa date de modification ou sa
taille change : on peut corriger les paroles dans un éditeur pendant que le projet tourne.
Un fichier absent, illisible ou qui ne contient aucune phrase reconnue met le nœud en erreur
(message lisible sur le nœud, `get_errors` côté MCP) ; `file` vide donne zéro phrase, sans erreur.
Le format est choisi par l'extension, sinon d'après le contenu (la présence de `-->` indique du
SRT). Le BOM UTF-8, les fins de ligne CRLF, les accents et les apostrophes typographiques sont
acceptés.

### `.srt` (SubRip)

```
1
00:00:01,000 --> 00:00:03,500
L’été est déjà là,
c’est l’« œuvre » !

2
00:00:04,000 --> 00:00:05,250
Deuxième phrase
```

- l'index est facultatif, la ligne d'horaires est `hh:mm:ss,mmm --> hh:mm:ss,mmm` (le point est
  accepté à la place de la virgule, avec 1 à 3 décimales ou plus) ;
- le texte peut tenir sur plusieurs lignes (une phrase = un bloc séparé par une ligne vide) ;
- les balises `<i>`, `<b>`, `<font ...>` et `{\an8}` sont retirées ;
- les blocs peuvent être dans le désordre. Si deux phrases se recouvrent, la dernière commencée
  est affichée.

### `.lrc` (paroles)

```
[ti:Titre]
[ar:Artiste]
[00:12.00]Première ligne
[00:15.50]Deuxième ligne
[00:19.00]
[00:21.25][00:40.00]Refrain répété
```

- une ligne est `[mm:ss.xx]texte` (2 ou 3 décimales, ou aucune) ; plusieurs horaires devant
  un même texte le répètent ; les balises `[ti:...]`, `[ar:...]` et les horaires par mot
  `<mm:ss.xx>` sont ignorés ;
- une ligne se termine quand la suivante commence, ou après `max_duration` secondes (5 par défaut)
  si la suivante est plus loin ;
- une ligne sans texte (`[00:19.00]`) termine la précédente sans rien afficher.

## Source du temps

| `source` | Position lue dans le fichier |
|---|---|
| 0, Temps du projet | le temps du projet, en secondes |
| 1, Transport d'Ableton | la position du transport (en beats) convertie en secondes avec le tempo reçu d'Ableton ; si Ableton n'envoie pas de tempo, le paramètre `tempo` ; sans Ableton, 0 |
| 2, Canal en entrée | le canal `channel` (par défaut `position`) du nœud relié à l'entrée `input`, par exemple un **Lecteur audio** ; `unit` dit si ce canal est en secondes ou en beats (convertis avec `tempo`) |

Le paramètre `offset` (secondes, positif ou négatif) est ajouté à la position lue : une valeur
positive **avance** les phrases (avec `offset = 2`, la phrase notée à 12 s apparaît à 10 s du
projet), une valeur négative les **retarde**. Le résultat ne dépend que de la position, jamais du nombre
d'images par seconde.

## Rendu

La sortie `output` est la phrase courante, dessinée comme le nœud Texte (mêmes paramètres :
`font`, `size`, `line_spacing`, `align`, `position`, `color`, `outline_width`, `outline_color`,
`shadow_offset`, `shadow_color`, `antialiasing`) ; les défauts placent le texte en bas de l'image,
avec un fin contour noir. En plus :

- `transform_case` : Inchangée ou MAJUSCULES ;
- `fade` : durée en secondes du fondu d'entrée et de sortie (0 : pas de fondu). Une phrase plus
  courte que deux fois `fade` n'atteint pas l'opacité pleine.

Hors de toute phrase, la texture est transparente.

## Éditer les phrases

Le bouton **Éditer les phrases** de l'inspecteur du nœud (sous le paramètre `file`) ouvre l'éditeur
de sous-titres dans une fenêtre flottante, une par nœud. Il sert à corriger à l'oreille un calage
automatique : le début des phrases est souvent bon, leur durée moins. Rien n'est écrit tant que
vous n'avez pas cliqué sur **Enregistrer**.

- **Liste** : une ligne par phrase, avec le texte, le début et la fin (secondes, au millième).
  La phrase en cours de lecture est surlignée et la liste la suit. Avec la source « Transport
  d'Ableton », le survol des horaires donne la position en `mesure.temps.centièmes` (par exemple
  `17.2.50`, soit la mesure 17, deuxième temps, à mi-temps) d'après le tempo reçu d'Ableton.
- **Frise** : chaque phrase est un bloc, sur deux pistes qui alternent pour que les
  chevauchements restent lisibles. Glisser le bloc **recale** la phrase (sa durée est conservée),
  glisser son bord gauche ou droit la **rallonge** ou la **raccourcit** (une phrase ne dure jamais
  moins de 10 ms). La tête de lecture rouge indique la position lue par le nœud (avec `offset`).
  La molette zoome autour du pointeur, glisser le fond fait défiler, **Tout voir** ajuste le zoom
  et **Suivre la lecture** garde la tête de lecture à l'écran. Quand le tempo est connu
  (transport d'Ableton, ou canal en beats avec le paramètre `tempo`), la frise affiche la grille
  des mesures et des temps, et **Aimanter** cale les blocs sur le temps, le demi-temps ou le
  quart de temps.
- **Début ici** et **Fin ici** posent le bord de la phrase choisie à la position de lecture
  courante. Un début posé après la fin emporte la fin avec lui (même durée). Les boutons
  **-100 ms, -10 ms, +10 ms, +100 ms** décalent la fin de la phrase choisie, **Décaler tout**
  ajoute un décalage (en secondes, négatif pour avancer) à toutes les phrases sans jamais
  passer sous 0.
- **Annuler / Rétablir** : Ctrl+Z et Ctrl+Maj+Z (ou Ctrl+Y) quand le pointeur est sur l'éditeur,
  et les deux boutons de la barre d'outils. Les modifications portent sur le fichier et pas sur
  le graphe : elles ont leur propre historique, séparé de celui du projet (le Ctrl+Z du graphe
  n'y touche pas, et inversement).

### Mode tap

Le mode **tap** recale les phrases d'une traite pendant que la musique joue. Activez-le, choisissez
éventuellement la première phrase à marquer (**Depuis la sélection**, **Depuis le début**), lancez
la lecture (Espace, ou le lecteur audio), puis :

1. **T** marque le **début** de la phrase suivante, à la position de lecture ;
2. la **fin** se marque soit en maintenant T et en le relâchant (appui de 0,2 s ou plus), soit avec
   une seconde touche, **Y**. Un appui court sur T laisse la phrase ouverte : elle se termine à
   la touche Y ou au début de la phrase suivante.

Chaque marque est annulable (Ctrl+Z, une marque après l'autre). Si le nœud réagit avec un retard
fixe (carte son, écran), le champ **Latence** (ms) le retire de chaque marque. Le mode tap ne touche
que les phrases marquées. Quand on pose seulement le début d'une phrase : si ce début tombe après la
fin actuelle, la fin suit le début et la phrase garde sa durée d'origine ; sinon la fin actuelle
est gardée telle quelle.

### Enregistrer

**Enregistrer** réécrit le fichier `.srt` ou `.lrc` source, dans le même format, en UTF-8, avec
les fins de ligne et le BOM d'origine, et les phrases triées par début. Avant la **première**
réécriture, le fichier d'origine est copié dans `<fichier>.bak` (`paroles.srt.bak`) ; une
sauvegarde existante n'est jamais écrasée. Le nœud relit le fichier de lui-même (sa date de
modification a changé) et l'affichage suit. **Recharger** relit le fichier et remplace les
modifications non enregistrées (annulable).

L'enregistrement est refusé, et le fichier laissé intact, dans deux cas. Un fichier qui n'est pas en
UTF-8 (par exemple en Windows-1252) : le réécrire remplacerait ses accents ; il faut le convertir en
UTF-8 puis le recharger. Un fichier modifié hors de Projekt depuis son ouverture : l'éditeur l'indique
et propose **Recharger** (reprendre la version du disque) ou **Écraser le fichier** ; dans ce second
cas, la version du disque est gardée dans une copie `<fichier>.externe-<secondes>.bak`.

Ce que la réécriture ne conserve pas : les balises `<i>` et `{\an8}` du SRT (le nœud les retire
déjà à la lecture), les horaires par mot du LRC, et les retours à la ligne d'une phrase LRC (une
ligne LRC n'a qu'une ligne de texte). Dans un LRC, la fin de chaque phrase qui ne chevauche pas le
début de la suivante est écrite comme une ligne vide horodatée (`[00:05.000]`), ce qui garde la durée
réglée quelle que soit la valeur de `max_duration`. Une phrase qui chevauche la suivante ne peut pas
garder sa fin en LRC : elle se termine au début de la suivante. Les métadonnées `[ti:...]` et
`[ar:...]` sont conservées. Dans un SRT, les blocs que la lecture écarte (sans ligne d'horaire
`-->`, avec une fin qui n'est pas après le début, ou sans texte) ne sont pas réécrits. Tout ce qui
serait perdu est affiché en avertissement dans l'éditeur avant l'enregistrement, rappelé après, et
renvoyé par l'outil MCP dans `warnings`.

Si le paramètre `file` du nœud change pendant que des modifications ne sont pas enregistrées,
l'éditeur garde le fichier en cours et l'indique : **Enregistrer** l'écrit, puis le nouveau fichier
est ouvert ; **Recharger** ouvre le nouveau fichier (annulable). Annuler et rétablir remettent aussi
le mode tap où il en était : une marque annulée se retape sur la même phrase.

### Outil MCP `subtitles`

Un agent peut lire et recaler les phrases d'un nœud `texture.subtitles` avec l'outil `subtitles` :

```json
{"node": 5}
{"node": 5, "edits": [{"index": 2, "start": 12.4, "end": 14.1, "text": "Nouveau texte"}], "shift": 0.08}
```

Sans `edits` ni `shift`, l'outil liste les phrases (`index`, `start`, `end`, `text`, en secondes du
fichier, avant `offset`). Avec l'un des deux, le fichier est réécrit comme par **Enregistrer**
(même format, `.bak` avant la première réécriture) puis le nœud le relit. Les index sont ceux de la
liste avant modification ; le décalage `shift` s'applique après les `edits`. La demande est refusée
en entier (fichier intact) pour un index inconnu, un temps négatif, une fin qui n'est pas après le
début, un texte vide, un fichier non UTF-8 ou modifié hors de Projekt depuis sa lecture. La réponse
donne `shift_applied`, le décalage réellement appliqué (plus petit que demandé si une phrase
commencerait avant 0), et `warnings`, ce que la réécriture ne garde pas exactement (phrases LRC qui
chevauchent la suivante). Comme pour l'éditeur, ces changements sont dans le fichier, pas dans
l'historique du projet : pour revenir en arrière, restaurer le `.bak`.

## Canaux de la sortie `events`

| Canal | Valeur |
|---|---|
| `line` | index (à partir de 0) de la phrase courante, -1 s'il n'y en a pas |
| `trigger` | 1 pendant `pulse` secondes (0,1 par défaut) au début de chaque phrase, sinon 0 |
| `progress` | 0 à 1 dans la phrase courante, 0 hors phrase |
| `age` | secondes écoulées depuis le début de la phrase courante, 0 hors phrase |
| `active` | 1 si une phrase est affichée, sinon 0 |
| `count` | nombre de phrases du fichier |
| `time` | position lue dans le fichier, `offset` compris (secondes) |
| `duration` | durée de la phrase courante en secondes, 0 hors phrase |

Dans `describe_node` (MCP), `details` donne `count` (phrases chargées), `line`, `current` (texte
de la phrase courante) et `time`.

## Exemple : une explosion de particules à chaque phrase

1. Ajoutez un **Lecteur audio** (musique), un nœud **Sous-titres** avec `file = paroles.lrc`,
   `source = 2` (canal en entrée), `channel = position`, et reliez la sortie du lecteur à
   l'entrée `input` du nœud Sous-titres.
2. Ajoutez un nœud **Particules** (`texture.particles`) alimenté par une image (par exemple le
   rendu du nœud Sous-titres lui-même, ou une forme).
3. Modulez le paramètre `explosion` des particules : source = le nœud Sous-titres, canal
   `trigger`, échelle 1. Le paramètre `explosion` déclenche une rafale quand il passe de moins
   de 0,5 à 0,5 ou plus : `trigger` monte à 1 au début de chaque phrase, donc une rafale
   de `explosion_count` particules part à chaque nouvelle phrase. Gardez `pulse` au-dessus
   de la durée d'une image (le défaut de 0,1 s convient jusqu'à 10 images par seconde).
4. Même idée avec `progress` (0 à 1) pour animer l'échelle ou l'opacité d'un autre nœud sur la
   durée de la phrase, ou avec `active` pour allumer un effet seulement pendant le chant.

Exemple de paramètres équivalent côté MCP :

```json
{"op": "add_node", "kind": "texture.subtitles", "ref": "paroles"},
{"op": "set_param", "node": "paroles", "param": "file", "value": "paroles.lrc"},
{"op": "bind_modulation", "node": "particules", "param": "explosion", "source": "paroles", "channel": "trigger", "scale": 1.0, "offset": 0.0}
```
