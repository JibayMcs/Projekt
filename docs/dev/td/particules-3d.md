# Particules 3D (`geometry.particles`)

Équivalent des POPs de TouchDesigner : jusqu'à un million de particules simulées sur le GPU, jamais
relues par le CPU. Définition : `nodes/geometry_particles.rs`. Code : `particles3d.rs` (données,
émission, simulation), `operators/geometry_particles.rs` (nœud), et
`operators/texture_render3d/particles.rs` (dessin).

## Données

`Geometry::particles` porte un `ParticleCloud` : un tampon de stockage d'enregistrements de
48 octets (position, âge, vitesse, durée de vie, couleur en demi-flottants, taille, numéro de
naissance ; structure `Particle` de `PARTICLE_WGSL`), sa capacité, le style de rendu et une boîte
estimée. Les instances de la géométrie placent le nuage, comme pour un maillage.

- Une particule est morte quand `age >= life`. Un emplacement à zéro est donc mort.
- Le tampon est réécrit en place. Chaque état a en revanche un nouveau `Rc<ParticleCloud>` : c'est
  lui que l'aval compare (`Rc::ptr_eq`) pour se redessiner.
- La boîte est calculée depuis les réglages (vitesse, gravité, bruit, durée de vie). Elle sert au
  cadrage et à l'aperçu ; elle ne suit pas les positions réelles.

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

## Rendu dans `texture.render3d`

Un quadrilatère par particule, tourné vers la position de la caméra. Les faces d'un rendu 360, dôme
ou croix se raccordent donc.

| `render` | `blend` | Rendu |
|---|---|---|
| Sprites | Additif | disques adoucis (`softness`), ajoutés, sans écrire la profondeur |
| Sprites | Alpha | disques adoucis, dans l'ordre des emplacements : **non triés** |
| Points | Alpha | disques nets, opaques, transparence par tramage, profondeur écrite |
| Points | Additif | disques nets, ajoutés |

- La taille est un diamètre dans le monde, en perspective. Sous le pixel, la particule garde un
  pixel environ et s'affaiblit (modes mélangés).
- Les objets cachent les particules. Seuls les Points en alpha cachent des objets et apparaissent
  dans la sortie `depth`.
- Du matériau : couleur, émission (et halo), textures de couleur et d'émission. En mode Points, la
  taille en pixels, l'arrondi et l'atténuation du matériau s'appliquent aussi.
- **Non pris en charge** : éclairage, ombres (ni portées ni reçues), tri. Un shader WGSL de
  matériau est ignoré, avec un avertissement.

## Nœuds qui reçoivent des particules

| Nœud | Comportement |
|---|---|
| `geometry.transform` | place le nuage |
| `geometry.material` | matériau appliqué (voir ci-dessus) |
| `geometry.instances` (`input`) | copies, 8 millions de particules dessinées au plus, sinon erreur |
| `geometry.mesh_to_points` | inchangées : ce sont déjà des points |
| `texture.render3d` (`objectN`) | dessinées |
| `texture.render3d` (`lightN`) | avertissement qui nomme l'entrée |
| tous les autres (`merge`, `deform`, `sweep`, `points_*`, `points_to_texture`, `emitter`, `points` de `instances`...) | nœud en erreur, message `engine.particles3d.unsupported` |

Le refus est la règle par défaut : `GeometryNode` rejette les particules sur toute entrée absente de
`Producer::PARTICLE_INPUTS`. Un nouveau nœud Géométrie est donc sûr sans rien faire. Un opérateur qui
n'utilise pas `GeometryNode` (`geometry.points_to_texture`) doit tester `particles` lui-même. Le test
`every_geometry_input_takes_the_particles_or_refuses_them_with_a_message` parcourt tout le registre.

## Points d'extension

### Forces et collisions

`Simulation::advance` reçoit une `Extension { key, wgsl, buffers }` (`NO_EXTENSION` aujourd'hui).
`wgsl` doit définir les deux fonctions :

```wgsl
// Ajoutée à la gravité et au bruit, constante sur le pas.
fn external_acceleration(p: Particle, time: f32, dt: f32) -> vec3<f32>
// Après le déplacement depuis `before` : peut corriger position et vitesse.
fn resolve_collisions(p: ptr<function, Particle>, before: vec3<f32>, dt: f32)
```

- `buffers` : tampons de stockage en lecture seule, liés à partir de `EXTENSION_BINDING` (6), dans
  l'ordre, 5 au plus. Le WGSL de l'extension les déclare lui-même.
- `key` identifie le WGSL dans le cache de pipelines : une clé par code différent. Les valeurs qui
  changent passent par les tampons, jamais par le texte du shader.
- Pour tuer une particule dans `resolve_collisions` : mettre `life` à 0.
- Position et vitesse sont dans l'espace local de la géométrie, avant toute Transformation 3D.
- Dans le nœud, remplacer `&NO_EXTENSION` dans `ParticlesNode::update`. Une entrée Géométrie de
  forces s'ajoute à `INPUTS`, pas à `PARTICLE_INPUTS`.
- Exemple complet (vent lu dans un tampon et sol) : test `an_extension_adds_forces_and_collisions`.

### Rendu avancé

- `ParticleStyle` porte les réglages de dessin du nœud. Y ajouter un champ, le lire dans `style()`
  et le passer au shader par `Look`.
- `Variant` est la liste des pipelines : mélange, écriture de la profondeur et place dans la passe.
  Un nouveau mode (traînées, maillage par particule, éclairage) est une nouvelle variante.
- `prepare` crée les dessins, `ParticleDraw::record` les enregistre, avant les splats si `opaque`,
  après sinon.
- Un tri demande un tampon d'indices à côté de `ParticleCloud::buffer`, lu par le vertex shader à
  la place de `vi / 6u`.
- Vitesse, âge et numéro de naissance sont déjà dans l'enregistrement.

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

Le rendu dépend surtout de la surface couverte : de grosses particules superposées coûtent bien plus.
Budgets vérifiés par le test : 6 ms pour la simulation, 14 ms pour le rendu (sauté sur adaptateur
logiciel). Mémoire : 50 Mo pour un million de particules (nombre d'emplacements arrondi à la puissance de deux).
