---
name: projekt-vj
description: Piloter Projekt (logiciel de visuels temps réel en nœuds, successeur de TouchDesigner orienté live Ableton) par son serveur MCP - lire et modifier le graphe, écrire des shaders WGSL, lier des paramètres à la musique (analyse audio, Ableton), vérifier par captures. À utiliser dès qu'on parle de Projekt, d'un fichier .projekt, de visuels, d'un clip ou de VJing avec les outils projekt.
---

# Projekt par MCP

Projekt est une application native (Rust, wgpu) : un graphe de nœuds (textures, 3D, vidéo,
canaux audio et Ableton) rendu en temps réel vers une sortie (`output.screen`). Son serveur MCP
(`projekt`) donne à Claude le graphe ouvert dans la fenêtre de l'utilisateur. Tout ce que tu
modifies apparaît immédiatement chez lui et s'annule par Ctrl+Z.

## Méthode

1. **Lire avant d'agir** : `get_graph` (structure, ids), `describe_node` sur les nœuds utiles
   (paramètres, bornes, modulations, liens), `get_channels` pour voir les valeurs audio en direct.
   `describe_capabilities` liste tous les types de nœuds et leurs paramètres : consulte-le avant
   d'ajouter un type que tu ne connais pas, ne devine pas les noms de paramètres.
2. **Modifier par lots** : `apply_commands` (atomique : tout ou rien, un seul Ctrl+Z) ou
   `set_params`. Préfère un lot cohérent à dix appels.
3. **Vérifier** : `get_errors` après chaque lot (erreur de compilation d'un shader, fichier
   manquant), puis `snapshot` (sortie ou `node`) pour **regarder** le résultat. Ne déclare
   jamais un rendu réussi sans capture.
4. **Annuler proprement** : `undo` n'annule que tes propres lots. Il refuse d'annuler un geste de
   l'utilisateur ; n'utilise `force` que s'il te le demande.
5. **Enregistrer** seulement sur demande (`save_project`). Ne pas écraser un autre fichier sans
   accord (`overwrite`).

## Commandes de `apply_commands`

```json
{"commands": [
  {"op": "add_node", "kind": "texture.shader", "ref": "fx", "name": "Mon effet", "position": [600, 300], "params": {"code": "..."}},
  {"op": "connect", "from": {"node": 47, "port": "output"}, "to": {"node": "fx", "port": "a"}},
  {"op": "set_param", "node": "fx", "param": "p1", "value": 0.5},
  {"op": "bind_modulation", "node": "fx", "param": "p2", "source": 1, "channel": "bass", "scale": 1.0, "offset": 0.0}
]}
```

Autres ops : `remove_node`, `disconnect`, `unbind_modulation`, `move_node`,
`rename_node`, `arrange_nodes`, `group`, `ungroup`, `expose_param`, `hide_param`. Un nœud se
désigne par son id ou par la `ref` créée plus haut dans le même lot.

Modulation : valeur du paramètre = `channel * scale + offset`. Une modulation remplace la
valeur réglée tant qu'elle est liée.

## Shaders WGSL (`texture.shader`)

Le paramètre `code` contient seulement des fonctions ; la fonction obligatoire est :

```wgsl
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { ... }
```

- `uv` dans [0, 1], `t` le temps en secondes (grand : éviter `t * k` non borné dans une
  rotation, utiliser `sin(t * k)`).
- Paramètres réglables ou modulables : `p1` à `p8` (f32), couleurs `c1`, `c2` (vec4).
- Entrées texture `a` et `b` : `sample_texture(a, uv)` renvoie un vec4.
- `u.globals` = (temps, largeur, hauteur, dt) ; proportions : `u.globals.y / u.globals.z`.
  Pour une traînée indépendante de la cadence, utiliser `dt = u.globals.w`.
- `create_shader` crée le nœud et renvoie l'erreur de compilation éventuelle : corrige-la
  avant de continuer.
- Hors de l'image, échantillonner donne les bords étirés : multiplier par un masque `dedans`.

GLSL : `texture.glsl`, même principe.

## Canaux (sources de modulation)

| Nœud | Canaux |
| --- | --- |
| `audio.analysis` (source Périphérique ou Fichier, voir plus bas) | `bass`, `mids`, `treble`, `level`, `bass_attack`, `mids_attack`, `treble_attack` |
| `audio.player` (fichier mp3/wav/flac/ogg) | les mêmes, plus `playing`, `bpm`, `beats`, `beat`, `bar`, `pulse`, `position`, `duration` |
| `ableton.transport` (Projekt Link) | `playing`, `bpm`, `beats`, `beat`, `bar`, `pulse` |
| `ableton.level` | `rms`, `peak` |
| `ableton.notes` | `value`, `velocity`, `note` |
| `channels.envelope` (ADSR sur un canal) | `envelope`, `slope`, `integral` |
| `channels.counter` (fronts montants) | `count`, `count_mod` |
| `channels.logic` (opérations booléennes) | `result`, `held` |
| `channels.beat` (tempo sans Ableton) | `bpm`, `beat`, `bar`, `pulse`, `phase` |
| `channels.midi_in` (contrôleur MIDI) | `cc_<n>`, `note`, `velocity`, `gate`, `pitch_bend`, `mod_wheel`, `learned` |
| `channels.osc_in` (port UDP) | un canal par adresse reçue (`/fader/1` donne `fader_1`) |
| `texture.to_channels` (analyse d'une zone d'image) | couleur moyenne, luminance, point le plus lumineux |
| `channels.pattern` (oscillateur : sinus, triangle, carré, rampe, aléatoire, pas) | `value`, `step`, `phase` |
| `channels.keyframes` (courbe de clés `keys` en JSON, `source` 2 + `channel` `position` pour suivre un `audio.player`) | `value`, `time`, `progress` |
| `channels.mouse` (fenêtre de sortie) | `x`, `y`, `left`, `right`, `middle` |
| `channels.keyboard` (touches listées dans `keys`) | un canal 0/1 par touche |
| `texture.camera` | `fps`, `connected` |
| `texture.optical_flow` (sortie `channels`) | mouvement moyen de l'image |
| `texture.ndi`, `texture.spout` (entrées) | `fps`, `connected` |

`channels.osc_out` envoie les canaux de son entrée vers un hôte et un port OSC. Ne l'utilise
jamais vers les ports 47810 et 47811 (Projekt Link et MCP).

## Nœuds d'image, de projection et de géométrie récents

Consulte `describe_capabilities` pour les paramètres exacts. Points d'attention :

- `texture.text` (titre, fond transparent) et `texture.shape` (cercle, rectangle, polygone,
  étoile, anneau) n'ont pas d'entrée : pose-les sur un fond avec `texture.composite`
  (entrées `bottom` et `top`).
- `texture.bloom` (`threshold`, `intensity`, `radius`), `texture.hsv` (`hue` de -1 à 1,
  `saturation`, `value`, `colorize`) et `texture.mirror` (`mode` : 0 horizontal, 1 vertical,
  2 les deux, 3 kaléidoscope avec `segments`).
- `texture.switch` : huit entrées `input_0` à `input_7`, choisies par `index` (0 à 7, modulable)
  avec un fondu `fade`. Pour changer d'image au tempo : `channels.beat` vers `channels.counter`
  (`channel` = `pulse`, `modulo` = nombre d'images), puis `bind_modulation` du canal `count_mod`
  sur `index`.
- `texture.time_cache` : retard (`delay`, en images) et slit-scan par l'entrée `delay_map`.
  Garder `frames` et `cache_scale` modestes en haute résolution.
- `texture.corner_pin` : quatre coins `top_left`, `top_right`, `bottom_right`, `bottom_left`
  (Vec2) pour caler une projection.
- `geometry.deform` : bruit, torsion, flexion et gonflement d'une géométrie (`noise_amplitude`,
  `twist_angle`, `bend_angle`, `inflate`).

## Nœuds de la version 0.5

Consulte `describe_capabilities` pour les paramètres exacts. Tous se créent par `add_node`.

- **Image** : `texture.tile` (colonnes, rangées, décalage, miroir), `texture.remap` (entrées `input` et `map` : la carte donne les coordonnées UV, R = u, V = v), `texture.channel_mix` (matrice 4x4 et `preset`), `texture.math` (opération par pixel, `b` remplace `value`), `texture.luma_blur` (entrées `input` et `map`, rayon selon la luminance de la carte), `texture.convolve` (noyau 3x3 ou 5x5, `preset`, `strength`), `texture.optical_flow` (sorties `flow`, `preview`, `channels` ; `encoding` 2 pour des coordonnées uv utilisables par `texture.remap`).
- **Canaux** : `channels.pattern`, `channels.keyframes`, `channels.to_texture` (canaux vers texture : barres, courbe, historique), `channels.spring`, `channels.delay`, `channels.limit` (serrer, boucler, miroir), `channels.switch` (quatre entrées `input_0` à `input_3`, `index`, `fade`), `channels.merge`, `channels.fan` (index vers canaux 0/1, ou l'inverse), `channels.keyboard`, `channels.mouse`.
- **Géométrie** : `geometry.line` (points `x y z` par ligne dans `points`), `geometry.circle` (`rise` fait une hélice), `geometry.sweep` (entrées `path` et `profile`), `geometry.extrude` (entrée `shape`), `geometry.text` (texte en volume, `depth`, `bevel`), `geometry.shader_material` (fonction WGSL `material(s: Surface)`, `p1` à `p8`, `c1`, `c2`). `geometry.material` gagne `render_mode` : 0 Surface, 1 Fil de fer (`wire_width`, `wire_color`, `wire_edges_only`), 2 Points (`point_size`, `point_round`, `point_attenuation`).
- **Profondeur** : `texture.render3d` a une seconde sortie `depth`. `texture.ssao` (entrées `depth` et `image`) en tire l'occlusion ambiante ; garde `near`, `far` et `fov` égaux à ceux du rendu.
- **Caméra** : `texture.camera` (`device`, `format` comme `1280x720@30 MJPEG`, `mirror`). `describe_node` donne dans `details.devices` les valeurs exactes de `device` et de `format`. Sans périphérique, le nœud est en erreur claire et `connected` vaut 0.
- **Partage** : `output.ndi` (runtime NDI requis), `output.spout` (Windows), `output.v4l2loopback` (Linux, module du noyau), et les entrées `texture.ndi` et `texture.spout`. Un nœud de sortie est évalué à chaque image, affiché ou non. N'envoie jamais vers les ports 47810 et 47811.
- **Enregistrement et export** : `output.file` (nœud « Sortie fichier vidéo ») enregistre en direct : règle `folder`, `name`, `codec`, `fps`, puis `recording` à true (un canal peut le lier) et à false pour fermer le fichier. Il n'y a **pas d'outil MCP d'export hors ligne** : l'export image par image passe par le menu Fichier > Exporter la vidéo... de l'application ou par la ligne de commande `projekt --export projet.projekt sortie.mp4 --duration 10 --fps 30 --size 1920x1080` ; propose-le à l'utilisateur sans le lancer toi-même sur sa machine pendant qu'il joue.

Idées de montages : un `geometry.text` en fil de fer tournant par `channels.keyframes` (source 2, `position` d'un `audio.player`), un `texture.ssao` sur le rendu, `texture.optical_flow` sur une `texture.video` ou une `texture.camera` pour déformer une image par `texture.remap`.

### `audio.analysis` : source et périphérique

Paramètre `source` : `0` = Périphérique (défaut des projets existants), `1` = Fichier.

- **Périphérique** : paramètre `device`, texte exact du périphérique. Valeurs :
  - `system output` : le son joué par la machine (sortie par défaut de Windows) ;
  - `output: <nom>` : une sortie précise, captée en loopback (ce qui est joué sur cette sortie).
    C'est le cas d'une **carte son externe** : quand la musique sort par la carte et que la sortie
    par défaut est autre chose, régler `device` sur `output: <nom de la carte>`. Le nœud écoute,
    il n'envoie pas le son vers la carte : c'est le lecteur qui doit jouer sur cette carte ;
  - vide : l'entrée par défaut (micro, entrée de carte son).
  - `describe_node` d'un `audio.analysis` (ou d'un `audio.player`) liste dans `details.sources` les
    sources de la machine avec la **valeur exacte** à écrire dans `device` (sortie système, chaque
    `output: <nom>`, chaque entrée de la carte son) : choisir dans cette liste, sans deviner. Un nom
    absent donne « (indisponible) » et une erreur sur le nœud.
  - Si la musique vient d'Ableton par un pilote **ASIO**, le loopback (`system output`, `output: ...`)
    ne la voit pas : choisir une **entrée de la carte** reliée à une sortie par un câble, ou la source
    Ableton (Projekt Link) de la version suivante. Le menu Aide de Projekt a « Ouvrir le journal » et
    « Copier le diagnostic audio » pour comprendre un silence.
- **Fichier** : paramètre `file` (chemin relatif au projet, mp3, wav, flac ou ogg), `playing`
  (lecture ou pause), `loop` (reprise en fin de fichier), `muted` (analyse seule, sans son). Sans
  `muted`, le fichier est joué sur la sortie par défaut (`device` n'est pas utilisé). Le transport
  (outil `transport`) ne vise que `audio.player` : pour un fichier en source Fichier, régler
  `playing` et `loop` par `set_params`. Un fichier absent met le nœud en erreur (`get_errors`).
- Différence avec `audio.player` : `audio.player` n'a qu'une sortie choisie et publie aussi le
  transport (`bpm`, `beats`, `position`...). `audio.analysis` ne publie que les sept canaux
  d'analyse ci-dessus.

Lissage : paramètre `smoothing` du nœud d'analyse (0.35 nerveux, 0.985 très lent, utile pour une
« montée » sur toute la durée du morceau). Les `*_attack` sont des impulsions : parfaites pour
les à-coups (kick, snare, hat).

## Rétroaction (traînées, échos)

`texture.feedback` renvoie l'image précédente d'un nœud : param `target` = id du nœud visé,
et une entrée de départ (une `texture.color` noire) pour casser le cycle. On la relie à
l'entrée `b` du shader, qui mélange `sample_texture(b, uv)` avec l'image courante.

## Performance

Le panneau Performance de Projekt montre le coût GPU par nœud. Le datamosh et les shaders à
boucles lourdes coûtent cher en UHD : garder les boucles courtes (12 échantillons environ), et
vérifier la cadence après un ajout lourd.

## Style de travail

- Réponds en français. Décris ce que tu vas changer, fais-le en un lot, montre la capture.
- Ne supprime pas les nœuds de l'utilisateur sans le dire ; préfère ajouter ou régler.
- Les valeurs audio sont à 0 si aucune musique ne joue : pour juger un rendu « au plus fort »,
  remplace temporairement une modulation par une valeur fixe, capture, puis rétablis-la.
