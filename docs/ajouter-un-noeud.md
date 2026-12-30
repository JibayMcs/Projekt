# Ajouter un nœud

Un type de nœud tient en deux fichiers, sans modifier aucune liste centrale :

| Quoi | Où | Déclaré par |
|---|---|---|
| Définition (ports, paramètres, libellés) | `crates/projekt-graph/src/nodes/<fichier>.rs` | `define_node!(fonction)` |
| Opérateur (calcul GPU ou CPU) | `crates/projekt-engine/src/operators/<fichier>.rs` | `operator!("kind", Type)` ou `fullscreen!("kind", Type)` |

Comment ça marche :

- un `build.rs` dans chacun des deux crates fait de chaque fichier `*.rs` de ces dossiers un
  module : il n'y a pas de ligne `mod ...;` à ajouter ;
- les macros `define_node!` et `operator!` déposent la définition et la fabrique dans des
  registres distribués (crate `inventory`, qui marche sous Linux et sous Windows gnu) ;
  `Registry::builtin()` et `projekt_engine::factory(kind)` les retrouvent au démarrage ;
- le moteur (`Engine::evaluate`) ne connaît aucun nom de nœud : il crée une instance de
  l'opérateur par nœud du graphe et l'appelle quand le nœud doit être recalculé.

Ne touchez donc ni à `registry.rs`, ni à `lib.rs`, ni à `tests.rs` pour ajouter un nœud
(seule exception : les [nœuds qui envoient](#nœuds-qui-envoient)).
Le test `every_registry_node_has_an_operator_and_vice_versa` (projekt-engine) échoue si
une définition n'a pas d'opérateur, ou l'inverse.

## Conventions

- **Identifiant (`kind`)** : `famille.nom` en minuscules sans accents (`texture.blur`,
  `value.lfo`). Il est écrit dans les fichiers `*.projekt` : une fois publié, il ne change
  plus, pas plus que les identifiants de ports et de paramètres.
- **Nom des fichiers** : le kind avec `_` à la place du point (`texture_blur.rs`), le même
  dans les deux crates. Lettres, chiffres et `_` seulement (le `build.rs` le vérifie).
- **Catégorie** : `Texture`, `Canaux`, `Geometrie`, `Valeur`, `Sortie` ou `Ableton` (le menu
  d'ajout et la recherche s'en servent). La catégorie `Ableton` regroupe les nœuds `ableton.*`,
  de type `Canaux`, qui lisent l'état Ableton de l'image (voir plus bas).
- **Textes** en français (libellés, commentaires, messages d'erreur), sans tiret cadratin ni
  demi-cadratin.
- **Préfixe `tex_` réservé** : les paramètres communs de résolution et de format le portent
  (voir plus bas) ; un test refuse un paramètre propre qui l'utiliserait.

## 1. La définition (projekt-graph)

Exemple réel, `crates/projekt-graph/src/nodes/texture_mix.rs` :

```rust
//! Mélange de deux textures.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.mix", "Mélange", "Texture")
        .with_input("a", PortType::Texture)
        .with_input("b", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("factor", "Facteur", ParamValue::Float(0.5)).range(0.0, 1.0))
}

define_node!(definition);
```

Ce qu'offre `NodeKindDef` :

- `with_input(nom, type)` : entrée obligatoire. Non reliée, l'édition l'accepte mais
  l'évaluation met le nœud en erreur (« entrée non reliée : ... ») et il garde sa dernière
  image ; l'opérateur n'est pas appelé ;
- `with_optional_input(nom, type)` : l'opérateur est appelé même sans lien (une entrée
  Texture non reliée vaut alors une texture vide 1x1 transparente) ;
- `with_output(nom, type)` : la sortie principale d'un nœud Texture s'appelle `output` ;
- `with_param(ParamDef)` : `ParamDef::new(id, libelle, defaut)` puis, au besoin,
  `.range(min, max)` (vérifiée à chaque modification et au chargement), `.unit("Hz")`,
  `.choices(&["Sinus", "Triangle"])` (paramètre `Int` affiché en liste déroulante, plage
  fixée de 0 au nombre de choix moins 1).

Types de valeurs : `Float`, `Int`, `Bool`, `Vec2`, `Vec3`, `Color` (RGBA linéaire), `Points` (liste de points `[x, y]` normalisés, origine en haut à gauche ; `max_points` limite leur nombre),
`Text`.

### Nœud à état : `.stateful()`

Si le résultat dépend des images précédentes (rétroaction, lissage, compteur, simulation), la
définition le dit : un rendu hors ligne (`--snapshot`, `--export`) préchauffe alors la scène.
Rien à ajouter ailleurs dans l'application.

- `.stateful()` : toujours ;
- `.stateful_when_bound(&["frequency"])` : seulement si l'un de ces paramètres est lié ;
- `.stateful_when_positive("fade")` : seulement si le paramètre est lié ou supérieur à zéro.

Ajoutez aussi la ligne du nœud au test `stateful_kinds` (`crates/projekt-graph/src/registry.rs`).

`.structural()` est réservé aux nœuds qui organisent le graphe sans calcul (composant,
entrée et sortie de composant) : ils n'ont pas d'opérateur et ne sont jamais évalués.

### Résolution et format : rien à faire

Tout nœud qui a une sortie Texture reçoit automatiquement, à l'enregistrement, quatre
paramètres communs (`crates/projekt-graph/src/resolution.rs`) :

| Paramètre | Rôle | Défaut |
|---|---|---|
| `tex_resolution` | Héritée de l'entrée / Projet / Fixée | Héritée |
| `tex_width`, `tex_height` | Taille en mode Fixée (1 à 8192) | 1920 x 1080 |
| `tex_format` | RGBA 16 bits flottant / RGBA 8 bits | 16 bits flottant |

« Héritée » prend la résolution de la première entrée Texture **reliée**, dans l'ordre des
entrées de la définition ; sans entrée reliée, c'est la résolution du projet
(`Graph::resolution()`, réglable par `Command::SetResolution`, 1920 x 1080 pour un nouveau
projet, 1280 x 720 pour les fichiers d'avant le réglage). Le format n'est pas hérité. Le
moteur alloue la texture de sortie à cette taille et à ce format avant d'appeler
l'opérateur : l'ordre des entrées de votre définition décide donc de qui l'on hérite.

## 2. L'opérateur (projekt-engine)

### Cas courant : une passe plein écran

La plupart des nœuds Texture sont un fragment WGSL appliqué à toute l'image. Exemple réel,
`crates/projekt-engine/src/operators/texture_mix.rs` :

```rust
//! `texture.mix`: linear mix of `a` and `b` (fullscreen operator).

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

Le moteur place avant `FRAGMENT` un en-tête (`projekt_engine::header`) qui déclare :

- `u` : les uniformes, quatre `vec4<f32>` : `u.p`, `u.q`, `u.r` (libres, remplis par
  `uniforms()`) et `u.globals` = (temps en secondes, largeur, hauteur, dt), rempli par le
  moteur ; `dt` est le temps écoulé depuis le calcul précédent du nœud, en secondes (voir « Pas de temps (dt) » ci-dessous) ;
- `smp` : un sampler linéaire ;
- une `texture_2d<f32>` par nom de `INPUTS`, **nommée comme le port** (`a`, `b`, `input`...) ;
- `VertexOutput { pos, uv }` (origine de `uv` en haut à gauche) et le sommet `vs`.

Le fragment définit `fn fs(in: VertexOutput) -> @location(0) vec4<f32>`. Le pipeline est
compilé une fois par format de sortie et partagé par tous les nœuds du même type. Si le
résultat dépend du temps, ajoutez :

```rust
    fn time_dependent(params: &Params<'_>) -> bool {
        params.float("speed") != 0.0   // real example: texture_noise.rs
    }
```

Sinon le nœud n'est recalculé que si ses paramètres, ses entrées ou sa résolution changent.

### Cas général : implémenter `Operator`

Pour tout ce qui n'est pas une passe unique (effacement, valeur CPU, relais, shader compilé
à partir d'un paramètre, plusieurs passes, état d'une image à l'autre), implémentez le trait
`Operator` (`crates/projekt-engine/src/operator.rs`) :

```rust
pub trait Operator {
    fn prepare(&mut self, _device: &wgpu::Device) {}               // once, at creation
    fn time_dependent(&self, _params: &Params<'_>) -> bool { false } // result follows time?
    fn animated_preview(&self, _params: &Params<'_>) -> bool { false } // only the shown image moves?
    fn external_signature(&self, _params: &Params<'_>, _folder: Option<&Path>) -> u64 { 0 } // file date...
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String>;
}
```

`time_dependent` ne vaut `true` que si le **résultat** change avec le temps : le nœud est alors
recalculé à chaque image, même quand il n'est qu'une dépendance (d'un rendu 3D, d'un export). Un
nœud dont seule l'image affichée bouge (l'aperçu tournant d'un nœud Géométrie) répond `false` et
`animated_preview` vrai : le moteur ne le redessine à chaque instant que s'il est regardé (cible
de `Engine::evaluate`, comme un aperçu à l'écran ou une lecture MCP, ou texture lue par un autre
nœud) ; `Context::preview_watched()` dit à l'opérateur s'il peut sauter ce dessin. Un fichier lu
par le nœud entre dans `external_signature`, à travers `files::stamp` (au plus une vérification
système par demi-seconde et par fichier, pas un appel par image).

Une instance est créée **par nœud** et vit tant que le nœud existe (et garde son type) :
ses champs sont l'état persistant du nœud (image précédente pour la rétroaction, décodeur
vidéo, pipeline compilé...). L'enregistrement : `operator!("kind", Type)` si
`Type: Default`, sinon `operator!("kind", factory = my_function)` avec
`fn my_function() -> Box<dyn Operator>`.

`evaluate` rend :

- `Ok(OpResult::Image)` : la texture de sortie a été dessinée ;
- `Ok(OpResult::Value(v))` : valeur scalaire d'un nœud Valeur (canal `value`, lu en aval
  par `ctx.value(port)`, et par `Engine::value`) ;
- `Ok(OpResult::Channels(vec![(name, v), ...]))` : canaux nommés d'un nœud Canaux (lus en aval
  par `ctx.channels(port)` et `ctx.channel(port, name)`, et par `Engine::channels`) ;
- `Ok(OpResult::ChannelsAndImage(vec![...]))` : canaux nommés **et** texture de sortie déjà
  dessinée (voir « Canaux et texture sur un même nœud » ci-dessous) ;
- `Ok(OpResult::Relay(port))` : le nœud montre la texture de cette entrée (`output.screen`) ;
- `Ok(OpResult::Unchanged)` : rien de neuf, les dépendants ne sont pas recalculés ;
- `Err(message)` : erreur portée par le nœud (`Engine::error`, affichée dans l'éditeur),
  le rendu continue et le nœud garde sa dernière image valide (transparente s'il n'en a
  jamais eu).

### Canaux et texture sur un même nœud

Un nœud peut publier des canaux et une image, comme les sources de mains
(`channels.leap_motion`, `channels.hand_tracking` : sortie `output` en canaux, sortie
`skeleton` en texture). Il faut :

- dans la définition, la sortie Canaux d'abord, puis une sortie Texture : le moteur alloue la
  texture du nœud dès qu'une sortie est une Texture (le nœud reçoit donc aussi les paramètres
  de résolution et de format) ;
- dans l'opérateur, dessiner dans `ctx.output_texture()?`, la rendre sous le nom du port par
  `secondary_textures()` (toute sortie autre que la première passe par là), et renvoyer
  `OpResult::ChannelsAndImage(canaux)`. Avec `OpResult::Channels`, le moteur effacerait une
  texture fraîchement allouée après le dessin.

Pour une nouvelle source de mains, rien de tout cela n'est à écrire : implémentez
`projekt_engine::hands::HandSource` (des images de mains dans le cube unité brut, voir la
documentation du module `hands`), déclarez `operator!("channels.x", HandSourceNode<X>)` et
construisez la définition avec `projekt_graph::hands::source_node`.

### Nœuds qui envoient

Un nœud qui envoie quelque chose hors de Projekt (image, fichier, MIDI) et qui ne tire aucune
sortie écran doit figurer dans `SENDING_KINDS` (`crates/projekt-app/src/share_input.rs`) :
sinon l'application ne l'évalue que lorsque son aperçu est animé.

Le `Context` donne :

| Champ / méthode | Rôle |
|---|---|
| `device`, `queue`, `encoder` | wgpu ; l'encodeur est soumis une fois tous les nœuds encodés |
| `params` | `float`, `int`, `bool`, `vec2`, `vec3`, `color`, `text`, `value` (défaut du registre si absent) |
| `time`, `dt`, `node`, `project_resolution` | temps en secondes, pas de temps (secondes depuis le calcul précédent du nœud), identifiant du nœud, résolution du projet |
| `output_texture()` / `output` | texture de sortie (`NodeTexture` : `texture`, `view`, `width`, `height`, `format`) |
| `output_format()` | format wgpu de la sortie, à donner aux pipelines |
| `texture(port)`, `view_or_empty(port)`, `value(port)`, `input(port)` | ce qui arrive sur les entrées |
| `pipeline(key, inputs, source)` | pipeline plein écran en cache (par clé et format de sortie) |
| `draw(pipeline, target, uniforms, textures)` | une passe plein écran dans `target` |
| `clear(target, color)` | efface une cible |
| `create_texture(w, h, format)` | texture de travail, à garder dans l'état de l'opérateur |
| `sampler()` | sampler linéaire partagé |
| `ableton` | état Ableton de l'image (`LinkSnapshot`, voir plus bas), `None` sans Projekt Link |

Exemple réel, le plus court (`operators/texture_color.rs`) :

```rust
use crate::{Context, Operator, OpResult, operator};

#[derive(Default)]
struct Color;

impl Operator for Color {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let c = ctx.params.color("color");
        ctx.clear(&output.view, c);
        Ok(OpResult::Image)
    }
}

operator!("texture.color", Color);
```

Autres exemples réels : `value_lfo.rs` (valeur CPU, temporel), `output_screen.rs` (relais),
`texture_shader.rs` (pipeline compilé à partir d'un paramètre, erreur de compilation
portée par le nœud, état propre au nœud).

### Plusieurs passes (ex. un flou séparable)

Croquis, avec les mêmes briques que `FullscreenOperator` (`fullscreen.rs`) :

```rust
use crate::{Context, Operator, OpResult, NodeTexture, Uniforms, header, operator};

const FRAGMENT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p.xy = step of one texel in the blur direction
    var c = vec4<f32>(0.0);
    for (var i = -4; i <= 4; i++) {
        c += textureSampleLevel(input, smp, in.uv + f32(i) * u.p.xy, 0.0);
    }
    return c / 9.0;
}
"#;

#[derive(Default)]
struct Blur {
    /// Intermediate texture, kept from one frame to the next.
    work: Option<NodeTexture>,
}

impl Operator for Blur {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let pipeline = ctx.pipeline("texture.blur", &["input"], || format!("{}{}", header(&["input"]), FRAGMENT))?;
        let same = |t: &NodeTexture| (t.width, t.height, t.format) == (output.width, output.height, output.format);
        if !self.work.as_ref().is_some_and(same) {
            self.work = Some(ctx.create_texture(output.width, output.height, output.format));
        }
        let work = self.work.as_ref().unwrap();
        let radius = ctx.params.float("radius");
        let input = ctx.view_or_empty("input");
        let h = Uniforms::p([radius / output.width as f32, 0.0, 0.0, 0.0]);
        ctx.draw(&pipeline, &work.view, &h, &[&input]);
        let v = Uniforms::p([0.0, radius / output.height as f32, 0.0, 0.0]);
        ctx.draw(&pipeline, &output.view, &v, &[&work.view]);
        Ok(OpResult::Image)
    }
}

operator!("texture.blur", Blur);
```

Chaque appel à `draw` a son propre tampon d'uniformes : les passes d'une même image
gardent chacune leurs valeurs. Pour une rétroaction, gardez de même une texture dans
l'opérateur et copiez-y la sortie en fin d'évaluation
(`ctx.encoder.copy_texture_to_texture(...)` ; les textures de nœud et de travail ont
l'usage `COPY_SRC`, ajoutez `COPY_DST` si vous créez la vôtre à la main).

### Lire un autre nœud : la rétroaction sans cycle

Le graphe interdit les cycles ; une rétroaction (`texture.feedback`) n'en crée pas. Elle
a une entrée normale et un paramètre `target` (identifiant d'un nœud, choisi dans une liste
de l'éditeur), qui n'est **pas** un lien : l'évaluation ne le voit pas comme une dépendance.

Les nœuds sont évalués dans l'ordre topologique des liens. Si la cible est en aval de la
rétroaction (chaîne classique : rétroaction, transformation, composite avec une source,
cible = composite), elle n'est pas encore évaluée quand la rétroaction l'est, et sa texture
contient donc encore l'image n-1. Le moteur le dit aux opérateurs :

- `ctx.pending(id)` : le nœud `id` sera évalué plus tard pendant cette image ;
- `ctx.previous_texture(id)` : sa texture (image n-1), seulement dans ce cas ;
- `ctx.node_texture(id)` : sa texture actuelle s'il est déjà évalué.

Quand la cible est déjà évaluée (en amont), ou sans cible, l'opérateur garde dans son état
une copie de la source (cible, sinon entrée) et la rend à l'image suivante. La première
image est l'entrée. Un nœud qui n'est pas dans l'évaluation (non relié à une sortie
demandée) est ignoré : la cible doit mener à la sortie. `--snapshot` évalue 30 images avant
de lire le résultat, pour que ces états s'établissent (voir `tests/fixtures/retroaction.projekt`).

### Compute et 3D : passes avancées

Pour les nœuds qui calculent sur le GPU (particules, simulation, nuages de points, scène 3D),
le moteur offre trois outils en plus des passes plein écran. Tout est dans le contexte
(`ctx.compute_pipeline`, `ctx.compute`, `ctx.pipeline_3d`, `ctx.draw_3d`) ; les
ressources d'un shader sont dans le groupe 0, au `@binding(n)` égal à la position de la
liaison dans la liste (`BindingKind` à la création du pipeline, `Binding` à chaque passe).

| Liaison | WGSL |
|---|---|
| `Uniform(&[u8])` | `var<uniform> x: T;` (octets copiés à chaque passe, `bytemuck::bytes_of`) |
| `Texture` / `FilterableTexture` | `var t: texture_2d<f32>;` (lue par `textureLoad`, ou `textureSample` si filtrable) |
| `Sampler` | `var s: sampler;` (`ctx.sampler()`) |
| `Storage { read_only }` | `var<storage, read>` ou `var<storage, read_write> x: array<T>;` |
| `StorageTexture(format)` | `var t: texture_storage_2d<rgba8unorm, write>;` (écriture seule) |

Les textures de nœud (`ctx.output`, `ctx.create_texture`) acceptent déjà `StorageTexture`,
dans leurs formats `Rgba8` et `Rgba16Float`.

**Passe compute.** Le pipeline est mis en cache par clé (une clé qui dépend d'un code
utilisateur doit en contenir une empreinte) ; une erreur de compilation est rendue en `Err`
et portée par le nœud, comme pour `texture.shader`.

```rust
const FILL: &str = r#"
@group(0) @binding(0) var output: texture_storage_2d<rgba16float, write>;
@group(0) @binding(1) var<uniform> u: vec4<f32>;
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let dim = textureDimensions(output);
    if id.x >= dim.x || id.y >= dim.y { return; }
    textureStore(output, vec2<i32>(id.xy), vec4<f32>(vec2<f32>(id.xy) / vec2<f32>(dim), u.x, 1.0));
}
"#;

fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
    let output = ctx.output_texture()?;
    let pipeline = ctx.compute_pipeline(
        "texture.example.fill",
        "main",
        &[BindingKind::StorageTexture(wgpu::TextureFormat::Rgba16Float), BindingKind::Uniform],
        || FILL.to_string(),
    )?;
    let u = [ctx.params.float("value"), 0.0, 0.0, 0.0];
    ctx.compute(
        &pipeline,
        &[Binding::StorageTexture(&output.view), Binding::Uniform(bytemuck::bytes_of(&u))],
        [output.width.div_ceil(8), output.height.div_ceil(8), 1],
    );
    Ok(OpResult::Image)
}
```

(Le format de la `StorageTexture` du pipeline doit être celui de la texture liée : pour
suivre `ctx.output_format()`, mettre le format dans la clé.) Un tampon de stockage ou une
texture lue par un autre pipeline compute se lie de la même façon : `Binding::Storage(&buffer)`,
`Binding::Texture(&texture.view)`. Le test `compute::tests` écrit une texture puis la relit.

**État GPU persistant.** `GpuState`, à mettre dans les champs de l'opérateur, garde des
ressources nommées d'une image à l'autre et les recrée (à zéro) quand leur taille change ;
le booléen rendu dit si la ressource vient d'être créée (donc à initialiser) :

```rust
#[derive(Default)]
struct Particles { state: GpuState }

// in evaluate:
let (buffer, fresh) = self.state.storage_buffer(ctx.device, "particles", n * 32);
let (history, _) = self.state.history_texture(ctx.device, "trails", w, h, output.format);
// history.previous(): frame n-1, history.write(): to write, then history.swap().
```

`storage_buffer` sert aussi de tampon de sommets ou d'indices (`VERTEX` et `INDEX` inclus) :
un compute peut écrire des positions qu'une passe 3D dessine ensuite.

**Rendu 3D.** `Render3dConfig` décrit le pipeline : format de la cible, topologie
(`PointList`, `LineList`, `TriangleList`...), profondeur, culling, tampons de sommets /
d'instances (`VertexLayout`, `@location` numérotés à la suite) et liaisons. Le shader
définit `vs` et `fs`. `Camera` fournit `view()`, `projection()` et `view_projection()` (matrices
en colonnes, profondeur 0..1), et `Camera::orbit(center, distance, azimuth, elevation, fov,
aspect)` place la caméra autour d'un point (angles et champ de vision en degrés).

```rust
const TRIANGLES: &str = r#"
struct U { vp: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct S { @builtin(position) pos: vec4<f32>, @location(0) c: vec3<f32> };
@vertex fn vs(@location(0) p: vec3<f32>, @location(1) c: vec3<f32>) -> S {
    return S(u.vp * vec4<f32>(p, 1.0), c);
}
@fragment fn fs(in: S) -> @location(0) vec4<f32> { return vec4<f32>(in.c, 1.0); }
"#;

let mut config = Render3dConfig::new(ctx.output_format()); // triangles, depth enabled
config.bindings = vec![BindingKind::Uniform];
config.layouts = vec![VertexLayout {
    step: wgpu::VertexStepMode::Vertex,
    stride: 24,
    attributes: vec![(wgpu::VertexFormat::Float32x3, 0), (wgpu::VertexFormat::Float32x3, 12)],
}];
let pipeline = ctx.pipeline_3d("texture.example.triangles", &config, || TRIANGLES.to_string())?;
let (depth, _) = self.state.depth(ctx.device, "depth", output.width, output.height);
let camera = Camera::orbit([0.0; 3], 4.0, ctx.time * 20.0, 20.0, 60.0, output.width as f32 / output.height as f32);
ctx.draw_3d(
    &pipeline,
    &Target3d { color: &output.view, depth: Some(&depth.view), background: [0.0, 0.0, 0.0, 1.0] },
    &[Binding::Uniform(bytemuck::bytes_of(&camera.view_projection()))],
    &Draw { vertices: &[&vertex_buffer], indices: None, vertex_count: 3, instance_count: 1 },
);
```

Le test `render3d::tests` dessine ainsi un triangle instancié avec profondeur et caméra
perspective. Ces nœuds sont à déclarer `time_dependent` s'ils animent la caméra ou la simulation.

**Nœuds shader.** `texture.shader` et `texture.glsl` exposent huit paramètres `p1`..`p8` et deux
couleurs `c1`, `c2` (vec4) au code utilisateur ; `p1`..`p4` sont inchangés, les anciens projets
s'ouvrent donc tels quels (`p5`..`p8` valent 0, `c1` et `c2` blanc). Côté uniformes :
`u.p` = p1..p4, `u.r` = p5..p8, `u.s` = c1, `u.t` = c2.

### Nœuds Géométrie (port `Geometrie`)

Un port `Geometrie` porte une `Geometry` (`crates/projekt-engine/src/geometry.rs`) : un
`Mesh` partagé par `Rc` (sommets position / normale / uv sur 32 octets, indices `u32`,
texture éventuelle) et une liste d'`Instance` (matrice 4x4 en colonnes et couleur, 80 octets).
Les tampons GPU (sommets, indices, arêtes, instances, texture) sont créés à la première demande
et réutilisés par tous les nœuds qui dessinent la même géométrie : une Transformation 3D ou des
Instances ne copient jamais les sommets. Repère main droite, Y vers le haut, faces avant
anti-horaires, origine des `uv` en haut à gauche, couture dédoublée (pas de saut d'`uv`).

| Nœud | Rôle |
|---|---|
| `geometry.sphere`, `plane`, `cube`, `torus`, `cylinder` | primitives (subdivisions réglables) |
| `geometry.transform` | position, rotation (degrés, X puis Y puis Z), échelle ; tous les paramètres sont des `Float` modulables |
| `geometry.instances` | copies sur une grille, un cercle, une sphère, au hasard, ou en orbites (rayon, pas de rayon, vitesse, loi de Képler, inclinaison par copie, mouvement pendule) |
| `geometry.merge` | réunit jusqu'à 4 géométries en un maillage (instances cuites, couleurs perdues) |
| `geometry.import_gltf` | `.gltf` / `.glb` : scène par défaut cuite, primitives triangulaires, facteur et texture de couleur de base, filtres par nom de maillage et de matériau (avec émission), rechargé à chaud |

Ces nœuds ont une sortie `output` (Geometrie) et une sortie `preview` (Texture, 256 x 256 en
8 bits par défaut, réglable par les paramètres `tex_*`) : l'éditeur montre l'aperçu sur le nœud
comme pour un nœud Texture. Le paramètre `preview_mode` choisit ombré ou fil de fer ; la caméra
tourne et se cadre sur la sphère englobante de toutes les instances.

**Ajouter un nœud Géométrie** : en plus des deux fichiers habituels, la définition appelle
`with_preview(new_node("geometry.x", "Nom"))` (`nodes/geometry_common.rs`) et l'opérateur
n'implémente que `Producer` (`operators/geometry_common.rs`) :

```rust
#[derive(Default)]
struct My;
impl Producer for My {
    const INPUTS: &'static [&'static str] = &["input"];   // Geometry ports, compared with Rc::ptr_eq
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> { /* ctx.geometry("input") */ }
    fn key(&self, ctx: &Context<'_>) -> u64 { 0 }          // forces a recompute (time...)
    fn time_dependent(&self, _params: &Params<'_>) -> bool { false } // true if `key` follows time
    fn external_signature(&self, _params: &Params<'_>, _folder: Option<&Path>) -> u64 { 0 } // files::stamp
}
operator!("geometry.x", GeometryNode<My>);
```

`GeometryNode` n'est évalué que si ses paramètres, ses entrées, ses fichiers
(`external_signature`) ou, pour un nœud `time_dependent`, le temps changent ; il ne recalcule la
géométrie que si les paramètres (`Params::fingerprint`), les entrées, `key` ou
`external_signature` ont changé, et rend alors `OpResult::Geometry` (les nœuds en aval sont
recalculés) ; sinon il ne fait que redessiner l'aperçu en rotation (`OpResult::Unchanged`).
L'aperçu tournant n'est redessiné à chaque image que tant qu'il est regardé : une géométrie
statique en amont d'un rendu 3D n'est plus recalculée d'une image à l'autre.
Les tests lisent la géométrie avec `Engine::geometry(node)` et l'aperçu avec `read_rgba8`.

### Lire l'état Ableton (nœuds `ableton.*`)

`Context::ableton` donne l'instantané Ableton de l'image (`projekt_link::LinkSnapshot`, tiré
du plugin Projekt Link) : `transport()`, `position()`, `beat()`, `bar()`, `pulse(relache)`,
`slot(n)`, `note(slot, note, attaque, relache)`, `hit(...)`, `macro_value(slot, i)`,
`level_rms(slot)`, `level_peak(slot)`, `present(slot)`. Il est optionnel : `None` en headless
ou en test, et les nœuds rendent alors des valeurs neutres (0, `ableton.notes` note -1).

L'application (ou un test) le fournit au moteur avant l'évaluation :

```rust
e.set_ableton(Some(etat));   // Option<LinkSnapshot> ; None pour revenir aux valeurs neutres
```

Un état simulé se construit avec les messages OSC du plugin, sans réseau ni Live :
`LinkState::apply(&Incoming::Event(Event::Note { .. }), instant)` puis
`LinkSnapshot { state, at }` (voir `simulated_ableton` dans `src/tests.rs`). Les nœuds `ableton.*`
sont temporels : un nouvel état est pris en compte même si le temps de l'évaluation ne change pas.

### Pas de temps (dt) : ne pas compter les images

Le moteur évalue une fois par image affichée, à la cadence de l'interface (60, 144 i/s...). Un
effet qui avance « d'un pas par image » change donc de rendu selon la cadence. Règle : un effet
qui évolue dans le temps doit utiliser le temps écoulé, pas le nombre d'images.

- `ctx.dt` (Rust) et `u.globals.w` (WGSL) = secondes écoulées depuis le calcul précédent du
  nœud, bornées à 1 s (un retour en arrière du temps donne 0). Premier calcul : 0. Le pas est
  propre à chaque nœud : un nœud évalué moins souvent (aperçu animé à 30 i/s) reçoit le temps
  écoulé depuis son propre dernier calcul et avance à la même vitesse qu'en sortie.
- En GLSL, `iDt` est défini comme `u.globals.w`.
- Dans un shader utilisateur, une décroissance par image à 60 i/s devient
  `decroissance = pow(d, dt * 60.0)` : `d` est le facteur voulu pour une image à 60 i/s, et
  le rendu reste le même à 144 i/s.
- Les nœuds temporels intégrés l'utilisent : `channels.smoothing` (constantes de temps en
  secondes), `texture.particles` (dt borné à 0,1 s), `texture.datamosh` (taux `freeze` et
  `injection` ramenés à la durée : `1 - (1 - x)^(dt * 60)`). Un test vérifie que
  `channels.smoothing` donne la même valeur à 60 et à 144 i/s (`same_result_at_30_60_and_144_frames_per_second`).
- Shaders utilisateurs (`texture.shader`, GLSL, WGSL) : tout ce qui s'accumule d'une image à
  l'autre (traînée, décroissance, intégration d'une vitesse) doit employer `u.globals.w` (dt,
  `iDt` en GLSL), jamais un pas fixe par image : `mix(a, b, 1.0 - pow(1.0 - x, dt * 60.0))` ou
  `a * exp(-dt / duree)`. Sinon le rendu change avec la cadence (30, 60, 144 i/s).
- `texture.feedback` : avec « Persistance (secondes) » > 0, l'image précédente est
  multipliée par `exp(-dt / persistance)` ; une traînée dure alors le même temps à toute
  cadence (test `persistence_gives_the_same_trail_at_30_and_60_fps`). Les
  nœuds en aval ne doivent plus atténuer par image (composite « Éclaircir » ou « Addition »
  à opacité 1, pas de `texture.levels` dans la boucle). À 0 (défaut, anciens projets), aucune
  atténuation : la traînée dépend de l'opacité des nœuds en aval, donc du nombre d'images.

## 3. Les tests

Écrivez les tests du nœud **dans le fichier de son opérateur** (aucun fichier partagé à
modifier). Les aides de `crates/projekt-engine/src/tests.rs` sont accessibles par
`use crate::tests::*;` : `engine()` (moteur sans fenêtre, résolution du projet imposée à
64 x 36, `None` si `PROJEKT_NO_GPU=1`), `add_node`, `param`, `int`, `link`,
`unlink`, `approx_eq`. Exemple réel, à la fin de `operators/texture_mix.rs` :

```rust
#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn mix_at_one_half() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let a = add_node(&mut g, "texture.color");
        let b = add_node(&mut g, "texture.color");
        param(&mut g, a, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, b, "color", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        let m = add_node(&mut g, "texture.mix");
        link(&mut g, a, m, "a");
        link(&mut g, b, m, "b");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        let img = e.read_rgba8(m).unwrap();
        for p in img.pixels() {
            assert!(approx_eq(p.0[0], 128) && p.0[1] == 0 && approx_eq(p.0[2], 128) && p.0[3] == 255, "{:?}", p.0);
        }
    }
}
```

`Engine::read_rgba8(noeud)` lit la texture d'un nœud (16 bits flottant ou 8 bits) en RGBA8 ;
`Engine::size`, `Engine::format`, `Engine::error`, `Engine::value` et le rapport
d'`evaluate` (`recomputed`, `reused`) permettent de vérifier le reste. Un test de
définition seule (sans GPU) peut aller dans le fichier de la définition, en
`#[cfg(test)] mod tests` avec `crate::registry()`.

Les tests transversaux (registre et opérateurs cohérents, paramètres communs présents,
résolution héritée ou fixée) couvrent automatiquement tout nouveau nœud.

## Récapitulatif

1. `crates/projekt-graph/src/nodes/<famille>_<nom>.rs` : `fn definition() -> NodeKindDef`
   et `define_node!(definition);`.
2. `crates/projekt-engine/src/operators/<famille>_<nom>.rs` : une `struct` qui implémente
   `Fullscreen` (puis `fullscreen!`) ou `Operator` (puis `operator!`), avec ses tests.
3. `cargo test -p projekt-graph -p projekt-engine` puis `sh scripts/check-rust.sh`.

## Annexe : le nœud Particules (`texture.particles`)

Exemple complet de nœud compute + rendu 3D avec état GPU persistant
(`operators/texture_particles.rs`, définition dans `nodes/texture_particles.rs`).

- **État** : un tampon de stockage de 32 octets par particule (position, vitesse, âge, durée de
  vie, couleur en deux `u32` demi-flottants), capacité arrondie à la puissance de deux
  supérieure (jusqu'à 1 048 576). Un tampon à zéro ne contient que des particules mortes ; le
  changer de palier de `count` le réinitialise.
- **Passe 1 (compute, 256 threads)** : vieillissement et forces (bruit curl animé, gravité,
  attraction, traînée, champ de vitesse lu dans l'entrée `field`), puis naissance des
  particules mortes : un pixel de `emission` est tiré au hasard, accepté avec la probabilité
  `luminance^contrast` (rien sous le `threshold`), la particule prend la couleur du pixel.
  `rate` est le nombre de naissances par seconde quand la plupart des emplacements sont
  libres (chaque emplacement mort tente avec la probabilité `rate * dt / count`).
- **Explosion** : le paramètre `explosion` déclenche une rafale de `explosion_count`
  particules rapides en passant au-dessus de 0,5 ; relié à une attaque de kick
  (`channels.trigger`, `ableton.notes`...), il fait exploser les zones lumineuses au coup.
- **Passe 2 (rendu additif)** : un quad par particule vivante (`Render3dConfig::additive`), points
  durs ou sprites doux, taille et fondu selon l'âge. Les particules mortes sont rejetées
  hors écran par le vertex shader.
- Tous les paramètres sont des `Float` ou `Int` : ils se lient à des canaux comme les autres.

### Performance mesurée

Mesure : `cargo test -p projekt-engine --release benchmark_one_million -- --ignored --nocapture`
(1 000 000 particules vivantes en régime établi, sprites doux de 3 pixels, texture 1920 x 1080,
GPU NVIDIA GeForce RTX 4070 Laptop, Vulkan, moyenne sur 120 images, fin du GPU attendue) :
**environ 1,6 ms par image** (simulation et rendu), soit largement sous le budget de 16,7 ms
à 60 images par seconde. Le coût du rendu grandit avec la taille des sprites (remplissage).
