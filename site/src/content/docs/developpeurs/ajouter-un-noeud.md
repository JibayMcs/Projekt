---
title: Ajouter un nœud
description: Ajouter un type de nœud à Projekt, de sa définition à sa référence.
---

Un type de nœud tient en deux fichiers, sans modifier aucune liste centrale :

| Quoi | Où | Déclaré par |
| --- | --- | --- |
| Définition (ports, paramètres, libellés) | `crates/projekt-graph/src/noeuds/<fichier>.rs` | `definir_noeud!(fonction)` |
| Opérateur (calcul GPU ou CPU) | `crates/projekt-engine/src/operateurs/<fichier>.rs` | `operateur!("kind", Type)` ou `plein_ecran!("kind", Type)` |

Un `build.rs` dans chacun des deux crates fait de chaque fichier `*.rs` de ces dossiers un
module : il n'y a pas de `mod` à écrire. Les macros déposent la définition et la fabrique
dans des registres distribués (crate `inventory`). `Registry::builtin()` et
`projekt_engine::fabrique(kind)` les retrouvent au démarrage. Le moteur ne connaît aucun nom
de nœud : il crée un opérateur par nœud du graphe.

Le test `chaque_noeud_du_registre_a_un_operateur_et_inversement` (projekt-engine) échoue si une
définition n'a pas d'opérateur, ou l'inverse.

## Conventions

- **Identifiant (`kind`)** : `famille.nom` en minuscules, sans accents (`texture.flou`,
  `valeur.lfo`). Il est écrit dans les fichiers `.projekt` : une fois publié, il ne change plus,
  pas plus que les identifiants de ports et de paramètres.
- **Nom des fichiers** : le kind avec `_` à la place du point (`texture_flou.rs`), le même dans
  les deux crates.
- **Catégorie** : `Texture`, `Canaux`, `Geometrie`, `Valeur`, `Sortie`, `Composant` ou `Ableton`.
  Le menu d'ajout et la référence s'en servent.
- **Textes** en français (libellés, commentaires, messages d'erreur).
- **Préfixe `tex_` réservé** : les paramètres communs de résolution et de format le portent.

## 1. La définition (projekt-graph)

Exemple réel, `crates/projekt-graph/src/noeuds/texture_mix.rs` :

```rust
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

- `avec_entree(nom, type)` : entrée obligatoire. Non reliée, l'évaluation met le nœud en erreur
  et il garde sa dernière image ; l'opérateur n'est pas appelé.
- `avec_entree_optionnelle(nom, type)` : l'opérateur est appelé même sans lien.
- `avec_sortie(nom, type)` : la sortie principale d'un nœud Texture s'appelle `sortie`.
- `avec_parametre(ParamDef)` : `ParamDef::new(id, libelle, defaut)`, puis au besoin
  `.plage(min, max)` (vérifiée à chaque modification et au chargement), `.unite("Hz")`, ou
  `.choix(&["Sinus", "Triangle"])` (paramètre `Int` affiché en liste déroulante).
- `avec_canal(nom)` : déclare un canal publié, pour un nœud Canaux dont les noms sont fixes. La
  référence les liste (voir plus bas).
- `.structurel()` : réservé aux nœuds qui organisent le graphe sans calcul (composant, entrée et
  sortie de composant). Ils n'ont pas d'opérateur.

Types de valeurs : `Float`, `Int`, `Bool`, `Vec2`, `Vec3`, `Couleur` (RGBA linéaire), `Texte`.

### Résolution et format : rien à faire

Tout nœud qui a une sortie Texture reçoit automatiquement quatre paramètres communs
(`crates/projekt-graph/src/resolution.rs`) : `tex_resolution` (Héritée de l'entrée, Projet ou
Fixée), `tex_largeur` et `tex_hauteur` (mode Fixée), `tex_format` (16 bits flottant ou 8 bits).
« Héritée » prend la résolution de la première entrée Texture reliée, dans l'ordre des entrées
de la définition : l'ordre de vos entrées décide donc de qui l'on hérite.

## 2. L'opérateur (projekt-engine)

### Cas courant : une passe plein écran

La plupart des nœuds Texture sont un fragment WGSL appliqué à toute l'image. Exemple réel,
`crates/projekt-engine/src/operateurs/texture_mix.rs` :

```rust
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

Le moteur place un en-tête avant `FRAGMENT` : les uniformes `u` (`u.p`, `u.q`, `u.r` remplis par
`uniformes()`, et `u.globales` = temps, largeur, hauteur, pas de temps), un sampler `smp`, une
`texture_2d<f32>` par nom d'entrée, et la structure `SortieSommet { pos, uv }`. Si le résultat
dépend du temps, ajoutez `fn temporel(params) -> bool` qui renvoie vrai ; sinon le nœud n'est
recalculé que si ses paramètres, ses entrées ou sa résolution changent.

### Cas général : implémenter `Operateur`

Pour tout ce qui n'est pas une passe unique (effacement, valeur CPU, relais, état d'une image à
l'autre, plusieurs passes), implémentez le trait `Operateur`
(`crates/projekt-engine/src/operateur.rs`) : `evaluer` rend un `Resultat` (`Image`, `Valeur`,
`Canaux`, `Geometrie`, `Relais`, `Inchange`) ou une erreur, que l'éditeur affiche sur le nœud.
Une instance est créée par nœud et garde son état (image précédente, décodeur, pipeline).
L'enregistrement se fait par `operateur!("kind", Type)` si `Type` implémente `Default`, sinon
par `operateur!("kind", fabrique = ma_fonction)`.

Les canaux renvoyés par `Resultat::Canaux(vec![(nom, valeur)])` sont lus en aval par
`ctx.canal(port, nom)`. Quand leurs noms sont fixes, déclarez-les aussi avec `avec_canal` :
c'est cette liste que la référence publie.

## 3. La description dans l'interface et dans la référence

Le panneau Bibliothèque de l'application affiche une description par type. Elle est écrite à la
main dans `crates/projekt-app/src/catalogue.rs`, dans la fonction `description`, pour les nœuds
connus. Un type absent de cette liste reçoit une description déduite de ses ports : ajoutez-y
une ligne pour votre nœud.

La référence du site, elle, vient du même registre. Elle se régénère avec :

```sh
sh site/scripts/catalogue.sh
```

Ce script lance `projekt --catalogue-json site/src/data/catalogue.json`, sans fenêtre ni GPU.
Le fichier est versionné : committez-le avec le nœud. La page de la catégorie se construit au
build du site.

## 4. Vérifier

```sh
sh scripts/check-rust.sh
```

Ajoutez un test ciblé dans le fichier du nœud (le module `tests` du fichier) si le comportement
le justifie. Pour voir le rendu, `projekt --snapshot projet.projekt sortie.png` rend un projet
sans ouvrir de fenêtre (voir [Essais](../essais/)).
