---
name: projekt-vj
description: Piloter Projekt (logiciel de visuels temps réel en nœuds, successeur de TouchDesigner orienté live Ableton) par son serveur MCP - lire et modifier le graphe, écrire des shaders WGSL, lier des paramètres à la musique (analyse audio, Ableton), vérifier par captures. À utiliser dès qu'on parle de Projekt, d'un fichier .projekt, de visuels, d'un clip ou de VJing avec les outils projekt.
---

# Projekt par MCP

Projekt est une application native (Rust, wgpu) : un graphe de nœuds (textures, 3D, vidéo,
canaux audio et Ableton) rendu en temps réel vers une sortie (`sortie.ecran`). Son serveur MCP
(`projekt`) donne à Claude le graphe ouvert dans la fenêtre de l'utilisateur. Tout ce que tu
modifies apparaît immédiatement chez lui et s'annule par Ctrl+Z.

## Méthode

1. **Lire avant d'agir** : `get_graph` (structure, ids), `describe_node` sur les nœuds utiles
   (paramètres, bornes, modulations, liens), `get_canaux` pour voir les valeurs audio en direct.
   `describe_capabilities` liste tous les types de nœuds et leurs paramètres : consulte-le avant
   d'ajouter un type que tu ne connais pas, ne devine pas les noms de paramètres.
2. **Modifier par lots** : `apply_commands` (atomique : tout ou rien, un seul Ctrl+Z) ou
   `set_params`. Préfère un lot cohérent à dix appels.
3. **Vérifier** : `get_errors` après chaque lot (erreur de compilation d'un shader, fichier
   manquant), puis `snapshot` (sortie ou `noeud`) pour **regarder** le résultat. Ne déclare
   jamais un rendu réussi sans capture.
4. **Annuler proprement** : `undo` n'annule que tes propres lots. Il refuse d'annuler un geste de
   l'utilisateur ; n'utilise `force` que s'il te le demande.
5. **Enregistrer** seulement sur demande (`save_project`). Ne pas écraser un autre fichier sans
   accord (`ecraser`).

## Commandes de `apply_commands`

```json
{"commandes": [
  {"op": "ajouter_noeud", "kind": "texture.shader", "ref": "fx", "nom": "Mon effet", "position": [600, 300], "params": {"code": "..."}},
  {"op": "relier", "de": {"noeud": 47, "port": "sortie"}, "vers": {"noeud": "fx", "port": "a"}},
  {"op": "regler_parametre", "noeud": "fx", "param": "p1", "valeur": 0.5},
  {"op": "lier_modulation", "noeud": "fx", "param": "p2", "source": 1, "canal": "basses", "echelle": 1.0, "decalage": 0.0}
]}
```

Autres ops : `supprimer_noeud`, `delier`, `delier_modulation`, `deplacer_noeud`,
`renommer_noeud`, `grouper`, `degrouper`, `exposer_parametre`, `masquer_parametre`. Un nœud se
désigne par son id ou par la `ref` créée plus haut dans le même lot.

Modulation : valeur du paramètre = `canal * echelle + decalage`. Une modulation remplace la
valeur réglée tant qu'elle est liée.

## Shaders WGSL (`texture.shader`)

Le paramètre `code` contient seulement des fonctions ; la fonction obligatoire est :

```wgsl
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { ... }
```

- `uv` dans [0, 1], `t` le temps en secondes (grand : éviter `t * k` non borné dans une
  rotation, utiliser `sin(t * k)`).
- Paramètres réglables ou modulables : `p1` à `p8` (f32), couleurs `c1`, `c2` (vec4).
- Entrées texture `a` et `b` : `echantillon(a, uv)` renvoie un vec4.
- `u.globales` = (temps, largeur, hauteur, dt) ; proportions : `u.globales.y / u.globales.z`.
  Pour une traînée indépendante de la cadence, utiliser `dt = u.globales.w`.
- `create_shader` crée le nœud et renvoie l'erreur de compilation éventuelle : corrige-la
  avant de continuer.
- Hors de l'image, échantillonner donne les bords étirés : multiplier par un masque `dedans`.

GLSL : `texture.glsl`, même principe.

## Canaux (sources de modulation)

| Nœud | Canaux |
| --- | --- |
| `audio.analyse` (source Périphérique ou Fichier, voir plus bas) | `basses`, `mediums`, `aigus`, `niveau`, `attaque_basses`, `attaque_mediums`, `attaque_aigus` |
| `audio.lecteur` (fichier mp3/wav/flac/ogg) | les mêmes, plus `playing`, `bpm`, `beats`, `beat`, `bar`, `pulse`, `position`, `duree` |
| `ableton.transport` (Projekt Link) | `playing`, `bpm`, `beats`, `beat`, `bar`, `pulse` |
| `ableton.niveau` | `rms`, `peak` |
| `ableton.notes` | `valeur`, `velocite`, `note` |

### `audio.analyse` : source et périphérique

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
- **Fichier** : paramètre `fichier` (chemin relatif au projet, mp3, wav, flac ou ogg), `lecture`
  (lecture ou pause), `boucle` (reprise en fin de fichier), `muet` (analyse seule, sans son). Sans
  `muet`, le fichier est joué sur la sortie par défaut (`device` n'est pas utilisé). Le transport
  (outil `transport`) ne vise que `audio.lecteur` : pour un fichier en source Fichier, régler
  `lecture` et `boucle` par `set_params`. Un fichier absent met le nœud en erreur (`get_errors`).
- Différence avec `audio.lecteur` : `audio.lecteur` n'a qu'une sortie choisie et publie aussi le
  transport (`bpm`, `beats`, `position`...). `audio.analyse` ne publie que les sept canaux
  d'analyse ci-dessus.

Lissage : paramètre `lissage` du nœud d'analyse (0.35 nerveux, 0.985 très lent, utile pour une
« montée » sur toute la durée du morceau). Les `attaque_*` sont des impulsions : parfaites pour
les à-coups (kick, snare, hat).

## Rétroaction (traînées, échos)

`texture.retroaction` renvoie l'image précédente d'un nœud : param `cible` = id du nœud visé,
et une entrée de départ (une `texture.couleur` noire) pour casser le cycle. On la relie à
l'entrée `b` du shader, qui mélange `echantillon(b, uv)` avec l'image courante.

## Performance

Le panneau Performance de Projekt montre le coût GPU par nœud. Le datamosh et les shaders à
boucles lourdes coûtent cher en UHD : garder les boucles courtes (12 échantillons environ), et
vérifier la cadence après un ajout lourd.

## Style de travail

- Réponds en français. Décris ce que tu vas changer, fais-le en un lot, montre la capture.
- Ne supprime pas les nœuds de l'utilisateur sans le dire ; préfère ajouter ou régler.
- Les valeurs audio sont à 0 si aucune musique ne joue : pour juger un rendu « au plus fort »,
  remplace temporairement une modulation par une valeur fixe, capture, puis rétablis-la.
