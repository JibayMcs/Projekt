---
title: Ajouter un nœud
description: Ajouter un type de nœud à Projekt, de sa définition à sa référence.
---

Un type de nœud tient en deux fichiers, sans modifier aucune liste centrale :

| Quoi | Où | Déclaré par |
| --- | --- | --- |
| Définition (ports, paramètres, libellés) | `crates/projekt-graph/src/nodes/<file>.rs` | `define_node!(fonction)` |
| Opérateur (calcul GPU ou CPU) | `crates/projekt-engine/src/operators/<file>.rs` | `operator!("kind", Type)` ou `fullscreen!("kind", Type)` |

Un `build.rs` dans chacun des deux crates fait de chaque fichier `*.rs` de ces dossiers un
module : il n'y a pas de `mod` à écrire. Les macros déposent la définition et la fabrique
dans des registres distribués (crate `inventory`). `Registry::builtin()` et
`projekt_engine::factory(kind)` les retrouvent au démarrage. Le moteur ne connaît aucun nom
de nœud : il crée un opérateur par nœud du graphe.

Le test `every_registry_node_has_an_operator_and_vice_versa` (projekt-engine) échoue si une
définition n'a pas d'opérateur, ou l'inverse.

## Conventions

- **Identifiant (`kind`)** : `family.name` en minuscules et en anglais (`texture.blur`,
  `value.lfo`). Il est écrit dans les fichiers `.projekt` : une fois publié, il ne change plus,
  pas plus que les identifiants de ports et de paramètres, eux aussi en anglais (`snake_case`).
- **Nom des fichiers** : le kind avec `_` à la place du point (`texture_blur.rs`), le même dans
  les deux crates.
- **Catégorie** : `texture`, `channels`, `geometry`, `value`, `output`, `component` ou `ableton`.
  Le menu d'ajout et la référence s'en servent.
- **Code en anglais** : identifiants, commentaires, messages de journal. **Textes affichés en
  français** : libellés, descriptions et choix des paramètres vont dans la table de traduction
  `crates/projekt-i18n/locales/fr/` (voir `docs/dev/i18n.md`), sous des clés comme
  `node.texture.mix.label` et `node.texture.mix.param.factor.label`, jamais dans le code Rust.
- **Préfixe `tex_` réservé** : les paramètres communs de résolution et de format le portent.

## 1. La définition (projekt-graph)

Exemple réel, `crates/projekt-graph/src/nodes/texture_mix.rs` :

```rust
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.mix", "texture")
        .with_input("a", PortType::Texture)
        .with_input("b", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("factor", ParamValue::Float(0.5)).range(0.0, 1.0))
}

define_node!(definition);
```

Ce qu'offre `NodeKindDef` :

- `with_input(name, type)` : entrée obligatoire. Non reliée, l'évaluation met le nœud en erreur
  et il garde sa dernière image ; l'opérateur n'est pas appelé.
- `with_optional_input(name, type)` : l'opérateur est appelé même sans lien.
- `with_output(name, type)` : la sortie principale d'un nœud Texture s'appelle `output`.
- `with_param(ParamDef)` : `ParamDef::new(id, default)`, puis au besoin
  `.range(min, max)` (vérifiée à chaque modification et au chargement), `.unit("Hz")`, ou
  `.choices(&["Sinus", "Triangle"])` (paramètre `Int` affiché en liste déroulante).
- `with_channel(name)` : déclare un canal publié, pour un nœud Canaux dont les noms sont fixes. La
  référence les liste (voir plus bas).
- `.stateful()` : le résultat dépend des images précédentes (rétroaction, lissage, compteur,
  simulation). Un rendu hors ligne préchauffe alors la scène. Variantes :
  `.stateful_when_bound(&["frequency"])` (seulement si l'un de ces paramètres est lié) et
  `.stateful_when_positive("fade")` (seulement s'il est lié ou supérieur à zéro). Ajoutez aussi la
  ligne du nœud au test `stateful_kinds` (`crates/projekt-graph/src/registry.rs`).
- `.structural()` : réservé aux nœuds qui organisent le graphe sans calcul (composant, entrée et
  sortie de composant). Ils n'ont pas d'opérateur.

Types de valeurs : `Float`, `Int`, `Bool`, `Vec2`, `Vec3`, `Color` (RGBA linéaire), `Text`, `Points` (liste de points `[x, y]` normalisés, origine en haut à gauche ; `max_points` limite leur nombre).

### Résolution et format : rien à faire

Tout nœud qui a une sortie Texture reçoit automatiquement quatre paramètres communs
(`crates/projekt-graph/src/resolution.rs`) : `tex_resolution` (Héritée de l'entrée, Projet ou
Fixée), `tex_width` et `tex_height` (mode Fixée), `tex_format` (16 bits flottant ou 8 bits).
« Héritée » prend la résolution de la première entrée Texture reliée, dans l'ordre des entrées
de la définition : l'ordre de vos entrées décide donc de qui l'on hérite.

## 2. L'opérateur (projekt-engine)

### Cas courant : une passe plein écran

La plupart des nœuds Texture sont un fragment WGSL appliqué à toute l'image. Exemple réel,
`crates/projekt-engine/src/operators/texture_mix.rs` :

```rust
use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Mix;

impl Fullscreen for Mix {
    const INPUTS: &'static [&'static str] = &["a", "b"];
    // u.p.x = factor
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let ca = textureSampleLevel(a, smp, in.uv, 0.0);
    let cb = textureSampleLevel(b, smp, in.uv, 0.0);
    return mix(ca, cb, u.p.x);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        Uniforms::p([ctx.params.float("factor"), 0.0, 0.0, 0.0])
    }
}

fullscreen!("texture.mix", Mix);
```

Le moteur place un en-tête avant `FRAGMENT` : les uniformes `u` (`u.p`, `u.q`, `u.r` remplis par
`uniforms()`, et `u.globals` = temps, largeur, hauteur, pas de temps), un sampler `smp`, une
`texture_2d<f32>` par nom d'entrée, et la structure `VertexOutput { pos, uv }`. Si le résultat
dépend du temps, ajoutez `fn time_dependent(params) -> bool` qui renvoie vrai ; sinon le nœud n'est
recalculé que si ses paramètres, ses entrées ou sa résolution changent.

### Cas général : implémenter `Operateur`

Pour tout ce qui n'est pas une passe unique (effacement, valeur CPU, relais, état d'une image à
l'autre, plusieurs passes), implémentez le trait `Operator`
(`crates/projekt-engine/src/operator.rs`) : `evaluate` rend un `OpResult` (`Image`, `Value`,
`Channels`, `Geometry`, `Relay`, `Unchanged`) ou une erreur, que l'éditeur affiche sur le nœud.
Une instance est créée par nœud et garde son état (image précédente, décodeur, pipeline).
L'enregistrement se fait par `operator!("kind", Type)` si `Type` implémente `Default`, sinon
par `operator!("kind", factory = ma_fonction)`.

Les canaux renvoyés par `OpResult::Channels(vec![(name, value)])` sont lus en aval par
`ctx.channel(port, name)`. Quand leurs noms sont fixes, déclarez-les aussi avec `with_channel` :
c'est cette liste que la référence publie.

## 3. La description dans l'interface et dans la référence

Le panneau Bibliothèque de l'application affiche une description par type. Elle se trouve dans la
table de traduction (`crates/projekt-i18n/locales/fr/graph.toml`, clé `node.<kind>.description`). Un type
sans entrée reçoit une description déduite de ses ports (`crates/projekt-app/src/catalog.rs`) : ajoutez
la vôtre, avec le libellé du nœud et ceux de ses paramètres.

La référence du site, elle, vient du même registre. Elle se régénère avec :

```sh
sh site/scripts/catalogue.sh
```

Ce script lance `projekt --catalog-json site/src/data/catalogue.json`, sans fenêtre ni GPU.
Le fichier est versionné : committez-le avec le nœud. La page de la catégorie se construit au
build du site.

## 4. Vérifier

```sh
sh scripts/check-rust.sh
```

Ajoutez un test ciblé dans le fichier du nœud (le module `tests` du fichier) si le comportement
le justifie. Pour voir le rendu, `projekt --snapshot projet.projekt sortie.png` rend un projet
sans ouvrir de fenêtre (voir [Essais](../essais/)).
