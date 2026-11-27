# Ajouter un nœud

Un type de nœud tient en deux fichiers, sans modifier aucune liste centrale :

| Quoi | Où | Déclaré par |
|---|---|---|
| Définition (ports, paramètres, libellés) | `crates/projekt-graph/src/noeuds/<fichier>.rs` | `definir_noeud!(fonction)` |
| Opérateur (calcul GPU ou CPU) | `crates/projekt-engine/src/operateurs/<fichier>.rs` | `operateur!("kind", Type)` ou `plein_ecran!("kind", Type)` |

Comment ça marche :

- un `build.rs` dans chacun des deux crates fait de chaque fichier `*.rs` de ces dossiers un
  module : il n'y a pas de ligne `mod ...;` à ajouter ;
- les macros `definir_noeud!` et `operateur!` déposent la définition et la fabrique dans des
  registres distribués (crate `inventory`, qui marche sous Linux et sous Windows gnu) ;
  `Registry::builtin()` et `projekt_engine::fabrique(kind)` les retrouvent au démarrage ;
- le moteur (`Engine::evaluate`) ne connaît aucun nom de nœud : il crée une instance de
  l'opérateur par nœud du graphe et l'appelle quand le nœud doit être recalculé.

Ne touchez donc ni à `registry.rs`, ni à `lib.rs`, ni à `tests.rs` pour ajouter un nœud.
Le test `chaque_noeud_du_registre_a_un_operateur_et_inversement` (projekt-engine) échoue si
une définition n'a pas d'opérateur, ou l'inverse.

## Conventions

- **Identifiant (`kind`)** : `famille.nom` en minuscules sans accents (`texture.flou`,
  `valeur.lfo`). Il est écrit dans les fichiers `*.projekt` : une fois publié, il ne change
  plus, pas plus que les identifiants de ports et de paramètres.
- **Nom des fichiers** : le kind avec `_` à la place du point (`texture_flou.rs`), le même
  dans les deux crates. Lettres, chiffres et `_` seulement (le `build.rs` le vérifie).
- **Catégorie** : `Texture`, `Canaux`, `Geometrie`, `Valeur`, `Sortie` ou `Ableton` (le menu
  d'ajout et la recherche s'en servent). La catégorie `Ableton` regroupe les nœuds `ableton.*`,
  de type `Canaux`, qui lisent l'état Ableton de l'image (voir plus bas).
- **Textes** en français (libellés, commentaires, messages d'erreur), sans tiret cadratin ni
  demi-cadratin.
- **Préfixe `tex_` réservé** : les paramètres communs de résolution et de format le portent
  (voir plus bas) ; un test refuse un paramètre propre qui l'utiliserait.

## 1. La définition (projekt-graph)

Exemple réel, `crates/projekt-graph/src/noeuds/texture_mix.rs` :

```rust
//! Mélange de deux textures.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.mix", "Mélange", "Texture")
        .avec_entree("a", PortType::Texture)
        .avec_entree("b", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("facteur", "Facteur", ParamValue::Float(0.5)).plage(0.0, 1.0))
}

definir_noeud!(definition);
```

Ce qu'offre `NodeKindDef` :

- `avec_entree(nom, type)` : entrée obligatoire. Non reliée, l'édition l'accepte mais
  l'évaluation met le nœud en erreur (« entrée non reliée : ... ») et il garde sa dernière
  image ; l'opérateur n'est pas appelé ;
- `avec_entree_optionnelle(nom, type)` : l'opérateur est appelé même sans lien (une entrée
  Texture non reliée vaut alors une texture vide 1x1 transparente) ;
- `avec_sortie(nom, type)` : la sortie principale d'un nœud Texture s'appelle `sortie` ;
- `avec_parametre(ParamDef)` : `ParamDef::new(id, libelle, defaut)` puis, au besoin,
  `.plage(min, max)` (vérifiée à chaque modification et au chargement), `.unite("Hz")`,
  `.choix(&["Sinus", "Triangle"])` (paramètre `Int` affiché en liste déroulante, plage
  fixée de 0 au nombre de choix moins 1).

Types de valeurs : `Float`, `Int`, `Bool`, `Vec2`, `Vec3`, `Couleur` (RGBA linéaire),
`Texte`.

`.structurel()` est réservé aux nœuds qui organisent le graphe sans calcul (composant,
entrée et sortie de composant) : ils n'ont pas d'opérateur et ne sont jamais évalués.

### Résolution et format : rien à faire

Tout nœud qui a une sortie Texture reçoit automatiquement, à l'enregistrement, quatre
paramètres communs (`crates/projekt-graph/src/resolution.rs`) :

| Paramètre | Rôle | Défaut |
|---|---|---|
| `tex_resolution` | Héritée de l'entrée / Projet / Fixée | Héritée |
| `tex_largeur`, `tex_hauteur` | Taille en mode Fixée (1 à 8192) | 1920 x 1080 |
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
`crates/projekt-engine/src/operateurs/texture_mix.rs` :

```rust
//! `texture.mix` : mélange linéaire de `a` et `b` (opérateur plein écran).

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct Mix;

impl PleinEcran for Mix {
    const ENTREES: &'static [&'static str] = &["a", "b"];
    // u.p.x = facteur
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let ca = textureSampleLevel(a, smp, in.uv, 0.0);
    let cb = textureSampleLevel(b, smp, in.uv, 0.0);
    return mix(ca, cb, u.p.x);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        Uniformes::p([ctx.params.float("facteur"), 0.0, 0.0, 0.0])
    }
}

plein_ecran!("texture.mix", Mix);
```

Le moteur place avant `FRAGMENT` un en-tête (`projekt_engine::entete`) qui déclare :

- `u` : les uniformes, quatre `vec4<f32>` : `u.p`, `u.q`, `u.r` (libres, remplis par
  `uniformes()`) et `u.globales` = (temps en secondes, largeur, hauteur, dt), rempli par le
  moteur ; `dt` est le temps écoulé depuis le calcul précédent du nœud, en secondes (voir « Pas de temps (dt) » ci-dessous) ;
- `smp` : un sampler linéaire ;
- une `texture_2d<f32>` par nom de `ENTREES`, **nommée comme le port** (`a`, `b`, `entree`...) ;
- `SortieSommet { pos, uv }` (origine de `uv` en haut à gauche) et le sommet `vs`.

Le fragment définit `fn fs(in: SortieSommet) -> @location(0) vec4<f32>`. Le pipeline est
compilé une fois par format de sortie et partagé par tous les nœuds du même type. Si le
résultat dépend du temps, ajoutez :

```rust
    fn temporel(params: &Params<'_>) -> bool {
        params.float("vitesse") != 0.0   // exemple réel : texture_bruit.rs
    }
```

Sinon le nœud n'est recalculé que si ses paramètres, ses entrées ou sa résolution changent.

### Cas général : implémenter `Operateur`

Pour tout ce qui n'est pas une passe unique (effacement, valeur CPU, relais, shader compilé
à partir d'un paramètre, plusieurs passes, état d'une image à l'autre), implémentez le trait
`Operateur` (`crates/projekt-engine/src/operateur.rs`) :

```rust
pub trait Operateur {
    fn preparer(&mut self, _device: &wgpu::Device) {}             // une fois, à la création
    fn temporel(&self, _params: &Params<'_>) -> bool { false }    // recalcul à chaque image ?
    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String>;
}
```

Une instance est créée **par nœud** et vit tant que le nœud existe (et garde son type) :
ses champs sont l'état persistant du nœud (image précédente pour la rétroaction, décodeur
vidéo, pipeline compilé...). L'enregistrement : `operateur!("kind", Type)` si
`Type: Default`, sinon `operateur!("kind", fabrique = ma_fonction)` avec
`fn ma_fonction() -> Box<dyn Operateur>`.

`evaluer` rend :

- `Ok(Resultat::Image)` : la texture de sortie a été dessinée ;
- `Ok(Resultat::Valeur(v))` : valeur scalaire d'un nœud Valeur (canal `valeur`, lu en aval
  par `ctx.valeur(port)`, et par `Engine::valeur`) ;
- `Ok(Resultat::Canaux(vec![(nom, v), ...]))` : canaux nommés d'un nœud Canaux (lus en aval
  par `ctx.canaux(port)` et `ctx.canal(port, nom)`, et par `Engine::canaux`) ;
- `Ok(Resultat::Relais(port))` : le nœud montre la texture de cette entrée (`sortie.ecran`) ;
- `Ok(Resultat::Inchange)` : rien de neuf, les dépendants ne sont pas recalculés ;
- `Err(message)` : erreur portée par le nœud (`Engine::erreur`, affichée dans l'éditeur),
  le rendu continue et le nœud garde sa dernière image valide (transparente s'il n'en a
  jamais eu).

Le `Contexte` donne :

| Champ / méthode | Rôle |
|---|---|
| `device`, `queue`, `encodeur` | wgpu ; l'encodeur est soumis une fois tous les nœuds encodés |
| `params` | `float`, `entier`, `booleen`, `vec2`, `vec3`, `couleur`, `texte`, `valeur` (défaut du registre si absent) |
| `temps`, `dt`, `noeud`, `resolution_projet` | temps en secondes, pas de temps (secondes depuis le calcul précédent du nœud), identifiant du nœud, résolution du projet |
| `texture_sortie()` / `sortie` | texture de sortie (`TextureNoeud` : `texture`, `vue`, `largeur`, `hauteur`, `format`) |
| `format_sortie()` | format wgpu de la sortie, à donner aux pipelines |
| `texture(port)`, `vue_ou_vide(port)`, `valeur(port)`, `entree(port)` | ce qui arrive sur les entrées |
| `pipeline(cle, entrees, source)` | pipeline plein écran en cache (par clé et format de sortie) |
| `dessiner(pipeline, cible, uniformes, textures)` | une passe plein écran dans `cible` |
| `effacer(cible, couleur)` | efface une cible |
| `creer_texture(l, h, format)` | texture de travail, à garder dans l'état de l'opérateur |
| `sampler()` | sampler linéaire partagé |
| `ableton` | état Ableton de l'image (`LinkSnapshot`, voir plus bas), `None` sans Projekt Link |

Exemple réel, le plus court (`operateurs/texture_couleur.rs`) :

```rust
use crate::{Contexte, Operateur, Resultat, operateur};

#[derive(Default)]
struct Couleur;

impl Operateur for Couleur {
    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let c = ctx.params.couleur("couleur");
        ctx.effacer(&sortie.vue, c);
        Ok(Resultat::Image)
    }
}

operateur!("texture.couleur", Couleur);
```

Autres exemples réels : `valeur_lfo.rs` (valeur CPU, temporel), `sortie_ecran.rs` (relais),
`texture_shader.rs` (pipeline compilé à partir d'un paramètre, erreur de compilation
portée par le nœud, état propre au nœud).

### Plusieurs passes (ex. un flou séparable)

Croquis, avec les mêmes briques que `OperateurPleinEcran` (`plein_ecran.rs`) :

```rust
use crate::{Contexte, Operateur, Resultat, TextureNoeud, Uniformes, entete, operateur};

const FRAGMENT: &str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    // u.p.xy = pas d'un texel dans la direction du flou
    var c = vec4<f32>(0.0);
    for (var i = -4; i <= 4; i++) {
        c += textureSampleLevel(entree, smp, in.uv + f32(i) * u.p.xy, 0.0);
    }
    return c / 9.0;
}
"#;

#[derive(Default)]
struct Flou {
    /// Texture intermédiaire, gardée d'une image à l'autre.
    travail: Option<TextureNoeud>,
}

impl Operateur for Flou {
    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let pipeline = ctx.pipeline("texture.flou", &["entree"], || format!("{}{}", entete(&["entree"]), FRAGMENT))?;
        let meme = |t: &TextureNoeud| (t.largeur, t.hauteur, t.format) == (sortie.largeur, sortie.hauteur, sortie.format);
        if !self.travail.as_ref().is_some_and(meme) {
            self.travail = Some(ctx.creer_texture(sortie.largeur, sortie.hauteur, sortie.format));
        }
        let travail = self.travail.as_ref().unwrap();
        let rayon = ctx.params.float("rayon");
        let entree = ctx.vue_ou_vide("entree");
        let h = Uniformes::p([rayon / sortie.largeur as f32, 0.0, 0.0, 0.0]);
        ctx.dessiner(&pipeline, &travail.vue, &h, &[&entree]);
        let v = Uniformes::p([0.0, rayon / sortie.hauteur as f32, 0.0, 0.0]);
        ctx.dessiner(&pipeline, &sortie.vue, &v, &[&travail.vue]);
        Ok(Resultat::Image)
    }
}

operateur!("texture.flou", Flou);
```

Chaque appel à `dessiner` a son propre tampon d'uniformes : les passes d'une même image
gardent chacune leurs valeurs. Pour une rétroaction, gardez de même une texture dans
l'opérateur et copiez-y la sortie en fin d'évaluation
(`ctx.encodeur.copy_texture_to_texture(...)` ; les textures de nœud et de travail ont
l'usage `COPY_SRC`, ajoutez `COPY_DST` si vous créez la vôtre à la main).

### Lire un autre nœud : la rétroaction sans cycle

Le graphe interdit les cycles ; une rétroaction (`texture.retroaction`) n'en crée pas. Elle
a une entrée normale et un paramètre `cible` (identifiant d'un nœud, choisi dans une liste
de l'éditeur), qui n'est **pas** un lien : l'évaluation ne le voit pas comme une dépendance.

Les nœuds sont évalués dans l'ordre topologique des liens. Si la cible est en aval de la
rétroaction (chaîne classique : rétroaction, transformation, composite avec une source,
cible = composite), elle n'est pas encore évaluée quand la rétroaction l'est, et sa texture
contient donc encore l'image n-1. Le moteur le dit aux opérateurs :

- `ctx.en_attente(id)` : le nœud `id` sera évalué plus tard pendant cette image ;
- `ctx.texture_precedente(id)` : sa texture (image n-1), seulement dans ce cas ;
- `ctx.texture_du_noeud(id)` : sa texture actuelle s'il est déjà évalué.

Quand la cible est déjà évaluée (en amont), ou sans cible, l'opérateur garde dans son état
une copie de la source (cible, sinon entrée) et la rend à l'image suivante. La première
image est l'entrée. Un nœud qui n'est pas dans l'évaluation (non relié à une sortie
demandée) est ignoré : la cible doit mener à la sortie. `--snapshot` évalue 30 images avant
de lire le résultat, pour que ces états s'établissent (voir `examples/v3/retroaction.projekt`).

### Compute et 3D : passes avancées

Pour les nœuds qui calculent sur le GPU (particules, simulation, nuages de points, scène 3D),
le moteur offre trois outils en plus des passes plein écran. Tout est dans le contexte
(`ctx.pipeline_compute`, `ctx.calculer`, `ctx.pipeline_3d`, `ctx.dessiner_3d`) ; les
ressources d'un shader sont dans le groupe 0, au `@binding(n)` égal à la position de la
liaison dans la liste (`TypeLiaison` à la création du pipeline, `Liaison` à chaque passe).

| Liaison | WGSL |
|---|---|
| `Uniforme(&[u8])` | `var<uniform> x: T;` (octets copiés à chaque passe, `bytemuck::bytes_of`) |
| `Texture` / `TextureFiltrable` | `var t: texture_2d<f32>;` (lue par `textureLoad`, ou `textureSample` si filtrable) |
| `Echantillonneur` | `var s: sampler;` (`ctx.sampler()`) |
| `Stockage { lecture_seule }` | `var<storage, read>` ou `var<storage, read_write> x: array<T>;` |
| `TextureStockage(format)` | `var t: texture_storage_2d<rgba8unorm, write>;` (écriture seule) |

Les textures de nœud (`ctx.sortie`, `ctx.creer_texture`) acceptent déjà `TextureStockage`,
dans leurs formats `Rgba8` et `Rgba16Float`.

**Passe compute.** Le pipeline est mis en cache par clé (une clé qui dépend d'un code
utilisateur doit en contenir une empreinte) ; une erreur de compilation est rendue en `Err`
et portée par le nœud, comme pour `texture.shader`.

```rust
const REMPLIR: &str = r#"
@group(0) @binding(0) var sortie: texture_storage_2d<rgba16float, write>;
@group(0) @binding(1) var<uniform> u: vec4<f32>;
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let dim = textureDimensions(sortie);
    if id.x >= dim.x || id.y >= dim.y { return; }
    textureStore(sortie, vec2<i32>(id.xy), vec4<f32>(vec2<f32>(id.xy) / vec2<f32>(dim), u.x, 1.0));
}
"#;

fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
    let sortie = ctx.texture_sortie()?;
    let pipeline = ctx.pipeline_compute(
        "texture.exemple.remplir",
        "main",
        &[TypeLiaison::TextureStockage(wgpu::TextureFormat::Rgba16Float), TypeLiaison::Uniforme],
        || REMPLIR.to_string(),
    )?;
    let u = [ctx.params.float("valeur"), 0.0, 0.0, 0.0];
    ctx.calculer(
        &pipeline,
        &[Liaison::TextureStockage(&sortie.vue), Liaison::Uniforme(bytemuck::bytes_of(&u))],
        [sortie.largeur.div_ceil(8), sortie.hauteur.div_ceil(8), 1],
    );
    Ok(Resultat::Image)
}
```

(Le format de la `TextureStockage` du pipeline doit être celui de la texture liée : pour
suivre `ctx.format_sortie()`, mettre le format dans la clé.) Un tampon de stockage ou une
texture lue par un autre pipeline compute se lie de la même façon : `Liaison::Stockage(&tampon)`,
`Liaison::Texture(&texture.vue)`. Le test `compute::tests` écrit une texture puis la relit.

**État GPU persistant.** `EtatGpu`, à mettre dans les champs de l'opérateur, garde des
ressources nommées d'une image à l'autre et les recrée (à zéro) quand leur taille change ;
le booléen rendu dit si la ressource vient d'être créée (donc à initialiser) :

```rust
#[derive(Default)]
struct Particules { etat: EtatGpu }

// dans evaluer :
let (tampon, neuf) = self.etat.tampon_stockage(ctx.device, "particules", n * 32);
let (historique, _) = self.etat.texture_historique(ctx.device, "traces", l, h, sortie.format);
// historique.precedente() : image n-1, historique.ecriture() : à écrire, puis historique.permuter().
```

`tampon_stockage` sert aussi de tampon de sommets ou d'indices (`VERTEX` et `INDEX` inclus) :
un compute peut écrire des positions qu'une passe 3D dessine ensuite.

**Rendu 3D.** `ConfigRendu3d` décrit le pipeline : format de la cible, topologie
(`PointList`, `LineList`, `TriangleList`...), profondeur, culling, tampons de sommets /
d'instances (`DispositionSommets`, `@location` numérotés à la suite) et liaisons. Le shader
définit `vs` et `fs`. `Camera` fournit `vue()`, `projection()` et `vue_projection()` (matrices
en colonnes, profondeur 0..1), et `Camera::orbite(centre, distance, azimut, elevation, fov,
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

let mut config = ConfigRendu3d::new(ctx.format_sortie()); // triangles, profondeur active
config.liaisons = vec![TypeLiaison::Uniforme];
config.dispositions = vec![DispositionSommets {
    pas: wgpu::VertexStepMode::Vertex,
    stride: 24,
    attributs: vec![(wgpu::VertexFormat::Float32x3, 0), (wgpu::VertexFormat::Float32x3, 12)],
}];
let pipeline = ctx.pipeline_3d("texture.exemple.triangles", &config, || TRIANGLES.to_string())?;
let (prof, _) = self.etat.profondeur(ctx.device, "prof", sortie.largeur, sortie.hauteur);
let camera = Camera::orbite([0.0; 3], 4.0, ctx.temps * 20.0, 20.0, 60.0, sortie.largeur as f32 / sortie.hauteur as f32);
ctx.dessiner_3d(
    &pipeline,
    &Cible3d { couleur: &sortie.vue, profondeur: Some(&prof.vue), fond: [0.0, 0.0, 0.0, 1.0] },
    &[Liaison::Uniforme(bytemuck::bytes_of(&camera.vue_projection()))],
    &Dessin { sommets: &[&tampon_sommets], indices: None, nb_sommets: 3, nb_instances: 1 },
);
```

Le test `rendu3d::tests` dessine ainsi un triangle instancié avec profondeur et caméra
perspective. Ces nœuds sont à déclarer `temporel` s'ils animent la caméra ou la simulation.

**Nœuds shader.** `texture.shader` et `texture.glsl` exposent huit paramètres `p1`..`p8` et deux
couleurs `c1`, `c2` (vec4) au code utilisateur ; `p1`..`p4` sont inchangés, les anciens projets
s'ouvrent donc tels quels (`p5`..`p8` valent 0, `c1` et `c2` blanc). Côté uniformes :
`u.p` = p1..p4, `u.r` = p5..p8, `u.s` = c1, `u.t` = c2.

### Nœuds Géométrie (port `Geometrie`)

Un port `Geometrie` porte une `Geometrie` (`crates/projekt-engine/src/geometrie.rs`) : un
`Maillage` partagé par `Rc` (sommets position / normale / uv sur 32 octets, indices `u32`,
texture éventuelle) et une liste d'`Instance` (matrice 4x4 en colonnes et couleur, 80 octets).
Les tampons GPU (sommets, indices, arêtes, instances, texture) sont créés à la première demande
et réutilisés par tous les nœuds qui dessinent la même géométrie : une Transformation 3D ou des
Instances ne copient jamais les sommets. Repère main droite, Y vers le haut, faces avant
anti-horaires, origine des `uv` en haut à gauche, couture dédoublée (pas de saut d'`uv`).

| Nœud | Rôle |
|---|---|
| `geometrie.sphere`, `plan`, `cube`, `tore`, `cylindre` | primitives (subdivisions réglables) |
| `geometrie.transformation` | position, rotation (degrés, X puis Y puis Z), échelle ; tous les paramètres sont des `Float` modulables |
| `geometrie.instances` | copies sur une grille, un cercle, une sphère, au hasard, ou en orbites (rayon, pas de rayon, vitesse, loi de Képler, inclinaison par copie, mouvement pendule) |
| `geometrie.fusion` | réunit jusqu'à 4 géométries en un maillage (instances cuites, couleurs perdues) |
| `geometrie.import_gltf` | `.gltf` / `.glb` : scène par défaut cuite, primitives triangulaires, facteur et texture de couleur de base, rechargé à chaud |

Ces nœuds ont une sortie `sortie` (Geometrie) et une sortie `apercu` (Texture, 256 x 256 en
8 bits par défaut, réglable par les paramètres `tex_*`) : l'éditeur montre l'aperçu sur le nœud
comme pour un nœud Texture. Le paramètre `apercu_mode` choisit ombré ou fil de fer ; la caméra
tourne et se cadre sur la sphère englobante de toutes les instances.

**Ajouter un nœud Géométrie** : en plus des deux fichiers habituels, la définition appelle
`avec_apercu(nouveau("geometrie.x", "Nom"))` (`noeuds/geometrie_commun.rs`) et l'opérateur
n'implémente que `Producteur` (`operateurs/geometrie_commun.rs`) :

```rust
#[derive(Default)]
struct Mon;
impl Producteur for Mon {
    const ENTREES: &'static [&'static str] = &["entree"];   // ports Geometrie, comparés par Rc::ptr_eq
    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String> { /* ctx.geometrie("entree") */ }
    fn cle(&self, ctx: &Contexte<'_>) -> u64 { 0 }          // force le recalcul (temps, date de fichier...)
}
operateur!("geometrie.x", NoeudGeometrie<Mon>);
```

`NoeudGeometrie` ne recalcule la géométrie que si les paramètres (`Params::empreinte`), les
entrées ou `cle` ont changé, et rend alors `Resultat::Geometrie` (les nœuds en aval sont
recalculés) ; sinon il ne fait que redessiner l'aperçu en rotation (`Resultat::Inchange`).
Les tests lisent la géométrie avec `Engine::geometrie(noeud)` et l'aperçu avec `read_rgba8`.

### Lire l'état Ableton (nœuds `ableton.*`)

`Contexte::ableton` donne l'instantané Ableton de l'image (`projekt_link::LinkSnapshot`, tiré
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
`LinkSnapshot { state, at }` (voir `ableton_simule` dans `src/tests.rs`). Les nœuds `ableton.*`
sont temporels : un nouvel état est pris en compte même si le temps de l'évaluation ne change pas.

### Pas de temps (dt) : ne pas compter les images

Le moteur évalue une fois par image affichée, à la cadence de l'interface (60, 144 i/s...). Un
effet qui avance « d'un pas par image » change donc de rendu selon la cadence. Règle : un effet
qui évolue dans le temps doit utiliser le temps écoulé, pas le nombre d'images.

- `ctx.dt` (Rust) et `u.globales.w` (WGSL) = secondes écoulées depuis le calcul précédent du
  nœud, bornées à 1 s (un retour en arrière du temps donne 0). Premier calcul : 0. Le pas est
  propre à chaque nœud : un nœud évalué moins souvent (aperçu animé à 30 i/s) reçoit le temps
  écoulé depuis son propre dernier calcul et avance à la même vitesse qu'en sortie.
- En GLSL, `iDt` est défini comme `u.globales.w`.
- Dans un shader utilisateur, une décroissance par image à 60 i/s devient
  `decroissance = pow(d, dt * 60.0)` : `d` est le facteur voulu pour une image à 60 i/s, et
  le rendu reste le même à 144 i/s.
- Les nœuds temporels intégrés l'utilisent : `canaux.lissage` (constantes de temps en
  secondes), `texture.particules` (dt borné à 0,1 s), `texture.datamosh` (taux `figer` et
  `injection` ramenés à la durée : `1 - (1 - x)^(dt * 60)`). Un test vérifie que
  `canaux.lissage` donne la même valeur à 60 et à 144 i/s (`meme_rendu_a_60_et_144_images_par_seconde`).
- Shaders utilisateurs (`texture.shader`, GLSL, WGSL) : tout ce qui s'accumule d'une image à
  l'autre (traînée, décroissance, intégration d'une vitesse) doit employer `u.globales.w` (dt,
  `iDt` en GLSL), jamais un pas fixe par image : `mix(a, b, 1.0 - pow(1.0 - x, dt * 60.0))` ou
  `a * exp(-dt / duree)`. Sinon le rendu change avec la cadence (30, 60, 144 i/s).
- `texture.retroaction` : avec « Persistance (secondes) » > 0, l'image précédente est
  multipliée par `exp(-dt / persistance)` ; une traînée dure alors le même temps à toute
  cadence (test `la_persistance_donne_la_meme_trainee_a_30_et_60_images_par_seconde`). Les
  nœuds en aval ne doivent plus atténuer par image (composite « Éclaircir » ou « Addition »
  à opacité 1, pas de `texture.niveaux` dans la boucle). À 0 (défaut, anciens projets), aucune
  atténuation : la traînée dépend de l'opacité des nœuds en aval, donc du nombre d'images.

## 3. Les tests

Écrivez les tests du nœud **dans le fichier de son opérateur** (aucun fichier partagé à
modifier). Les aides de `crates/projekt-engine/src/tests.rs` sont accessibles par
`use crate::tests::*;` : `moteur()` (moteur sans fenêtre, résolution du projet imposée à
64 x 36, `None` si `PROJEKT_SANS_GPU=1`), `ajouter`, `param`, `entier`, `lier`,
`supprimer_lien`, `proche`. Exemple réel, à la fin de `operateurs/texture_mix.rs` :

```rust
#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn mix_a_un_demi() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let a = ajouter(&mut g, "texture.couleur");
        let b = ajouter(&mut g, "texture.couleur");
        param(&mut g, a, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, b, "couleur", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
        let m = ajouter(&mut g, "texture.mix");
        lier(&mut g, a, m, "a");
        lier(&mut g, b, m, "b");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        let img = e.read_rgba8(m).unwrap();
        for p in img.pixels() {
            assert!(proche(p.0[0], 128) && p.0[1] == 0 && proche(p.0[2], 128) && p.0[3] == 255, "{:?}", p.0);
        }
    }
}
```

`Engine::read_rgba8(noeud)` lit la texture d'un nœud (16 bits flottant ou 8 bits) en RGBA8 ;
`Engine::taille`, `Engine::format`, `Engine::erreur`, `Engine::valeur` et le rapport
d'`evaluate` (`recalcules`, `reutilises`) permettent de vérifier le reste. Un test de
définition seule (sans GPU) peut aller dans le fichier de la définition, en
`#[cfg(test)] mod tests` avec `crate::registry()`.

Les tests transversaux (registre et opérateurs cohérents, paramètres communs présents,
résolution héritée ou fixée) couvrent automatiquement tout nouveau nœud.

## Récapitulatif

1. `crates/projekt-graph/src/noeuds/<famille>_<nom>.rs` : `fn definition() -> NodeKindDef`
   et `definir_noeud!(definition);`.
2. `crates/projekt-engine/src/operateurs/<famille>_<nom>.rs` : une `struct` qui implémente
   `PleinEcran` (puis `plein_ecran!`) ou `Operateur` (puis `operateur!`), avec ses tests.
3. `cargo test -p projekt-graph -p projekt-engine` puis `sh scripts/check-rust.sh`.

## Annexe : le nœud Particules (`texture.particules`)

Exemple complet de nœud compute + rendu 3D avec état GPU persistant
(`operateurs/texture_particules.rs`, définition dans `noeuds/texture_particules.rs`).

- **État** : un tampon de stockage de 32 octets par particule (position, vitesse, âge, durée de
  vie, couleur en deux `u32` demi-flottants), capacité arrondie à la puissance de deux
  supérieure (jusqu'à 1 048 576). Un tampon à zéro ne contient que des particules mortes ; le
  changer de palier de `nombre` le réinitialise.
- **Passe 1 (compute, 256 threads)** : vieillissement et forces (bruit curl animé, gravité,
  attraction, traînée, champ de vitesse lu dans l'entrée `champ`), puis naissance des
  particules mortes : un pixel de `emission` est tiré au hasard, accepté avec la probabilité
  `luminance^contraste` (rien sous le `seuil`), la particule prend la couleur du pixel.
  `taux` est le nombre de naissances par seconde quand la plupart des emplacements sont
  libres (chaque emplacement mort tente avec la probabilité `taux * dt / nombre`).
- **Explosion** : le paramètre `explosion` déclenche une rafale de `explosion_nombre`
  particules rapides en passant au-dessus de 0,5 ; relié à une attaque de kick
  (`canaux.declencheur`, `ableton.notes`...), il fait exploser les zones lumineuses au coup.
- **Passe 2 (rendu additif)** : un quad par particule vivante (`ConfigRendu3d::additif`), points
  durs ou sprites doux, taille et fondu selon l'âge. Les particules mortes sont rejetées
  hors écran par le vertex shader.
- Tous les paramètres sont des `Float` ou `Int` : ils se lient à des canaux comme les autres.

### Performance mesurée

Mesure : `cargo test -p projekt-engine --release mesure_un_million -- --ignored --nocapture`
(1 000 000 particules vivantes en régime établi, sprites doux de 3 pixels, texture 1920 x 1080,
GPU NVIDIA GeForce RTX 4070 Laptop, Vulkan, moyenne sur 120 images, fin du GPU attendue) :
**environ 1,6 ms par image** (simulation et rendu), soit largement sous le budget de 16,7 ms
à 60 images par seconde. Le coût du rendu grandit avec la taille des sprites (remplissage).
