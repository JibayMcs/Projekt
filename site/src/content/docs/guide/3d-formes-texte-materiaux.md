---
title: "3D : formes, texte et matériaux"
description: "Lignes, cercles, balayage, extrusion, texte 3D, matériaux en fil de fer, en points ou par shader, sortie de profondeur et occlusion ambiante."
sidebar:
  order: 17
---

La scène 3D (nœud **Rendu 3D**, `texture.render3d`) se nourrit de géométries. La version 0.5 ajoute des générateurs de formes, un texte en volume, de nouveaux modes de rendu et une passe d'occlusion.

## Générateurs de formes

Tous ont une sortie `output` (la géométrie) et une sortie `preview` (une vignette).

- **Ligne** (`geometry.line`) : une suite de points (`points`, un point `x y z` par ligne, `closed` pour fermer) ou un segment `a` vers `b`. `render` choisit Ruban (largeur `width`, tourné vers `facing`, en général la caméra), Tube (`width`, `radial_segments`) ou Chemin seul, sans surface, pour servir de chemin à un Balayage.
- **Cercle** (`geometry.circle`) : un cercle ou un polygone régulier (`kind`, `sides`), entier ou en arc (`start_angle`, `sweep_angle`). `render` : Rempli, Contour (ruban) ou Chemin seul. Avec `rise`, l'arc monte le long de Z et devient une hélice : reliée à un Balayage, c'est un ressort.
- **Balayage** (`geometry.sweep`) : promène un profil le long d'un chemin (entrées `path` et `profile`). Sans profil relié, un cercle de `radius` ; sinon la forme 2D de l'entrée. `scale_start`, `scale_end` et `twist` font grossir et vriller la forme le long du chemin.
- **Extrusion** (`geometry.extrude`) : donne de l'épaisseur (`depth`) à une forme plate reliée à `shape`, avec un `bevel` (chanfrein) et `smooth_angle` pour l'ombrage.
- **Texte 3D** (`geometry.text`) : un texte en volume : `text`, `font`, `size`, `depth`, `bevel`, `line_spacing`, `align`. `curve_detail` règle la finesse des courbes des lettres.

## Modèles glTF : viser un maillage ou un matériau

**Import glTF** (`geometry.import_gltf`) charge un fichier `.gltf` ou `.glb` (`file`, `scale`) et fusionne toute la scène en une seule géométrie, avec la couleur et la texture de la première partie.

Pour n'en prendre qu'une partie, par exemple l'écran d'un moniteur, remplissez :

- `mesh_filter` : noms de maillages (ou de nœuds glTF) à garder ;
- `material_filter` : noms de matériaux à garder.

Séparez plusieurs noms par des virgules ; `*` remplace n'importe quels caractères (`Screen*`). Les majuscules comptent, et les deux filtres se cumulent. L'info du nœud liste les noms disponibles dans le fichier.

La partie gardée a ses propres UV, sa texture, sa couleur et sa lumière émise. Pour un moniteur, posez deux nœuds sur le même fichier (il n'est lu qu'une fois) :

1. `material_filter` = `ScreenMat`, puis un **Matériau** : reliez votre vidéo à `emission`, et mettez `emission_intensity` à 1. L'image suit les UV de l'écran du modèle.
2. `material_filter` = la liste des autres matériaux, directement vers le **Rendu 3D**.

Avec un **Matériau** sur une partie filtrée, une texture reliée remplace celle du fichier ; sans texture reliée, celle du fichier reste. Son `emission_intensity` vaut 0 par défaut : mettez 1 pour garder la lueur du modèle.

## Matériaux

Le **Matériau** (`geometry.material`) gagne un `render_mode` :

| Mode | Effet |
|---|---|
| Surface | rendu plein, éclairé (le mode d'avant) |
| Fil de fer | les arêtes seulement : `wire_width`, `wire_color`, `wire_edges_only` (les arêtes vives sans les diagonales des triangles) |
| Points | un point par sommet : `point_size`, `point_round`, `point_attenuation` (les points lointains rapetissent) |

Le **Matériau par shader** (`geometry.shader_material`) écrit la surface en WGSL. Le paramètre `code` contient la fonction `material(s: Surface) -> vec4<f32>` ; `p1` à `p8` et `c1`, `c2` sont réglables et modulables comme dans le nœud Shader. `emissive` donne la lumière propre de la surface. Les entrées `color`, `emission` et `displacement` acceptent des textures, et `tex1` à `tex4` sont quatre entrées de texture de plus, lues par le shader.

Le shader voit toujours les mêmes noms : `color_tex`, `emission_tex`, `displacement_tex` (vides si leur entrée n'est pas reliée), `tex1` à `tex4`, et la fonction `sample_tex(t, uv)` qui renvoie la couleur de la texture `t` à la coordonnée `uv` de la surface. Une entrée non reliée est vide : elle renvoie du noir transparent.

```wgsl
fn material(s: Surface) -> vec4<f32> {
    // La texture reliée à tex1, à la position de la surface sur l'objet.
    return sample_tex(tex1, s.uv);
}
```

## Instances : une copie pas comme les autres

Le nœud **Instances** (`geometry.instances`) copie une géométrie des centaines de fois, pour presque le prix d'une seule. Pour un mur d'écrans ou une foule, c'est bien plus léger qu'un objet par copie.

**Placer les copies librement.** Mettez `layout` sur **Points** et reliez une géométrie à l'entrée `points` (un OBJ ou un nuage de points importé, par exemple) : il y a une copie par point. `point_normal` oriente chaque copie selon la normale du point, `point_color` lui donne sa couleur.

**Donner à chaque copie son instant et sa valeur.**

- `time_step` décale chaque copie de la précédente, en secondes ;
- `value` est un nombre libre, commun à toutes les copies ;
- les entrées `times` et `values` reçoivent des canaux : le premier canal va à la première copie, le deuxième à la deuxième, et ainsi de suite (ils reprennent au début s'il en manque) ;
- avec des points, `point_value` et `point_time` lisent en plus une donnée du point (U, V ou une couleur).

**Les lire dans le matériau.** Dans le **Matériau par shader**, la surface `s` contient `s.instance_index` (le numéro de la copie, à partir de 0), `s.instance_time` (son décalage en secondes) et `s.instance_value` (sa valeur).

```wgsl
fn material(s: Surface) -> vec4<f32> {
    // Une teinte par copie, qui clignote à son propre instant.
    let hue = f32(s.instance_index) * 0.13;
    let color = 0.5 + 0.5 * cos(6.283 * (vec3<f32>(hue) + vec3<f32>(0.0, 0.33, 0.67)));
    emissive = color * (0.5 + 0.5 * sin(3.0 * (s.temps + s.instance_time)));
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}
```

## Profondeur et occlusion ambiante

Le **Rendu 3D** a une seconde sortie `depth` : la distance de chaque pixel, de 0 (plan proche) à 1 (plan lointain). Elle sert au **Flou par luminance** (profondeur de champ) ou à l'**Occlusion ambiante** (`texture.ssao`) :

- entrées `depth` (la sortie du rendu) et `image` (la sortie `output` du même rendu) ;
- `near`, `far` et `fov` doivent être les mêmes que ceux du Rendu 3D ;
- `radius` et `intensity` règlent l'ombre dans les creux et les contacts, `samples` la qualité, `blur` le lissage ;
- `show_occlusion` affiche l'occlusion seule, pour régler.

## Exemple : « P2 » en fil de fer devant un tore, avec occlusion

1. Un **Texte 3D** (`text` = `P2`, `depth` 0,45, `bevel` 0,04) vers une **Transformation 3D** puis un **Matériau** en `render_mode` Fil de fer, `wire_color` cyan, `wire_width` 2.
2. Un **Tore** vers une Transformation 3D (`position_y` -0,9, `rotation_x` 70, `scale` 1,3).
3. Les deux vers `object1` et `object2` d'un **Rendu 3D** (`distance` 5, `elevation` 12).
4. La sortie `output` vers l'entrée `image` d'une **Occlusion ambiante**, la sortie `depth` vers son entrée `depth` (`radius` 0,7, `intensity` 1,6).

Le tore plein reçoit des ombres de contact ; le texte, en fil de fer, reste net.

![Un « P2 » en fil de fer devant un tore, avec occlusion ambiante](../../../assets/guide/p2-showcase.png)

Voir aussi [Vidéo, 3D et datamosh](../video-3d-datamosh/) et [Image avancée](../image-avancee/).
