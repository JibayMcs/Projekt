# Compute (`texture.compute`)

Équivalent du GLSL TOP en mode compute : un shader compute WGSL écrit par l'utilisateur, avec un
état conservé d'une image à l'autre. Code : `operators/texture_compute.rs` (préambule : constante
`PREAMBLE`), définition et code par défaut : `nodes/texture_compute.rs`.

## Contrat du code

Le code définit `fn compute(id: vec3<u32>)`. Il ne déclare ni point d'entrée ni ressource : le nœud
les ajoute **après** le code saisi, donc les lignes d'erreur sont celles de l'éditeur.

```wgsl
// Exécution « Éléments, puis pixels », 2 passages.
fn compute(id: vec3<u32>) {
    if (pass_index == 0u) {
        state[id.x].x += dt;
        return;
    }
    let column = id.x * count / u32(resolution.x);
    textureStore(output, id.xy, vec4<f32>(fract(state[column].x), 0.0, 0.0, 1.0));
}
```

| Nom | Type | Contenu |
|---|---|---|
| `output` | texture en écriture | image du nœud : `textureStore(output, id.xy, couleur)` |
| `state` | `array<vec4<f32>>`, lecture et écriture | tampon persistant de `count` éléments, à zéro au départ |
| `previous` | `texture_2d<f32>` | image de la fin de l'image précédente, noire transparente au départ |
| `a` à `d` | `texture_2d<f32>` | entrées (1 x 1 transparente si non reliée) |
| `smp`, `sample_texture(tex, uv)` | | échantillonneur linéaire et lecture filtrée |
| `channel(i)`, `channel_count` | `f32`, `u32` | valeurs de l'entrée `channels`, dans l'ordre des canaux ; 0 au-delà |
| `p1` à `p16`, `c1`, `c2` | `f32`, `vec4<f32>` | paramètres du nœud, comme `texture.shader` |
| `time`, `dt` | `f32` | temps et durée depuis l'image précédente, en secondes |
| `frame` | `u32` | images calculées depuis le départ, 0 à la première |
| `pass_index`, `pass_count` | `u32` | passage en cours, à partir de 0, et leur nombre |
| `resolution` | `vec2<f32>` | taille de la sortie en pixels |
| `count` | `u32` | nombre d'éléments de `state` |

- Un pixel que le code n'écrit pas garde sa valeur de l'image précédente.
- Les écritures dans `state` sont visibles par le passage suivant. Dans un même passage, l'ordre des
  threads est quelconque : ne pas lire un élément qu'un autre écrit. Pour un automate, garder deux
  moitiés de `state` et les alterner avec `frame`.
- `previous` n'est copiée que si le code contient ce mot.

## Réglages

- **Exécution** (`grid`) : ce que parcourt chaque passage.

  | Valeur | Passages | `id` |
  |---|---|---|
  | 0, par pixel | tous sur les pixels | `id.xy` |
  | 1, par élément | tous sur les éléments | `id.x`, de 0 à `count - 1` |
  | 2, pixels puis éléments (défaut) | le premier sur les pixels, les autres sur les éléments | estomper, puis dessiner des points |
  | 3, éléments puis pixels | le dernier sur les pixels, les autres sur les éléments | simuler, puis dessiner |

- **Éléments de l'état** (`count`) : plafonné à ce que la carte graphique accepte dans un tampon (16
  octets par élément, soit 8 388 608 éléments avec les limites WebGPU). Au-delà, le nœud porte un
  avertissement et utilise le maximum.
- **Passages par image** (`passes`) : 1 à 16.
- **Remise à zéro** (`reset`) : tant qu'il est vrai, l'état est à zéro et `frame` vaut 0.

## Vie de l'état

| Événement | `state`, `previous`, `frame` |
|---|---|
| changement de code, valide ou non | conservés |
| changement de paramètre, d'exécution ou de passages | conservés |
| code invalide | aucun passage, dernière image gardée, erreur sur le nœud |
| `count`, taille ou format de sortie modifiés | repartent de zéro |
| remise à zéro | repartent de zéro, même demandée pendant que le code est invalide |

Le nœud est marqué à état (`.stateful()`), donc préchauffé par `--snapshot` et `--export`. Il est
recalculé à chaque image, et aussi quand un réglage change en pause (avec `dt` à 0). Pour deux
exports identiques, le résultat ne doit pas dépendre de l'ordre des threads : le code par défaut
donne la même couleur à tous les points d'un même pixel.

## Erreurs

naga signale parfois dans le préambule une faute du code saisi : fonction `compute` absente,
mauvaise signature, accolade non fermée. `in_user_code` ramène ces erreurs à la dernière ligne du
code et rappelle le contrat.

## Protection et limites

- Les boucles passent par la [protection des shaders](shader-guard.md) : 16 384 itérations par
  thread **et par image**, partagées entre les passages (`compile_guarded_passes`). Avec 16
  passages, chacun a 1 024 itérations. Une boucle infinie coûte donc autant quel que soit le nombre
  de passages. Le partage se fait par puissance de deux : 3 passages comptent comme 4, et passer
  d'un palier à l'autre recompile le code.
- Pas de barrière ni de mémoire de groupe : `compute` est appelée après un test sur la position du
  thread, le flot n'est plus uniforme. Utiliser plusieurs passages.
- Pas d'opération atomique sur `state` (tampon de flottants) : deux threads qui ajoutent au même
  élément perdent des écritures.

## Éditeur et MCP

- La fenêtre de code utilise `Language::WgslCompute` : la coloration du WGSL, avec la complétion des
  noms du contrat.
- MCP : `create_shader` avec le langage `compute` ; contrat sous `compute_shader` dans
  `describe_capabilities`. Un nouveau nom du préambule s'ajoute à ces deux endroits
  (`WGSL_COMPUTE_PRELUDE` et `COMPUTE_HELP`).
