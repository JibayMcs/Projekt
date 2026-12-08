# Nœud Script (`channels.script`)

Équivalent du Script CHOP de TouchDesigner : un script [Rhai](https://rhai.rs/book/) calcule des canaux. Le code se modifie dans la fenêtre de code du nœud (coloration, complétion, erreurs soulignées).

## Ce que reçoit le script

| Nom | Contenu |
|---|---|
| `a`, `b` | maps des canaux des entrées (vides sans lien) |
| `time`, `dt` | temps et pas depuis le calcul précédent du nœud, en secondes |
| `tempo` | tempo d'Ableton (BPM) |
| `beats` | position d'Ableton en noires |
| `beat`, `bar` | phases de 0 à 1 dans la noire et dans la mesure |
| `playing` | `true` si Ableton joue |
| `state` | map conservée d'un calcul à l'autre |

Sans Projekt Link, `tempo`, `beats`, `beat` et `bar` valent 0 et `playing` vaut `false`.

La dernière valeur du script est la **map des canaux de sortie** : `#{ nom: valeur }`. Les valeurs sont des nombres ou des booléens (0 ou 1) ; une valeur non finie donne 0. Les canaux sortent dans l'**ordre alphabétique** de leurs noms (c'est aussi l'ordre de `a.keys()`).

En plus des fonctions de Rhai (`sin`, `abs`, `floor`, `min`, `max`, `PI()`...) : `clamp(x, min, max)` et `lerp(de, vers, t)`, qui attendent des nombres à virgule.

## Quand le nœud est recalculé

- quand les canaux d'entrée, le code ou un paramètre changent ;
- à chaque image **seulement si le code lit** `time`, `dt`, `tempo`, `beats`, `beat`, `bar`, `playing` ou `timestamp`.

Un script qui compte les images sans lire le temps n'avance donc pas : écrire par exemple `state.t = (state.t ?? 0.0) + dt`.

`state` est vidé par le bouton **Vider l'état** et quand le temps revient en arrière. Modifier le code le conserve.

## Erreurs et limites

Une erreur de compilation ou d'exécution s'affiche sur le nœud sous la forme `rhai:LIGNE:COLONNE: message`. Le nœud garde alors ses derniers canaux, et le rendu continue.

Chaque calcul est limité à 200 000 opérations et 250 ms : une boucle sans fin est interrompue. Les tableaux et les maps sont limités à 10 000 éléments, les chaînes à 100 000 caractères. `sleep`, `eval` et `import` sont désactivés. Le code n'est compilé que lorsqu'il change.

## Pièges de Rhai

- Un canal absent vaut `()` : écrire `a.kick ?? 0.0`.
- Un nom de canal qui n'est pas un identifiant se lit avec des crochets : `a["left/x"]`.
- Une fonction (`fn`) ne voit pas les variables extérieures : les lui passer en arguments.

## Exemples

Recopier l'entrée avec un gain :

```rhai
let out = #{};
for name in a.keys() {
    out[name] = a[name] * 2.0;
}
out
```

Mélanger deux entrées canal par canal, en fondu sur 4 secondes :

```rhai
let t = clamp(time / 4.0, 0.0, 1.0);
let out = #{};
for name in a.keys() {
    out[name] = lerp(a[name], b[name] ?? 0.0, t);
}
out
```

Compter les coups (front montant d'un canal `kick`) :

```rhai
let kick = a.kick ?? 0.0;
if kick > 0.5 && (state.previous ?? 0.0) <= 0.5 {
    state.count = (state.count ?? 0) + 1;
}
state.previous = kick;
#{ count: state.count ?? 0, step: (state.count ?? 0) % 8 }
```

Enveloppe avec montée immédiate et descente d'une demi-seconde :

```rhai
let level = max(a.level ?? 0.0, (state.level ?? 0.0) - dt * 2.0);
state.level = level;
#{ level: level }
```

Oscillateur calé sur le tempo d'Ableton :

```rhai
#{
    pulse: if playing { 1.0 - beat } else { 0.0 },
    wave: 0.5 + 0.5 * sin(beats * PI() / 2.0),
}
```

Moyenne glissante sur les 30 dernières valeurs :

```rhai
let history = state.history ?? [];
history.push(a.x ?? 0.0);
if history.len() > 30 {
    history.remove(0);
}
state.history = history;
let sum = history.reduce(|total, v| total + v, 0.0);
#{ average: sum / history.len() }
```
