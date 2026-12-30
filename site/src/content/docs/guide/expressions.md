---
title: Expressions
description: "Calculer un réglage par une formule : temps, tempo d'Ableton, canaux d'un autre nœud, cellules d'un tableau, avec les pièges à éviter et des exemples."
sidebar:
  order: 30
  hidden: true
---

Une **expression** calcule un réglage par une formule, au lieu de garder la valeur saisie. Elle s'écrit en [Rhai](https://rhai.rs/book/), le même petit langage que le nœud [Script](../script/).

```rhai
sin(time) * 0.5 + ch("Analyse", "bass")
```

## Écrire une expression

- Au bout de la ligne du réglage, cliquez sur l'icône de lien, puis **Calculer par une expression (=)**.
- Ou tapez `=` au début d'un champ numérique, suivi de la formule.
- **Entrée** valide, **Maj+Entrée** passe à la ligne, **Échap** abandonne, **Ctrl+Espace** propose les noms (nœuds, canaux, fonctions).

Une couleur ou un vecteur accepte une expression entière, ou une expression par composante (`R`, `G`, `B`, `A`, `X`, `Y`, `Z`). Un réglage porte une liaison à un canal **ou** une expression : poser l'une remplace l'autre, et Ctrl+Z rend celle d'avant.

## Ce que voit une expression

| Nom | Contenu |
|---|---|
| `time`, `dt` | le temps, et la durée depuis le calcul précédent, en secondes |
| `tempo`, `beats` | tempo d'Ableton et position en noires |
| `beat`, `bar` | avancement de 0 à 1 dans la noire et dans la mesure |
| `playing` | `true` si Ableton joue |
| `value` | la valeur saisie du réglage |
| `ch("nœud", "canal")` | la valeur d'un canal d'un autre nœud |
| `cell("tableau", ligne, "colonne")` | le texte d'une cellule d'un nœud [Tableau](../canaux-avances/#tableau-channelstable) |

S'y ajoutent les fonctions de Rhai (`sin`, `abs`, `floor`, `min`, `max`, `PI()`...), `clamp(x, min, max)` et `lerp(de, vers, t)`. Sans Ableton, `tempo`, `beats`, `beat` et `bar` valent 0 et `playing` vaut `false`.

## Les pièges de Rhai

- **La division entre entiers est entière** : `1 / 2` vaut 0. Écrivez `1.0 / 2`. Attention, `value` est un entier sur un réglage entier.
- **Le nom du nœud est écrit en toutes lettres**, entre guillemets droits : `ch(nom, "bass")` est refusé. Les guillemets typographiques (« » ou “ ”) ne marchent pas.
- **Le nœud cité doit être au même niveau** que le réglage (même composant) et avoir une sortie de canaux.
- **Noms en double** : après une duplication, deux nœuds peuvent porter le même nom. L'éditeur propose alors les écritures possibles, par exemple `ch("LFO#12", "value")`.
- **Pas d'horloge machine** : `timestamp`, `sleep`, `eval` et `import` sont désactivés. Utilisez `time`.
- **Budget** : une expression est limitée à 5 000 opérations et 10 000 caractères.

Le renommage d'un nœud réécrit les expressions qui le citent. Si le nœud cité est supprimé, ou si la formule est en erreur (syntaxe, canal absent, mauvais type, résultat non fini), le réglage garde sa valeur saisie, le nœud affiche un avertissement et l'image continue. Le résultat est ramené dans les bornes du réglage.

## Exemples avec Ableton

Ajoutez les nœuds de la catégorie Ableton (voir [Ableton Live avec Projekt Link](../../musique/ableton-link/)) et donnez-leur le nom utilisé dans la formule. Ici, un **Ableton notes** renommé `Kick`, un **Ableton niveau** renommé `Basse` et un **Ableton macros** renommé `Macros`.

| Effet | Expression |
|---|---|
| l'échelle gonfle à chaque kick | `value + ch("Kick", "value") * 0.5` |
| un flash à chaque temps, seulement quand Ableton joue | `if playing { 1.0 - beat } else { 0.0 }` |
| une rotation d'un tour par mesure | `bar * 360.0` |
| une oscillation de deux temps | `0.5 + 0.5 * sin(beats * PI())` |
| la luminosité suit la piste de basse | `clamp(value + ch("Basse", "rms") * 2.0, 0.0, 1.0)` |
| la macro 1 d'Ableton règle une teinte | `ch("Macros", "macro1")` |
| un changement d'image toutes les quatre mesures | `floor(beats / 16.0) % 4.0` |

Sans Ableton, un nœud **Analyse audio** renommé `Analyse` fait le même travail : `value * (1.0 + ch("Analyse", "bass_attack"))`.

## Claude et MCP

Claude pose et retire des expressions avec `set_expression` et `remove_expression`, et lit les erreurs avec `get_errors`. Voir [Claude et MCP](../../ia/).
