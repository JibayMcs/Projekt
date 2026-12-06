# Sous-titres et paroles synchronisées (`texture.subtitles`)

Le nœud **Sous-titres** (`texture.subtitles`, catégorie Texture) lit un fichier `.srt` ou `.lrc`,
affiche la phrase en cours avec le même rendu que le nœud **Texte** (police, taille, couleur,
contour, ombre, position, alignement), et publie des **canaux d'événements** qui permettent de
piloter d'autres nœuds à chaque phrase.

Un seul nœud porte les deux sorties : `output` (Texture) et `events` (Canaux). Le moteur accepte
qu'un nœud ait les deux, comme les sources de mains : l'analyse du fichier, l'horloge et le
rendu du texte sont partagés, sans rien à relier entre deux nœuds.

## Formats de fichier

Le paramètre `file` est un chemin relatif au dossier du projet (comme la police du nœud Texte
ou le fichier du nœud Vidéo). Le nœud relit le fichier quand sa date de modification ou sa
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
