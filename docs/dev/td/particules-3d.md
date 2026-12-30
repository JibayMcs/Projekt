# Particules 3D (`geometry.particles`)

Équivalent des POPs de TouchDesigner : jusqu'à un million de particules simulées sur le GPU, jamais
relues par le CPU. Définition : `nodes/geometry_particles.rs`. Code : `particles3d.rs` (données,
émission, simulation), `particles3d/forces.rs` (forces et collisions),
`operators/geometry_particles.rs`, `operators/geometry_particle_force.rs` et
`operators/geometry_particle_collider.rs` (nœuds), et `operators/texture_render3d/particles.rs`
(dessin : quadrilatères, tri et maillages).

## Données

`Geometry::particles` porte un `ParticleCloud` : un tampon de stockage d'enregistrements de
48 octets (position, âge, vitesse, durée de vie, couleur en demi-flottants, taille, numéro de
naissance ; structure `Particle` de `PARTICLE_WGSL`), sa capacité, le style de rendu et une boîte
estimée. Les instances de la géométrie placent le nuage, comme pour un maillage.

- Une particule est morte quand `age >= life`. Un emplacement à zéro est donc mort.
- La position de naissance est dans un tampon à part (16 octets par particule), lu par les forces et
  jamais par le rendu.
- Le tampon est réécrit en place. Chaque état a en revanche un nouveau `Rc<ParticleCloud>` : c'est
  lui que l'aval compare (`Rc::ptr_eq`) pour se redessiner.
- La boîte est calculée depuis les réglages (vitesse, gravité, bruit, durée de vie). Elle sert au
  cadrage et à l'aperçu ; elle ne suit pas les positions réelles et ignore les forces et collisions
  reliées.

## Émission

| Réglage | Effet |
|---|---|
| `emitter` relié, `emit_from` = 0 | surface des triangles, tirée au prorata des aires ; points d'un nuage ou de splats si la géométrie n'a pas de triangle |
| `emitter` relié, `emit_from` = 1 | sommets |
| rien de relié | `shape` (point, sphère, boîte, disque), `shape_size`, `shape_fill`, `position_*` |

- Les instances de l'émetteur émettent toutes (65 536 au plus). Leurs matrices sont interpolées
  entre deux images : un émetteur rapide laisse une traînée continue.
- `inherit_color` mélange la couleur du nœud avec celle de l'émetteur : couleur des sommets, de
  l'instance, du matériau et de sa texture.
- `normal_speed` ajoute une vitesse le long de la normale à celle du cône (`direction`, `spread`).
- `position_*` et `shape*` n'agissent pas sur un émetteur relié : le déplacer avec Transformation 3D.
- Pour une échelle non uniforme, l'aire des instances est approchée (déterminant à la puissance
  2/3) : la densité peut varier d'une face ou d'une copie à l'autre.

## Simulation

Le tampon est un anneau. Le CPU compte les naissances en `f64` (débit x temps écoulé, plus les
rafales au front montant de `burst`) et donne à chaque pas la plage d'emplacements à remplir. Tout
l'aléa d'une particule vient de son numéro de naissance et de `seed`.

- **Cadence** : le débit et les tirages sont les mêmes à toute cadence, et d'un rendu à l'autre.
- **Pas** : 1/60 s au plus, 8 au plus par évaluation. Une image très longue allonge ses pas, elle ne
  perd pas de temps. Traînée et accélérations constantes sont intégrées exactement ; seul le bruit
  dépend un peu du découpage.
- **Naissance dans un pas** : la particule avance de la part du pas qu'elle a vécue, sans paquets
  visibles à chaque image.
- **Anneau plein** : les plus anciennes sont remplacées. Le nœud avertit si le débit et la durée de
  vie demandent plus que `capacity`.
- **Bruit** : rotationnel analytique d'un potentiel aléatoire, sans divergence (ni puits ni source).
- **Remise à zéro** : la simulation reste vide tant que `reset` est vrai, puis reprend à l'identique.
- **Nœud à état** : marqué `.stateful()`.

## Forces et collisions

`geometry.particle_force` et `geometry.particle_collider` se chaînent par leur entrée `forces`,
dans n'importe quel ordre, jusqu'à l'entrée `forces` de `geometry.particles`. Chaque nœud ajoute un
élément à la liste reçue (`Geometry::forces`). Une même chaîne peut alimenter plusieurs systèmes.

Un autre nœud Géométrie (Transformation 3D, Fusion...) ne transmet pas la liste : intercalé dans la
chaîne, il met le nœud suivant en erreur, avec un message. Positions et axes sont dans l'espace
local des particules, avant toute Transformation 3D.

| Plafond par système | Valeur | Constante |
|---|---|---|
| forces | 16 | `MAX_FORCES` |
| collisions | 16 | `MAX_COLLIDERS` |
| champs de vitesse reliés | 4 | `MAX_FIELDS` |
| codes WGSL différents (un code répété compte une fois) | 4 | `MAX_CUSTOM` |

Au-delà, le nœud en trop est en erreur et transmet la liste sans lui.

### Forces

| `type` | Force | Réglages propres |
|---|---|---|
| 0 | attracteur ponctuel, d'intensité constante | `core` : rayon sous lequel la force décroît jusqu'à zéro |
| 1 | attracteur vers une droite (position, `axis`) | `core` |
| 2 | vortex : accélération tangente autour de l'axe | `core` |
| 3 | vent : amène la vitesse à `axis` x `speed` | `strength` = vitesse de rapprochement (1/s) |
| 4 | turbulence (rotationnel de bruit) | `noise_scale`, `noise_speed` |
| 5 | ressort vers la position de naissance | `strength` = raideur |
| 6 | champ de vitesse lu dans l'image `field` | `field_*`, `speed` = échelle, `strength` comme le vent |
| 7 | code WGSL | `code`, `p1` à `p8` |

- **Intensité** (`strength`) : 0 n'a aucun effet, une valeur négative inverse la force. C'est le
  réglage à relier à un canal (kick, macro Ableton).
- **Zone** (`zone`) : partout, sphère, cylindre infini autour de l'axe, ou boîte alignée sur les
  axes, centrés sur la position. `falloff` est la part de la zone sur laquelle l'intensité descend à
  zéro vers le bord (0 : bord net, 1 : dès le centre).
- **Vortex** : il ne retient pas les particules, qui partent en spirale. Le combiner avec un
  attracteur en ligne sur le même axe, et avec la traînée pour borner la vitesse.
- **Champ de vitesse** : l'image est posée au centre de la force, large de `field_width`, sa hauteur
  suit ses proportions. Hors de l'image, aucun effet ; en profondeur, l'effet est illimité (le borner
  par une zone). Les quatre formats sont ceux de [`texture.fluid`](fluide.md#formats-du-champ-de-vitesse) :
  choisir le même des deux côtés, y compris pour la sortie `flow` de `texture.optical_flow`. En RGBA
  8 bits, le format 0 donne une petite dérive (0,5 n'y est pas représentable).

### Code WGSL

```wgsl
// Renvoie une accélération, multipliée ensuite par l'intensité et la zone.
fn force(p: Particle) -> vec3<f32> {
    return axis * sin(length(p.position - center) * p1 - time * p2);
}
```

| Nom | Contenu |
|---|---|
| `p` | `position`, `velocity`, `age`, `life`, `size`, `id` (numéro de naissance), `particle_color(p)` |
| `time`, `dt` | temps de la simulation et durée du pas, en secondes |
| `origin`, `center`, `axis` | position de naissance, position et axe (unitaire) du nœud |
| `p1` à `p8` | réglages du nœud |
| `random(n: u32)`, `noise(q)` | tirage dans [0, 1[, bruit vectoriel sans divergence |

- **Éditeur** : la fenêtre de code habituelle, avec `Language::WgslForce`.
- **Erreur** : le code est vérifié seul par le nœud Force, donc les lignes sont celles de l'éditeur.
  Le nœud est en erreur, garde son dernier code valide et transmet le reste de la chaîne, qui reste
  modulable (`OpResult::GeometryWithError`). La simulation continue. Sans code valide depuis le
  chargement, cette force est seulement absente.
- **Boucles** : protégées, voir [`shader-guard.md`](shader-guard.md). Budget de 2 048 itérations par
  particule et par pas (16 384 / 8 pas), partagé par les codes du système. Seules les boucles de
  l'utilisateur sont comptées : une boucle infinie n'arrête ni les autres forces ni les collisions.
  L'avertissement est sur le nœud Particules 3D.
- **Interdits** : directives, ressources (`@group`), points d'entrée, `override`, mémoire de groupe,
  noms commençant par `projekt_`.
- Les codes d'un système partagent un module : `CustomCode::renamed` donne à chacun ses propres noms.
- Une accélération non finie est ignorée, et sa norme est bornée à 1 000 000.

### Collisions

Plan (`normal` : côté libre), sphère, boîte orientée (`rotation_*`).

- `bounce` : part de la vitesse normale rendue. À 1, la hauteur est conservée, à toute cadence.
- `friction` : frottement de Coulomb, proportionnel au choc. L'arrêt ne dépend presque pas de la
  cadence.
- `offset` : distance gardée avec la surface (la collision se fait au centre de la particule).
- `inside` : garde les particules à l'intérieur (pour un plan, inverse le côté libre).
- `kill` : tue au contact.
- Le contact est cherché le long du trajet du pas, 4 rebonds au plus : une particule rapide ne
  traverse pas une forme fine. Un dernier passage sort les particules restées dans un solide.

**Limites** : pas de collision contre un maillage quelconque, ni entre particules. Un obstacle qui
se déplace repousse les particules sans leur donner sa vitesse, et peut passer par-dessus elles s'il
va plus vite que son épaisseur par image.

### Ce qui recompile, ce qui garde l'état

Un seul shader contient toutes les forces et collisions, et lit la liste dans un tampon.

| Changement | Compilation | Particules |
|---|---|---|
| réglage, type prédéfini, ordre, ajout ou retrait dans la chaîne | aucune | gardées |
| premier élément relié à un système | une par session (partagée) | gardées |
| code WGSL ajouté, modifié, retiré | une par système | gardées |

### Stabilité

- **Attracteurs et ressorts** : tirages linéaires, sommés dans une matrice et résolus ensemble, à
  moitié implicites, avec les coefficients `c1` et `c2` de l'intégration du pas. Stables pour toute
  raideur, toute traînée et tout pas. Au pas usuel, l'oscillation n'est pas amortie.
- **Vent et champ** : amortissement implicite, sans dépassement.
- **Répulsion, vortex, turbulence** : explicites, bornés sur un pas. Une raideur négative éloigne
  exponentiellement, jusqu'à la borne de vitesse.
- La vitesse est bornée à 100 000 unités par seconde. Une particule non finie, ou à plus d'un
  milliard d'unités sur un axe, meurt.

## Rendu dans `texture.render3d`

Sans maillage, un quadrilatère par particule, tourné vers la position de la caméra. Les faces d'un
rendu 360, dôme ou croix se raccordent donc.

| `render` | `blend` | Rendu |
|---|---|---|
| Sprites | Additif | disques adoucis (`softness`), ajoutés, sans écrire la profondeur |
| Sprites | Alpha | disques adoucis, dans l'ordre des emplacements, ou triés (`sort`) |
| Points | Alpha | disques nets, opaques, transparence par tramage, profondeur écrite |
| Points | Additif | disques nets, ajoutés |

- La taille est un diamètre dans le monde, en perspective. Sous le pixel, la particule garde un
  pixel environ et s'affaiblit (modes mélangés).
- Les objets cachent les particules. Seuls les Points en alpha (et les maillages) cachent des objets
  et apparaissent dans la sortie `depth`.
- Du matériau : couleur, émission (et halo), textures de couleur et d'émission. En mode Points, la
  taille en pixels, l'arrondi et l'atténuation du matériau s'appliquent aussi.
- **Quadrilatères** : pas d'éclairage ni d'ombres (portées ou reçues). Le shader WGSL du matériau
  est ignoré, avec un avertissement.

Tous les réglages ci-dessous sont neutres par défaut : une scène qui n'y touche pas est rendue comme
avant eux (test `a_scene_without_the_advanced_settings_renders_as_before`, image de référence
`assets/tests/particles3d_basic.png`).

### Couleur et taille selon l'âge

- Teinte = `color_start` -> `color_end` (interpolées selon l'âge), multipliée par l'image reliée à
  `gradient`, lue de gauche (naissance) à droite (fin de vie) sur sa ligne du milieu. Elle
  multiplie la couleur de la particule (`color`, héritage) et celle du matériau, alpha compris.
- Taille = `size_start` -> `size_end`, en facteurs du diamètre de naissance.

### Sprite texturé

L'entrée `sprite` remplace le disque : l'image couvre tout le carré, et multiplie couleur et alpha
(l'émission aussi). `softness` et l'arrondi des points sont alors sans effet. L'image est étirée sur
un carré : utiliser une image carrée pour garder ses proportions. En Points alpha, son alpha est
tramé (découpe).

### Traits

`stretch` (secondes de trajet) allonge le quadrilatère derrière la particule, selon sa vitesse
projetée à l'écran : longueur = vitesse x `stretch`, tête à la position de la particule, bouts
ronds. Une particule immobile ou qui vient droit vers la caméra reste un disque. La profondeur d'un
trait est à peu près celle de sa tête. Sans effet sur les maillages.

### Tri alpha

`sort` (Sprites en mélange Alpha seulement) dessine de l'arrière vers l'avant : une passe compute
liste les particules vivantes de toutes les copies avec leur distance à la caméra, le tri radix des
splats les ordonne sur le GPU, et le dessin est indirect.

**Limites** :
- 1 048 576 particules (capacité x copies réellement occupée) par objet (`MAX_SORTED`), moins si
  l'appareil ne permet pas de tampons aussi grands. Au-delà : ordre des emplacements, avec un
  avertissement.
- Chaque système est trié seul : deux systèmes, ou des particules et des splats, se composent dans
  l'ordre des objets. Pour mélanger des systèmes, préférer l'additif ou les Points (tramés), qui ne
  dépendent pas de l'ordre.
- La clé est la distance à la caméra : un seul tri sert les six faces d'un rendu panoramique.

### Un maillage par particule

La géométrie reliée à `instance` est dessinée à la place du quadrilatère, par le pipeline des objets
lui-même : éclairage, matériaux (shader WGSL compris), textures, déplacement, déformeurs,
environnement, brouillard et ombres sont ceux d'un objet. Rien ne repasse par le CPU : le vertex
shader lit la particule de chaque instance.

- **Placement** : position de la particule, échelle = sa taille (une géométrie large d'une unité a
  la taille de la particule), `size_start` -> `size_end` compris.
- **Orientation** (`orient`) : l'axe +Y selon la vitesse, ou fixe. Les instances de la géométrie
  `instance` (Transformation 3D...) s'appliquent avant.
- **Matériau** : celui appliqué aux particules, sinon celui de la géométrie `instance`, sinon celui
  par défaut. Toujours en surface (ni fil de fer ni points).
- **Couleur** : couleur de la particule (sans son alpha, réglé pour des quadrilatères mélangés) x
  `intensity` x teinte selon l'âge.
- **Transparence** : maillages opaques. `fade_in`, `fade_out` et l'alpha de la teinte les font
  disparaître par tramage.
- **Shader de matériau** : `instance_index` est le numéro de naissance, `instance_time` l'âge en
  secondes, `instance_value` la part de vie écoulée.
- `render`, `blend`, `sprite`, `softness`, `stretch` et `sort` sont sans effet.
- **Plafonds** : 20 millions de triangles par objet (`MAX_MESH_TRIANGLES` : capacité x instances du
  maillage x copies x triangles). Au-delà, une particule sur n est dessinée, avec un avertissement.
  1 024 instances au plus dans la géométrie `instance`. Un appel de dessin par copie des particules.

**Ombres** : les maillages en projettent et en reçoivent (réglages du matériau). Les quadrilatères,
non. Deux limites :
- la carte d'ombre est cadrée sur la boîte estimée des particules, qui ignore les forces et les
  collisions reliées : une particule emportée hors de cette boîte peut ne pas projeter d'ombre, et
  une boîte très grande donne des ombres grossières ;
- la disparition par tramage n'existe pas dans la carte : une particule qui s'efface projette une
  ombre pleine jusqu'à sa mort.

Les cartes sont redessinées à chaque image tant qu'un maillage par particule est visible.

## Nœuds qui reçoivent des particules

| Nœud | Comportement |
|---|---|
| `geometry.transform` | place le nuage |
| `geometry.material` | matériau appliqué (voir ci-dessus) |
| `geometry.instances` (`input`) | copies, 8 millions de particules dessinées au plus, sinon erreur |
| `geometry.mesh_to_points` | inchangées : ce sont déjà des points |
| `texture.render3d` (`objectN`) | dessinées |
| `texture.render3d` (`lightN`) | avertissement qui nomme l'entrée |
| `forces` de `particles`, `particle_force`, `particle_collider` | nœud en erreur, même message |
| tous les autres (`merge`, `deform`, `sweep`, `points_*`, `points_to_texture`, `emitter`, `points` de `instances`...) | nœud en erreur, message `engine.particles3d.unsupported` |

Le refus est la règle par défaut : `GeometryNode` rejette les particules sur toute entrée absente de
`Producer::PARTICLE_INPUTS`. Un nouveau nœud Géométrie est donc sûr sans rien faire. Un opérateur qui
n'utilise pas `GeometryNode` (`geometry.points_to_texture`) doit tester `particles` lui-même. Le test
`every_geometry_input_takes_the_particles_or_refuses_them_with_a_message` parcourt tout le registre.

## Points d'extension

### Ajouter une force ou une collision

- **Nouveau type** : un `case` dans `external_acceleration` (ou `surface` et `crossing`) de
  `FORCES_WGSL`, un choix dans la définition du nœud, ses textes. Une force qui tire vers un point
  s'ajoute à la matrice `k0`, `k1`, `k2` ; une force qui vise une vitesse, à `damping`.
- **Nouveau réglage** : un champ dans `ForceRecord` ou `ColliderRecord` et dans la structure WGSL du
  même nom. Garder l'alignement de 16 octets (test `the_records_have_the_size_of_the_shader`).

Plus bas, `Simulation::advance` reçoit une `Extension { key, wgsl, custom, buffers, textures }`.
`wgsl` définit deux fonctions :

```wgsl
// Accélération totale du pas, à partir de `base` (gravité et bruit). Le pas déplace la particule de
// `velocity * c1 + accélération * c2`, puis ajoute `accélération * c1` à la vitesse.
fn external_acceleration(p: Particle, birth: vec3<f32>, base: vec3<f32>, now: f32, step: f32, c1: f32, c2: f32) -> vec3<f32>
// Après le déplacement depuis `before` : peut corriger position et vitesse, ou tuer (`life` à 0).
fn resolve_collisions(p: ptr<function, Particle>, before: Particle, step: f32)
```

- `buffers` puis `textures` sont liés à partir de `EXTENSION_BINDING` (7). Trois tampons au plus :
  WebGPU en garantit 8 par étape, le nœud en prend 4 et la protection des boucles 1.
- `key` identifie `wgsl` dans le cache de pipelines. `custom` est le code de l'utilisateur, placé en
  tête de source et compilé à part.
- Exemple minimal : test `an_extension_adds_forces_and_collisions`.

### Rendu avancé

- `ParticleStyle` porte les réglages de dessin du nœud, `ParticleMaps` ses entrées (dégradé, sprite,
  maillage). Lire un réglage dans `style()` et le passer au shader par `Look` (quadrilatères) ou
  `ProjektSwarm` (maillages).
- `Variant` est la liste des pipelines de quadrilatères : mélange, écriture de la profondeur et place
  dans la passe. `SLOTS_WGSL` et `SORTED_WGSL` en sont les deux points d'entrée.
- `prepare` crée les dessins et encode les tris, `ParticleDraw::record` les enregistre, avant les
  splats si `opaque`, après sinon.
- Un maillage par particule est un `Draw3d` ordinaire avec un `Swarm` : `object_source_with` insère
  `MESH_PLACE_WGSL` dans le vertex shader des objets, et les matrices de l'objet arrivent par un
  tampon de sommets à pas nul (un appel par copie).

## Coût mesuré

`cargo test -p projekt-engine --lib geometry_particles::tests::cost -- --nocapture`, un million de
particules vivantes de diamètre 0,01, 1920 x 1080, un pas par image, NVIDIA GeForce RTX 4070 Laptop
(Vulkan) :

| Étape | GPU par image |
|---|---|
| Simulation | 0,5 ms |
| Rendu, sprites additifs | 3,1 ms |
| Rendu, sprites alpha | 5,2 ms |
| Rendu, points opaques | 3,1 ms |

Avec 4 forces (attracteur, vortex, vent, turbulence) et 2 collisions, la simulation coûte 1,5 ms (test
`cost_of_forces_and_colliders`, budget 12 ms).

Rendu avancé, mêmes conditions :

| Rendu | GPU par image |
|---|---|
| Sprites alpha triés (tri compris) | 7,9 ms |
| Sprites additifs, teinte selon l'âge et traits courts | 3,9 ms |
| Un cube par particule (12 millions de triangles) | 18 ms |

Le rendu dépend surtout de la surface couverte : de grosses particules superposées coûtent bien plus.
Budgets vérifiés par le test : 6 ms pour la simulation, 14 ms pour le rendu, 30 ms trié, 60 ms avec
les cubes (sautés sur adaptateur logiciel). Le tri ajoute 16 Mo environ par système trié au
maximum. Mémoire : 67 Mo pour un million de particules (nombre d'emplacements arrondi à la puissance de deux).
