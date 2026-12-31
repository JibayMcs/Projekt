# Scène 3D : géométries, matériaux, lumières, caméra, rendu

La scène 3D s'écrit en nœuds. Les géométries (primitives, transformations, instances, glTF)
produisent des valeurs de port `Geometrie` ; trois nœuds les habillent et les rendent :

| Nœud | Kind | Rôle |
|---|---|---|
| Matériau | `geometry.material` | pose un matériau sur une géométrie (sortie `Geometrie`) |
| Lumière | `geometry.light` | une lumière, portée par une géométrie vide (sortie `Geometrie`) |
| Rendu 3D | `texture.render3d` | rend objets, lumières et caméra dans une texture (sortie `Texture`) |

Il n'y a pas de type de port `Materiau` ni `Lumiere` : un matériau est un attribut de la
valeur `Geometrie`, une lumière est une valeur `Geometrie` sans sommet. Les liens existants
(Transformation, Instances, Fusion) restent donc valables.

```
Sphère -> Transformation -> Matériau -> Rendu 3D.objet1
Vidéo (Soleil) --------------^ (entrée couleur ou émission)
Lumière -> Rendu 3D.lumiere1       Caméra 3D -> Rendu 3D.camera
```

Une planète ou un soleil est une **sphère** dont le Matériau reçoit une texture (la vidéo du
Soleil sur l'entrée `emission` pour un astre qui brille, sur `couleur` pour une planète éclairée).
Les `uv` de la sphère sont équirectangulaires, sans couture.

> Ordre des nœuds : Transformation et Instances conservent le matériau de leur entrée, mais
> Fusion cuit les sommets et l'oublie. Posez le Matériau avant ou après une Transformation
> sans souci ; après une Fusion, posez-le sur le résultat.

## Import glTF (`geometry.import_gltf`)

La scène par défaut du fichier (`.gltf` ou `.glb`) est lue, la hiérarchie cuite dans les
sommets, les primitives triangulaires fusionnées en un seul maillage. Sans filtre, la couleur
de base de la première primitive devient la couleur de l'instance et la première texture de
couleur celle du maillage ; le reste du matériau est ignoré.

| Paramètre | Effet |
|---|---|
| `mesh_filter` | ne garde que les maillages dont le nom, ou celui du nœud glTF qui les porte, correspond |
| `material_filter` | ne garde que les primitives dont le matériau correspond |

Un filtre est une liste de noms séparés par des virgules, `*` remplaçant n'importe quelle
suite de caractères (`Screen`, `Screen*, Tally`), casse respectée. Les deux filtres se
cumulent. Un élément sans nom ne correspond à aucun filtre. Le nom d'un nœud parent sans
maillage ne vise pas ses enfants. Si rien ne correspond, le nœud est en erreur et liste les
noms disponibles ; l'info du nœud les liste aussi (`details.info` de `describe_node` en MCP).

Avec un filtre, chaque primitive gardée est lue avec le jeu d'UV de sa texture de couleur, et
l'émission de son matériau (facteur, `KHR_materials_emissive_strength`, texture) accompagne le
maillage. Un maillage n'a qu'une texture, une couleur et une émission (les premières
trouvées) : pour des matériaux distincts, utilisez un nœud par matériau. Le fichier n'est lu
et décodé qu'une fois pour tous les nœuds qui l'importent.

Au rendu, sans nœud Matériau, la texture et l'émission du fichier s'appliquent telles quelles.
Avec un Matériau :

- couleur : une texture reliée à `color` remplace celle du fichier, sinon celle-ci est gardée ;
- émission : `emission_color` x `emission_intensity` remplacent le facteur du fichier.
  L'intensité vaut 0 par défaut : mettez-la à 1 (couleur blanche) pour garder la lueur. La
  texture reliée à `emission` remplace la texture émissive, sinon celle-ci est gardée.

## Matériau (`geometry.material`)

Entrées : `geometrie` (obligatoire), `couleur`, `emission`, `deplacement`, `tex1` à `tex4` (textures, facultatives).

| Paramètre | Effet |
|---|---|
| `couleur` | couleur de base (RGBA linéaire), multipliée par la texture `couleur` et par la couleur de chaque instance. L'alpha est ignoré : les objets sont opaques. Sans texture reliée, la texture du maillage (glTF) sert |
| `emission_couleur`, `emission_intensite` | lumière propre de l'objet, **visible sans aucune lumière**. La texture `emission` la module (couleur x texture x intensité). Intensité 0 : pas d'émission. Peut dépasser 1 (le halo en profite) |
| `rugosite` | 0 : brillant (reflet net), 1 : mat (aucun reflet) |
| `metallic` | 0 : diélectrique (plastique, pierre...), 1 : métal (aucune part diffuse, reflets teintés par la couleur). À 0 (défaut), le rendu est celui d'avant ce réglage |
| `deplacement` | distance dont la luminance de la texture `deplacement` pousse chaque sommet le long de sa normale. Les normales deviennent celles des facettes : utilisez une sphère assez finement découpée |
| `tex1` à `tex4` | textures supplémentaires, lues par le shader WGSL (`sample_tex(tex1, s.uv)`). Non reliées, elles sont vides (transparentes) |
| `shader` | corps WGSL facultatif, voir plus bas |

Les paramètres numériques et les couleurs se lient à des canaux comme partout : une valeur
Ableton, un LFO ou une analyse audio peuvent piloter l'émission, la rugosité ou le relief.

### Shader WGSL de matériau

Si `shader` n'est pas vide, il doit définir `fn material(s: Surface) -> Surface`, appelée pour
chaque pixel **avant** l'éclairage. `Surface` :

```wgsl
struct Surface {
    couleur: vec4<f32>,   // couleur de base après texture et instance
    emission: vec3<f32>,  // émission après texture
    rugosite: f32,
    position: vec3<f32>,  // monde
    normale: vec3<f32>,   // monde, orientée vers la caméra
    uv: vec2<f32>,
    temps: f32,           // secondes
    instance_index: u32,  // rang de l'instance dans l'objet, à partir de 0
    instance_time: f32,   // décalage d'instant de l'instance, en secondes
    instance_value: f32,  // valeur libre de l'instance
};
```

Les trois derniers champs viennent des instances de la géométrie (voir
[Instances](#instances-geometryinstances)). Sans instances, ils valent 0. `instance_time` est
un décalage : l'instant propre d'une copie est `s.temps + s.instance_time`. Ils sont les mêmes
sur toute une copie, dans les trois modes de rendu, et lisibles aussi par le Matériau shader.
Les splats les ignorent.

Exemple, une surface qui pulse :

```wgsl
fn material(s: Surface) -> Surface {
    var t = s;
    t.emission = s.emission * (0.6 + 0.4 * sin(s.temps * 3.0 + s.position.y * 4.0));
    return t;
}
```

Votre code est placé au début du module : les numéros de ligne d'une erreur (« wgsl:2:... »)
sont ceux de votre texte. Une erreur est portée par le nœud **Rendu 3D** (« matériau de
l'objet N : ... ») qui garde sa dernière image. Un shader rend le nœud dépendant du temps.

#### Contrat stable des shaders de matériau

Les noms et les types ci-dessous sont stables pour le Matériau (`geometry.material`) et le
Matériau shader (`geometry.shader_material`) : un shader qui les utilise continue de marcher.
Le reste du module (`scene.*`, `obj.*`, les déclarations internes) peut changer.

```wgsl
color_tex: texture_2d<f32>         // texture de couleur (ou celle du fichier glTF, sinon vide)
emission_tex: texture_2d<f32>      // texture d'émission (ou celle du fichier glTF, sinon vide)
displacement_tex: texture_2d<f32>  // texture de déplacement (vide si non reliée)
tex1, tex2, tex3, tex4: texture_2d<f32>  // entrées tex1 à tex4 (vides si non reliées)
smp: sampler                       // échantillonneur linéaire
fn sample_tex(t: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32>  // couleur de t à uv (mip 0)
```

Une texture vide vaut `(0, 0, 0, 0)` : `sample_tex` renvoie alors du noir transparent.
`Surface` (les dix champs ci-dessus) est stable comme les textures. Pour le Matériau shader,
`p1` à `p8` (`f32`), `c1` et `c2` (`vec4<f32>`) et `emissive` (`vec3<f32>`, lumière propre)
complètent ce contrat. Le nœud Matériau shader est décrit dans
[Matériau shader](#matériau-shader-geometryshader_material) ; le code Rust qui le fournit est
documenté dans le module `operators::geometry_shader_material`.

### Modes de rendu : fil de fer et points

`mode_rendu` (par défaut : surface) du matériau change le dessin du maillage, sans toucher au mode par défaut :

- **Fil de fer** : les arêtes des triangles, en lignes de `epaisseur` pixels et de couleur `couleur_fil`. « Arêtes seules » laisse voir à travers les faces ; décoché, les lignes sont tracées sur la surface ombrée.
- **Points** : un sprite par sommet, de `taille` pixels de diamètre (rond ou carré). L'atténuation divise la taille par `1 + atténuation x distance à la caméra`.

Ces deux modes dessinent des copies non partagées des sommets (trois par triangle, six par sommet), gardées tant que le maillage est affiché.

### Matériau shader (`geometry.shader_material`)

Même point d'accroche que le shader de matériau, avec un contrat plus simple : `fn material(s: Surface) -> vec4<f32>` renvoie la couleur de base (les lumières s'appliquent ensuite). `p1` à `p8`, `c1` et `c2` sont les paramètres modulables du nœud ; écrire `emissive = ...` ajoute de la lumière propre. Ses entrées `color`, `emission`, `displacement` et `tex1` à `tex4` sont des textures ; le contrat stable de la section précédente s'y applique. L'erreur de compilation (lignes de votre code) est portée par ce nœud. Pour le créer depuis le MCP : `create_shader` avec `language: "material"`.

Exemple, la texture `tex1` teintée par la valeur `p1` :

```wgsl
fn material(s: Surface) -> vec4<f32> {
    emissive = sample_tex(tex1, s.uv).rgb * p1;
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}
```

## Instances (`geometry.instances`)

Un seul maillage, copié autant de fois qu'on veut (jusqu'à un million) et dessiné en **un
appel**. Chaque copie porte une matrice, une couleur, un décalage d'instant (`time`) et une
valeur libre (`value`), tous deux lus par les shaders de matériau.

`layout` choisit les positions : grille, cercle, sphère, aléatoire, orbites ou **Points**.
Cette dernière pose une copie sur chaque sommet de la géométrie reliée à `points` (ses propres
instances comprises) : c'est le moyen de placer librement les copies (un OBJ ou un nuage de
points importé, une sphère, une ligne...). Un maillage à triangles a des sommets doublés aux
arêtes vives : préférez un nuage de points. Les splats de `points` sont ignorés.

| Paramètre | Effet |
|---|---|
| `time_step` | la copie `i` est décalée de `i x time_step` secondes |
| `value` | valeur de base de toutes les copies (modulable par un canal) |
| `point_value`, `point_time` | Points : donnée du point ajoutée à la valeur ou au décalage : U, V, rouge, vert, bleu ou alpha (couleurs linéaires) |
| `point_color` | Points : la copie prend la couleur de son point (multipliée par le dégradé `color` vers `end_color`) |
| `point_normal` | Points : l'axe +Z de la copie suit la normale du point (l'emporte sur « vers le centre ») |

Les entrées `times` et `values` (canaux) donnent **un canal par copie**, dans l'ordre des
canaux : le canal `i` s'ajoute au décalage ou à la valeur de la copie `i`. S'il y a moins de
canaux que de copies, ils reprennent au début (un seul canal sert donc à toutes). Fusion de
canaux, Éventail ou OSC fournissent de telles listes.

Le décalage d'instant déplace aussi la copie sur son orbite. Il ne décale ni les textures ni
les déformations, calculées une fois pour tout l'objet : pour une animation propre à chaque
copie, écrivez-la dans le shader avec `s.temps + s.instance_time`.

Des nœuds Instances en série composent leurs copies : les couleurs se multiplient, les
décalages et les valeurs s'ajoutent, et `instance_index` vaut `i x n + j` (copie `i` du dernier
nœud, `j` parmi les `n` copies reçues). `times` et `values` d'un nœud concernent ses propres
copies. Fusion cuit les instances dans les sommets : `instance_index`, le décalage et la valeur
sont alors perdus.

## Lumière (`geometry.light`)

| Paramètre | Effet |
|---|---|
| `genre` | Ambiante (éclaire tout, sans direction), Directionnelle (rayons parallèles, le soleil), Ponctuelle (ampoule), Projecteur (spot : une ampoule limitée à un cône autour de `direction`) |
| `couleur`, `intensite` | la couleur est multipliée par l'intensité (peut dépasser 1) |
| `direction` | sens de **propagation** des rayons (directionnelle) : `(0, 0, -1)` éclaire les faces tournées vers +Z |
| `position`, `portee` | position (ponctuelle, projecteur) ; à `portee` unités, l'intensité est divisée par deux (atténuation `1 / (1 + (d / portée)^2)`) |
| `spot_angle`, `spot_blend` | projecteur : demi-angle du cône (degrés) et part du cône, depuis son bord, où la lumière s'éteint en fondu (0 : bord net) |
| `cast_shadows` | projette des ombres (directionnelle et projecteur). **Désactivé par défaut** : les projets existants se rendent à l'identique |
| `shadow_resolution` | côté de la carte d'ombre : 512, 1024 (défaut), 2048 ou 4096 texels |
| `shadow_softness` | rayon du filtre PCF en texels de la carte (0 : filtre bilinéaire 2 x 2 seul, bord net) |
| `shadow_bias` | décalage du point ombré vers la lumière et le long de sa normale, en texels : plus fort supprime l'acné (rayures sombres), trop fort décolle l'ombre de l'objet |

Éclairage : diffus de Lambert plus reflet de Blinn-Phong dont l'exposant et la force dépendent
de la rugosité. Le rendu accepte 4 lumières (`lumiere1` à `lumiere4`).

### Ombres portées

Une lumière directionnelle ou un projecteur dont `cast_shadows` est actif dessine une **carte
d'ombre** (profondeur vue depuis la lumière) avant la passe de la scène :

- directionnelle : une seule carte orthographique ajustée à la sphère englobant les objets qui
  projettent une ombre (pas de cascades). Un grand sol qui projette agrandit la carte et réduit sa
  précision : décochez `cast_shadows` sur son matériau ;
- projecteur : une carte en perspective qui couvre le cône, plans proche et lointain ajustés aux
  objets qui projettent ;
- ponctuelle : pas d'ombre (il faudrait une carte cubique, six passes par lumière).

Le filtrage est un PCF : comparaison bilinéaire 2 x 2, répétée sur une grille 4 x 4 étalée sur
le rayon `shadow_softness`. Le matériau choisit pour chaque objet s'il projette (`cast_shadows`)
et s'il reçoit (`receive_shadows`) les ombres, actifs par défaut ; un fil de fer en arêtes seules
ne projette jamais. Les instances, les matériaux shader (le même shader de sommets, le `fn material`
ne change que les couleurs), le déplacement par texture et les déformations calculées sur la carte
graphique projettent l'ombre de la géométrie déplacée. Les splats gaussiens ne projettent ni ne
reçoivent d'ombre ; les points projettent des carrés de leur taille en texels de la carte.

Les cartes sont créées une fois (recréées si leur résolution change) et ne sont redessinées que si
une lumière ou un objet qui projette change ; un objet qui lit une texture de déplacement les fait
redessiner à chaque image. Sans aucune lumière à ombre ni projecteur, le shader des objets est
exactement celui d'avant les ombres (test `a_scene_without_shadows_renders_exactly_as_before`).

## Onde sur les points (`geometry.deform`, mode Onde)

Le mode **Onde** de `geometry.deform` déplace les points le long d'une direction, par une onde
radiale (anneaux depuis un centre) ou plane (sinus le long d'un axe). Le déplacement est calculé
sur la carte graphique, par le même mécanisme que `geometry.points_noise` : la pile de
déformations de la géométrie (`Deformer::Wave` dans `crates/projekt-engine/src/deform.rs`, son
port WGSL dans `deform_gpu.rs`). Le nœud ne réécrit pas les sommets : il ajoute une déformation à
la pile, et un maillage en mode Onde ressort en nuage de points de ses sommets.

Paramètres : `wave_shape` (radiale ou plane), `center`, `axis` (propagation, forme plane),
`direction` (nul : radiale, ou l'axe en forme plane), `wavelength`, `phase` (degrés), `speed`
(unités par seconde), `amplitude`, `attenuation` (perte par unité de distance au centre),
`impulse` (un seul anneau de largeur `ring_width` au lieu d'un train). Le mode par défaut
(bruit, torsion, flexion, gonflement) reste un calcul sur le processeur qui garde les triangles.

## Rendu 3D (`texture.render3d`)

Entrées : `object1`, `object2`... (géométries, chacune avec ses instances), `lumiere1` à
`lumiere4`, `camera` (canaux de la Caméra 3D), `environnement` (texture équirectangulaire).
Sortie : `sortie` (Texture, à la résolution du nœud comme tout nœud Texture).

Chaque entrée objet est **un appel de dessin (nœud Instances) coûte un appel, pas 1 000. Le nombre d'objets n'est pas limité en pratique :
le nœud présente 16 entrées, puis une de plus à chaque fois que la dernière est reliée
(`object17`, `object18`...). Pour des copies d'une même forme, préférez les instances.
(nœud Instances) coûte un appel, pas 1 000. Pour plus de 16 objets distincts, multipliez les
instances ou dessinez plusieurs rendus et mélangez-les.

| Paramètre | Effet |
|---|---|
| `profondeur` | test de profondeur (occlusion correcte). Désactivé : le dernier objet recouvre les précédents |
| `proche`, `loin` | plans de découpe de la caméra |
| `fond`, `environnement` | couleur d'effacement ; une texture reliée à `environnement` la remplace si `environment_background` est coché (projection équirectangulaire dans la direction de chaque pixel, `environment_intensity` la module) |
| `environment_intensity`, `environment_rotation`, `environment_background` | éclairage d'environnement (voir ci-dessous) : intensité, rotation autour de la verticale (degrés), environnement affiché en fond (ciel) ou couleur `fond` |
| `brouillard`, `brouillard_couleur` | densité (0 : aucun) ; la couleur d'un pixel tend vers celle du brouillard selon `1 - exp(-densité x distance)` |
| `halo`, `halo_rayon` | halo additif des objets émissifs (bloom simple) : l'émission est rendue seule dans une deuxième cible, floutée (gaussienne séparable à 9 prises, deux itérations, demi-résolution) et ajoutée à l'image. Intensité 0 ou aucun objet émissif : aucune passe supplémentaire |
| `msaa` | Aucun ou MSAA x4 (cibles couleur, émission et profondeur multi-échantillonnées, résolues dans la texture de sortie) |
| `eclairage_defaut` | sans lumière reliée : une ambiante douce et un soleil fixe. Désactivé : seules l'émission et les lumières reliées éclairent |
| `azimut`, `elevation`, `distance`, `champ`, `cible_x/y/z`, `rotation` | caméra du nœud (orbitale), comme Relief 3D et Lidar |

### Éclairage d'environnement (IBL)

Une texture équirectangulaire reliée à `environment` (une image `.hdr` ou `.exr` lue par
`texture.image`, qui garde ses valeurs au-delà de 1 dans une sortie RGBA 16 bits flottant, ou
toute texture du graphe) éclaire les objets : irradiance diffuse (intégrale pondérée par le
cosinus, 32 x 16) et reflet spéculaire préfiltré par rugosité (GGX, 256 x 128 et six niveaux de
mip, de la rugosité 0 à 1), combinés par la table BRDF de la somme séparée (64 x 64, calculée une
fois). Ces cartes ne sont recalculées que si la texture d'environnement change (autre texture ou
nouvelle version du nœud amont), jamais quand la caméra ou la rotation bougent. Avec un
environnement, l'éclairage par défaut n'est pas ajouté : les lumières reliées s'ajoutent à
l'environnement. Sans environnement, le module des objets ne contient pas ce code et le rendu
est identique au pixel près à celui d'avant.

### Sorties `depth` et SSAO

Le nœud publie aussi une sortie `depth` : profondeur linéaire normalisée (0 au plan proche, 1 au plan lointain, dans R, V et B ; le fond vaut 1). Une passe plein écran la calcule à partir du tampon de profondeur. Le nœud **Occlusion ambiante** (`texture.ssao`) la prend en entrée avec les mêmes `near`, `far`, `fov` et décalage (`shift_x`, `shift_y`, lus sur l'entrée `camera` si elle est reliée, comme le Rendu 3D) ; il reconstruit les normales depuis la profondeur, calcule l'occlusion en demi-résolution (rayon, intensité, biais, échantillons) puis la floute (flou bilatéral séparable, qui s'arrête aux contours). Il multiplie l'image reliée à `image`, ou affiche l'occlusion seule.

### Caméra

Si l'entrée `camera` est reliée à un nœud **Caméra 3D** (`channels.camera3d`), ses canaux
(`azimut`, `elevation`, `distance`, `champ`, `cible_x`, `cible_y`, `cible_z`) remplacent les
paramètres de caméra du nœud : plusieurs rendus reliés à la même Caméra 3D regardent la même
scène. Sinon, les paramètres du nœud pilotent la caméra, rotation automatique comprise.

### Projections 360 (dômes, VR)

Le paramètre `projection` vaut Perspective par défaut. Les trois autres choix dessinent la scène
en 6 faces d'un cube aligné sur la caméra, depuis sa position, puis les reprojettent en une passe
(le champ de la caméra ne sert pas) :

- **Équirectangulaire 360** : le centre de l'image regarde devant la caméra (format 2:1 conseillé,
  même convention que l'entrée `environment`) ;
- **Fisheye (dôme)** : dans le cercle inscrit, transparent autour ; `fisheye_angle` de 180 à 360° ;
- **Cubemap en croix** : grille 4 x 3 (haut ; gauche, devant, droite, derrière ; bas).

Le halo est appliqué après la reprojection (pas de couture) et la sortie `depth` donne alors la
distance à la caméra. Le coût est celui d'environ six rendus à la taille d'une face.

Le nœud `texture.projection` convertit une image (vidéo 360 par exemple) entre vue perspective,
équirectangulaire, fisheye et cubemap en croix, avec une orientation (`yaw`, `pitch`, `roll`).
Sa résolution se règle avec les paramètres de texture du nœud.

### Limites

- Objets opaques uniquement (pas de transparence, pas de réflexions entre objets : seul
  l'environnement se reflète). Ombres portées des lumières
  directionnelles et des projecteurs seulement.
- 4 lumières par rendu (les objets ne sont bornés que par la mémoire).
- Le déplacement ne recalcule pas les normales lissées.
- MSAA : 1 ou 4 échantillons (4 est garanti par WebGPU pour les formats RGBA 8 et 16 bits flottants).

## Cadence mesurée

Banc : `cargo test -p projekt-engine --release mesure_cadence -- --ignored --nocapture`
(test `#[ignore]` de `texture_rendu3d.rs`). Sortie 1920 x 1080 en RGBA 16 bits flottant, une
lumière directionnelle, sphères de 1 024 triangles, un objet sur dix émissif, temps GPU de bout
en bout (soumission puis attente de la fin), médiane de cinq fenêtres de 30 images après une
demi-seconde de chauffe. Machine de développement : NVIDIA GeForce RTX 4070 Laptop (Vulkan).

| Scène | Sans MSAA ni halo | MSAA x4 + halo |
|---|---|---|
| 1 objet, 1 instance | 0,11 ms (> 9 000 i/s) | 0,58 ms (1 700 i/s) |
| 50 objets, 50 instances | 0,57 ms (1 750 i/s) | 1,19 ms (840 i/s) |
| 1 objet, 1 000 instances | 0,52 ms (1 900 i/s) | 1,51 ms (660 i/s) |
| 50 objets, 1 000 instances au total | 0,98 ms (1 000 i/s) | 1,88 ms (530 i/s) |

Le coût d'un objet est un appel de dessin et un groupe de liaison ; celui du MSAA x4 et du
halo est surtout fixe à 1080p (cibles x4, deux flous à demi-résolution, une composition).
Tous les cas dépassent donc largement 60 images par seconde.

Réserve : le GPU du poste de développement est partagé avec d'autres processus (des agents
lancent aussi leurs tests). Les chiffres ci-dessus sont ceux des fenêtres où il était libre ;
sous charge, les mêmes scènes ont mesuré de 10 à 30 ms par image. Refaites la mesure sur la
machine de production avant de tabler sur une cadence précise.

## Tests

`texture_rendu3d.rs` vérifie, au pixel près : deux sphères à des profondeurs différentes
s'occultent quel que soit l'ordre des entrées ; sans test de profondeur le dernier objet
recouvre ; l'émission est visible sans lumière (et un objet sans émission est noir) ; les
lumières directionnelle, ambiante et ponctuelle ; la caméra pilotée par un nœud Caméra 3D ;
le halo, le MSAA, le shader de matériau (et son erreur), les textures d'émission et de
déplacement, l'environnement et le brouillard.
