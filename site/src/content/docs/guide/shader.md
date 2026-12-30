---
title: Écrire un shader
description: Créer votre propre effet avec le nœud Shader (WGSL) ou GLSL, avec des exemples courts.
sidebar:
  order: 6
---

Un **shader** est un petit programme qui calcule la couleur de chaque pixel de l'image. Projekt en propose deux nœuds : **Shader** (langage WGSL) et **GLSL** (langage GLSL). Les deux marchent de la même façon. Choisissez celui que vous connaissez, ou WGSL si vous partez de zéro.

Vous n'êtes pas obligé d'écrire du code pour utiliser Projekt. Mais quelques lignes ouvrent beaucoup de possibilités.

## La règle de base

Votre code définit **une fonction `image`**. Projekt l'appelle pour chaque pixel et attend une couleur en retour.

```wgsl
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
    return vec4<f32>(uv, 0.0, 1.0);
}
```

- `uv` : la position du pixel. `(0, 0)` est le coin en haut à gauche, `(1, 1)` le coin en bas à droite.
- `t` : le temps, en secondes.
- Le résultat est une couleur `vec4` : rouge, vert, bleu, opacité, chacun de 0 à 1.

Ce code est celui du nœud neuf : il dessine un dégradé rouge et vert.

## Ce que vous avez sous la main

| Nom | Ce que c'est |
|---|---|
| `p1` à `p16` | seize réglages numériques, ceux du panneau de droite (**Paramètre 1** à **Paramètre 16**) |
| `c1`, `c2` | deux couleurs, réglables dans le panneau (**Couleur 1**, **Couleur 2**) |
| `a`, `b`, `c`, `d` | les quatre images entrantes (entrées facultatives) |
| `sample_texture(a, uv)` | lit la couleur de l'image `a` à la position `uv` (`b`, `c` ou `d` marchent de la même façon) |

Comme `p1` à `p16` sont des paramètres normaux, vous pouvez les **moduler** (voir [Les nœuds et les liens](../noeuds-liens/)) : c'est ainsi qu'un shader réagit à la musique.

Les paramètres `p9` à `p16` et les entrées `c` et `d` s'ajoutent aux autres sans rien changer : un shader écrit avec `p1` à `p8` et `a`, `b` marche toujours de la même façon.

### Lier une couleur à un canal

Chaque couleur (`c1`, `c2`) se lie à un canal comme un réglage numérique, mais **composante par composante** : l'icône de lien au bout de la ligne de la couleur ouvre un menu avec un sous-menu par composante, **R**, **G**, **B** et **A**. Une composante liée prend la valeur du canal (multipliée et décalée, voir [Les nœuds et les liens](../noeuds-liens/)), et les autres gardent la couleur choisie. Pour animer seulement le vert de **Couleur 1** avec un LFO, liez **G** à ce canal ; la couleur choisie reste le point de départ pour R, B et A.

Une couleur déjà liée d'un seul bloc (projets anciens) garde son lien entier, qui se délie avec **Délier** sur sa ligne.

## Exemple 1 : des anneaux animés

```wgsl
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
    // Distance du pixel au centre de l'image.
    let d = distance(uv, vec2<f32>(0.5, 0.5));
    // Une onde qui avance avec le temps ; p1 la décale.
    let v = 0.5 + 0.5 * sin(d * 24.0 - t * 2.0 + p1 * 6.28);
    // Mélange de deux couleurs réglables selon l'onde.
    return mix(c1, c2, v);
}
```

1. Ajoutez un nœud **Shader** (Tab, tapez `shader`).
2. Ouvrez l'éditeur de code avec l'icône de code de l'en-tête du nœud, ou avec le bouton **Ouvrir l'éditeur de code** du panneau de droite. Collez le code dans la fenêtre qui s'ouvre.
3. Reliez la `output` du Shader à une **Sortie écran**.
4. Changez **Couleur 1** et **Couleur 2** : les anneaux changent de teinte. Tournez **Paramètre 1** : ils se décalent.

## Exemple 2 : modifier une image existante

Ici le shader reçoit une image sur l'entrée `a` et la teinte.

```wgsl
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
    // Lit l'image entrante.
    let src = sample_texture(a, uv);
    // p1 règle la force de la teinte (0 = aucune, 1 = totale).
    let teinte = mix(src.rgb, src.rgb * c1.rgb, p1);
    return vec4<f32>(teinte, 1.0);
}
```

Reliez une **Vidéo** ou un **Bruit** à l'entrée `a`. Tournez `p1` de 0 à 1.

## Exemple 3 : une traînée avec la rétroaction

Le shader peut lire l'image précédente si vous reliez la sortie d'un nœud **Rétroaction** à son entrée `b` (voir [Vidéo, scène 3D, rétroaction et datamosh](../video-3d-datamosh/)). On garde 94 % de l'ancienne image et on y ajoute la nouvelle :

```wgsl
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
    let nouveau = sample_texture(a, uv);
    let ancien = sample_texture(b, uv);
    return vec4<f32>(max(nouveau.rgb, ancien.rgb * 0.94), 1.0);
}
```

## L'éditeur de code

Le code s'écrit dans une fenêtre dédiée, pour le WGSL comme pour le GLSL. Elle s'ouvre par l'icône de code de l'en-tête du nœud (info-bulle « Éditer le code ») ou par le bouton **Ouvrir l'éditeur de code** du panneau de droite, qui affiche aussi l'état de la compilation.

- **Fenêtre amarrée** : elle s'ouvre dans la zone d'édition, à environ 60 % de sa taille. Vous pouvez la redimensionner, et la déplacer dans cette zone en faisant glisser sa barre de titre (la ligne du nom et des icônes), et Projekt garde sa taille et sa position pendant la session. Plusieurs nœuds peuvent avoir leur fenêtre ouverte à la fois.
- **Fenêtre détachée** : l'icône de la barre de titre la sort dans une fenêtre séparée, que vous pouvez placer sur un autre écran. L'icône de réintégration la remet dans la zone d'édition. Le bouton de fermeture de la fenêtre séparée la réintègre sans fermer le code ; la croix de la barre de titre ferme la fenêtre.
- **Clavier** : les touches tapées dans la fenêtre sont celles du code. Tab, Suppr, Maj+A ou F ne déclenchent pas les raccourcis du graphe.

Dans l'éditeur :

- **Coloration** : mots-clés, types, fonctions et nombres ont chacun leur couleur, et les numéros de ligne sont affichés à gauche.
- **Erreurs en direct** : quelques instants après votre dernière frappe, le code est compilé. Une erreur est soulignée d'un trait ondulé, marquée dans la marge de gauche ; survolez-la pour lire le message, ou ouvrez la liste des erreurs et cliquez sur une ligne pour y aller.
- **Complétion** : **Ctrl+Espace** propose les mots-clés, les types, les fonctions et les variables du nœud (`p1`, `c1`, `a`...). Flèches pour choisir, **Entrée** ou **Tab** pour accepter, **Échap** pour fermer.
- **Commentaires** : **Ctrl+/** met en commentaire la ou les lignes sélectionnées, ou les retire.
- **Recherche** : **Ctrl+F** ouvre la recherche dans le code, avec les résultats et les boutons Précédent et Suivant.
- **Confort** : **Tab** indente, **Maj+Tab** désindente, la ligne suivante reprend l'indentation, et les parenthèses, crochets et accolades se referment ensemble.

## Si le code a une erreur

Le rendu ne s'arrête pas. Le nœud affiche le message d'erreur, avec le numéro de ligne de **votre** code, et garde sa dernière image valide. Corrigez la ligne : l'image repart.

Une erreur fréquente : oublier le `;` en fin de ligne, ou écrire `0` à la place de `0.0` (WGSL veut des nombres à virgule pour les flottants).

## Le même effet en GLSL

Le nœud **GLSL** attend une fonction `image` aussi, à la syntaxe GLSL :

```glsl
vec4 image(vec2 uv, float t) {
    float d = distance(uv, vec2(0.5));
    float v = 0.5 + 0.5 * sin(d * 24.0 - t * 2.0 + p1 * 6.28);
    return mix(c1, c2, v);
}
```

Les noms sont les mêmes : `p1` à `p16`, `c1`, `c2`. Pour lire une image entrante, écrivez `texture(iChannel0, uv)` pour l'entrée `a`, `texture(iChannel1, uv)` pour `b`, `texture(iChannel2, uv)` pour `c` et `texture(iChannel3, uv)` pour `d`. D'autres noms venus de Shadertoy existent : `iTime` (le temps), `iResolution` (la taille de l'image), `iDt` (le temps depuis l'image précédente).

Si vous avez un code Shadertoy, la fonction `void mainImage(out vec4 fragColor, in vec2 fragCoord)` est aussi acceptée : collez-la telle quelle.

## Boucles infinies

Une boucle sans fin figerait la carte graphique. Projekt les borne : au-delà de **16 384 itérations par pixel** (ou par sommet, ou par thread de compute), la boucle s'arrête, l'image s'affiche et le nœud porte un avertissement. Cela vaut pour les nœuds Shader et GLSL, pour les shaders de matériau 3D (sans avertissement) et pour Compute.

Un shader honnête qui dépasse ce budget (un path tracer à beaucoup d'échantillons, par exemple) est aussi coupé : répartissez le travail sur plusieurs images. La protection borne le nombre d'itérations, pas le temps : une boucle très lourde en haute résolution peut rester lente.

## Compute (`texture.compute`)

Pour les simulations et les automates, le nœud **Compute** exécute un shader compute en WGSL avec une **mémoire conservée d'une image à l'autre**. Votre code définit `fn compute(id: vec3<u32>)` et écrit dans `output`.

```wgsl
// Une traînée : on estompe l'image précédente et on ajoute un point.
fn compute(id: vec3<u32>) {
    let uv = vec2<f32>(id.xy) / resolution;
    let old = textureLoad(previous, vec2<i32>(id.xy), 0);
    let p = 0.5 + 0.3 * vec2<f32>(cos(time), sin(time * 1.3));
    let spot = smoothstep(0.03, 0.0, distance(uv, p));
    let color = max(old.rgb * 0.97, vec3<f32>(1.0, 0.5, 0.2) * spot);
    textureStore(output, id.xy, vec4<f32>(color, 1.0));
}
```

Pour cet exemple, réglez **Exécution** sur **Par pixel**.

| Nom | Contenu |
|---|---|
| `output` | l'image du nœud, à écrire avec `textureStore` |
| `state` | un tableau de `count` éléments `vec4<f32>`, conservé, à zéro au départ |
| `previous` | l'image de la fin de l'image précédente |
| `a` à `d` | les images entrantes |
| `channel(i)`, `channel_count` | les valeurs de l'entrée `channels` |
| `p1` à `p16`, `c1`, `c2`, `time`, `dt`, `frame` | comme dans le nœud Shader |
| `pass_index`, `pass_count`, `resolution`, `count` | le passage en cours et les tailles |

**Exécution** choisit ce que parcourt chaque passage (pixels, éléments, ou les deux à la suite), **Passages par image** va de 1 à 16 et **Remise à zéro** vide la mémoire. Changer le code, un paramètre ou le mode garde la mémoire ; changer sa taille ou la résolution la vide.

À savoir : pas de barrière ni de mémoire de groupe, pas d'opération atomique (deux threads qui écrivent le même élément perdent des valeurs), et le budget de boucles est partagé entre les passages d'une image. Un pixel non écrit garde sa valeur d'avant.

## Aller plus loin

Le projet `examples/v3/demo.projekt` contient un shader complet, « Ondes », à lire et à modifier. Voir [Exemple fourni](../exemples/).
