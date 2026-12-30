# Expressions sur les réglages

Équivalent des expressions de TouchDesigner : un réglage peut être calculé par une formule [Rhai](https://rhai.rs/book/), le langage du nœud Script, au lieu de garder la valeur saisie.

```rhai
sin(time) * 0.5 + ch("Analyse", "kick")
```

La saisie dans le panneau de paramètres est décrite dans le guide du site (page Expressions) ; son code est dans `crates/projekt-app/src/expression_field.rs`.

## Ce que voit une expression

| Nom | Contenu |
|---|---|
| `time`, `dt` | temps et pas depuis le calcul précédent de l'expression, en secondes |
| `tempo`, `beats`, `beat`, `bar`, `playing` | transport d'Ableton, comme dans le nœud Script (0 et `false` sans lui) |
| `value` | valeur saisie du réglage (ou de la composante) |
| `ch("nœud", "canal")` | valeur d'un canal d'un autre nœud |
| `cell("tableau", ligne, "colonne")` | texte d'une cellule d'un nœud Tableau, voir [table.md](table.md) |

S'y ajoutent les fonctions de Rhai, `clamp(x, min, max)` et `lerp(de, vers, t)`. Les nombres entiers sont acceptés partout : `clamp(x, 0, 1)`, `sin(2)`.

Attention à la division de Rhai : `1 / 2` vaut 0 entre deux entiers. `value` est un entier sur un réglage entier. Écrire `1.0 / 2`.

## Réglages concernés

Les clés sont celles des liaisons (`split_binding_key`), plus les composantes de vecteur : `scale`, `color`, `color.r`, `position.x`...

| Type | Résultat attendu |
|---|---|
| `Float`, `Int` | un nombre (arrondi pour `Int`), un booléen vaut 0 ou 1 |
| `Bool` | un booléen, ou un nombre (vrai à partir de 0,5) |
| `Vec2`, `Vec3` | un nombre pour toutes les composantes, ou un tableau de 2 ou 3 nombres |
| `Color` | un nombre (l'alpha saisi est gardé), ou un tableau de 3 ou 4 nombres |
| composante | un nombre |
| `Text` | une chaîne |

Le résultat est ramené dans les bornes du réglage. Sont refusés : les listes de points, le Replicator et les nœuds structurels (composants et leurs ports).

Une clé porte une liaison **ou** une expression : poser l'une remplace l'autre, et l'annulation rend celle d'avant. Une composante l'emporte sur le réglage entier, quel que soit ce qui pilote chacun.

## Les nœuds cités

Le nom est résolu en identifiant quand l'expression est posée (`Graph::parse_expression`). Ensuite, **l'identifiant fait foi**, pas le nom.

- **Niveau** : le nom est cherché parmi les nœuds du même niveau que le réglage, comme la source d'une liaison. Le même nom à un autre niveau ne gêne pas. S'il n'existe qu'ailleurs, l'erreur le dit.
- **Noms en double** : deux nœuds du même niveau avec ce nom et une sortie Canaux donnent une erreur d'ambiguïté, qui propose les écritures possibles : `ch("LFO#12", "value")`. Un nœud dont le nom entier est `LFO#12` passe avant.
- **Modification** : un nom déjà cité par l'expression en place garde son nœud, même si un doublon est apparu depuis (après un Dupliquer, par exemple).
- **Guillemets, accents** : le nom suit l'écriture des chaînes de Rhai, `ch("Été \"live\"", "kick")`. Le renommage écrit lui-même les échappements.
- **Nom littéral obligatoire** : `ch(nom, "kick")` est refusé, car un nom calculé ne pourrait pas être suivi.

| Geste | Effet |
|---|---|
| Renommer | le texte est réécrit ; annuler remet le texte exact d'avant |
| Supprimer le nœud cité | l'expression reste, le réglage reprend sa valeur saisie et l'avertissement nomme le nœud ; annuler rétablit tout |
| Copier, dupliquer avec la source | la copie lit la copie |
| Copier, dupliquer sans la source | la copie lit l'original s'il est au même niveau, sinon le nœud de ce nom à l'arrivée, sinon aucun (expression gardée, avertissement) |
| Grouper | identifiants inchangés ; refusé si l'expression traverserait la frontière, comme une liaison |
| Fichier de composant | les identifiants suivent ; une source hors du composant est perdue, avec avertissement |
| Replicator | chaque copie lit les nœuds de sa copie |

Après une duplication, deux nœuds du même niveau portent le même nom et le texte ne dit pas lequel est lu. `describe_node` (MCP) donne l'identifiant de chaque nœud cité.

Une citation est une dépendance d'évaluation : le nœud cité est calculé d'abord, et une expression, une liaison ou un lien qui fermerait une boucle est refusé avec un message.

## Fichier

```json
"expressions": {
  "scale": { "text": "4 + ch(\"LFO\", \"value\")", "sources": [1] }
}
```

`sources` suit l'ordre des citations ; `null` marque un nœud absent du projet. Le champ `expressions` n'est écrit que s'il y en a : un projet sans expression est réécrit à l'identique. Si le nombre de sources ne correspond pas au texte (fichier modifié à la main), les noms sont résolus à nouveau.

## Calcul

Le code est dans `crates/projekt-engine/src/expressions.rs`, qui contient aussi ce que partage le nœud Script : moteur Rhai verrouillé, variables de temps, détection du temps, position des erreurs.

- **Compilation** : une fois par texte, jamais à chaque image. Les noms cités sont remplacés par leur rang (complété par des espaces, pour garder les positions d'erreur), donc les copies d'une expression partagent le même code compilé.
- **Réévaluation** : seulement si un nœud cité a un nouveau résultat, si la valeur saisie change, ou à chaque nouvel instant si le texte lit le temps ou le tempo.
- **Preuve** : `two_hundred_still_expressions_are_computed_once` compte compilations et évaluations.
- **Nœud** : il n'est recalculé que si la valeur obtenue change.
- **Budget** : 5 000 opérations (200 000 pour le nœud Script), 256 éléments, 10 000 caractères. Il n'y a pas de limite en temps réel : elle rendrait un export dépendant de la machine. `timestamp`, `sleep`, `eval` et `import` sont désactivés pour la même raison.
- **Fondus de presets** : l'expression l'emporte, comme une liaison. Pendant le fondu, `value` est la valeur intermédiaire, pour que `value * 2` suive le fondu sans saut.

## Erreurs

Erreur de syntaxe, canal absent, nœud supprimé, mauvais type, résultat non fini, budget dépassé : le réglage garde sa valeur saisie, le nœud affiche un avertissement (`Engine::warning`) et le rendu continue. `Engine::expression_error(nœud, clé)` donne la position et le message, pour souligner l'erreur dans un éditeur.

Une erreur est mémorisée comme une valeur : elle n'est pas recalculée à chaque image. La syntaxe n'est vérifiée qu'au calcul ; à la pose, seuls le réglage et les nœuds cités sont contrôlés.
