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

### `audio.analysis` : source et périphérique

Paramètre `source` : `0` = Périphérique (défaut des projets existants), `1` = Fichier.

- **Périphérique** : paramètre `device`, texte exact du périphérique. Valeurs :
  - `sortie système` : le son joué par la machine (sortie par défaut de Windows) ;
  - `sortie : <nom>` : une sortie précise, captée en loopback (ce qui est joué sur cette sortie).
    C'est le cas d'une **carte son externe** : quand la musique sort par la carte et que la sortie
    par défaut est autre chose, régler `device` sur `sortie : <nom de la carte>`. Le nœud écoute,
    il n'envoie pas le son vers la carte : c'est le lecteur qui doit jouer sur cette carte ;
  - vide : l'entrée par défaut (micro, entrée de carte son).
  - Le MCP ne liste pas les sorties de la machine : utiliser le nom affiché dans la liste « Son à
    analyser » de l'application, ou le demander à l'utilisateur. Un nom absent donne
    « (indisponible) » et une erreur sur le nœud.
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
