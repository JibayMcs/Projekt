---
title: Script
description: "Calculer des canaux avec quelques lignes de code Rhai dans le nœud Script : gain, mélange, comptage de coups, enveloppe, oscillateur calé sur Ableton."
sidebar:
  order: 29
  hidden: true
---

Quand aucun nœud ne fait exactement ce que vous voulez, le nœud **Script** (`channels.script`) calcule des canaux avec quelques lignes en [Rhai](https://rhai.rs/book/), un petit langage proche de Rust et de JavaScript. Le code se modifie dans la fenêtre de code du nœud, qui souligne les erreurs.

## Ce que reçoit le script

| Nom | Contenu |
|---|---|
| `a`, `b` | les canaux des deux entrées |
| `time`, `dt` | temps, et durée depuis le calcul précédent, en secondes |
| `tempo`, `beats` | tempo d'Ableton et position en noires |
| `beat`, `bar` | avancement de 0 à 1 dans la noire et dans la mesure |
| `playing` | `true` si Ableton joue |
| `state` | une mémoire conservée d'un calcul à l'autre |

La dernière valeur du script donne les canaux de sortie, sous la forme `#{ nom: valeur }`. Ils sortent par ordre alphabétique.

En plus des fonctions de Rhai (`sin`, `abs`, `floor`, `min`, `max`, `PI()`...), vous avez `clamp(x, min, max)` et `lerp(de, vers, t)`, avec des nombres à virgule.

## Exemples

Doubler tous les canaux de l'entrée :

```rust
let out = #{};
for name in a.keys() {
    out[name] = a[name] * 2.0;
}
out
```

Compter les coups d'un canal `kick`, et tourner sur 8 pas :

```rust
let kick = a.kick ?? 0.0;
if kick > 0.5 && (state.previous ?? 0.0) <= 0.5 {
    state.count = (state.count ?? 0) + 1;
}
state.previous = kick;
#{ count: state.count ?? 0, step: (state.count ?? 0) % 8 }
```

Une enveloppe qui monte d'un coup et redescend en une demi-seconde :

```rust
let level = max(a.level ?? 0.0, (state.level ?? 0.0) - dt * 2.0);
state.level = level;
#{ level: level }
```

Un oscillateur calé sur Ableton :

```rust
#{
    pulse: if playing { 1.0 - beat } else { 0.0 },
    wave: 0.5 + 0.5 * sin(beats * PI() / 2.0),
}
```

## À savoir

- Un canal absent vaut `()` : écrivez `a.kick ?? 0.0`.
- Un nom spécial se lit avec des crochets : `a["left/x"]`.
- Une fonction (`fn`) ne voit pas les variables extérieures : passez-les en arguments.
- Le script est recalculé à chaque image seulement s'il lit le temps ou le transport ; sinon, quand ses entrées ou son code changent.
- Le bouton `reset_button` (**Vider l'état**) et un retour en arrière du temps effacent `state`.
- En cas d'erreur, le message indique la ligne, le nœud garde ses dernières valeurs et l'image continue.
- Une boucle sans fin est interrompue automatiquement.
