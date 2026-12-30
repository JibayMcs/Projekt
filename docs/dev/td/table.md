# Tableau (`channels.table`)

Équivalent du Table DAT de TouchDesigner : un tableau CSV ou TSV dont les lignes pilotent des canaux et fournissent des textes (paroles, titres, crédits).

## Contenu

Saisi dans **Contenu** (plusieurs lignes) ou lu dans un **Fichier** `.csv`, `.tsv` ou `.txt`, qui remplace le contenu s'il est renseigné. Un chemin relatif part du dossier du projet. Le fichier est relu quand sa date ou sa taille change (vérifié au plus deux fois par seconde). Le texte n'est analysé que s'il change, ou si le séparateur ou l'option d'en-tête change.

- **Séparateur** : détecté sur la première ligne (tabulation, puis `;`, `,`, `|` ; aucun des quatre : une seule colonne) ou choisi.
- **Guillemets** : un champ qui commence par `"` peut contenir le séparateur et des retours à la ligne ; `""` est un guillemet. Ailleurs, `"` est un caractère ordinaire.
- **Espaces** : retirés autour d'un champ sans guillemets. Les lignes vides sont ignorées, les lignes courtes complétées par des cellules vides.
- **Noms de colonnes** : première ligne (option), sinon `col1`, `col2`... Un nom vide devient `colN`, un doublon `nom_2`. `row` et `rows` sont réservés (`row_2`, `rows_2`).

## Canaux

Une colonne est **numérique** si toutes ses cellules non vides sont des nombres finis, et qu'il y en a au moins une. Elle donne un canal de son nom ; une cellule vide vaut 0. La virgule décimale (`1,5`) est acceptée quand le séparateur n'est pas la virgule. S'ajoutent `row` (ligne lue) et `rows` (nombre de lignes, en-tête exclu).

La ligne, comptée à partir de 0, vient du réglage **Ligne** (liaison ou expression possibles), ou de l'entrée Canaux quand elle est branchée : le canal nommé, sinon le premier.

| Option | Effet |
|---|---|
| Boucle | la position revient au début après la dernière ligne ; sinon elle s'arrête aux extrémités |
| Interpoler | entre deux lignes, les valeurs sont mélangées (avec Boucle, aussi entre la dernière et la première) ; sinon c'est la ligne du dessous |

## Cellules : `cell`

Dans une [expression](expressions.md) :

```rhai
cell("Paroles", ch("Paroles", "row"), "texte")
```

`cell(nœud, ligne, "colonne")` rend toujours le **texte** de la cellule, tel qu'il est écrit. Pour un nombre, lire le canal avec `ch`.

- `nœud` suit les règles de `ch` (nom littéral, même niveau, renommage, copie, dépendance, boucle refusée), mais ne désigne que des nœuds Tableau.
- `ligne` est un entier à partir de 0 (un nombre à virgule est arrondi vers le bas). Elle ne boucle pas.
- Ligne ou colonne absente, tableau jamais lu : le réglage garde sa valeur saisie et l'avertissement dit ce qui manque.

Sur un nœud Texte, poser l'expression sur le réglage **Texte**.

## Limites et erreurs

10 000 lignes, 128 colonnes, 4 Mio. Au-delà, guillemet non refermé, fichier illisible ou canal d'entrée absent : erreur sur le nœud, qui garde ses derniers canaux et cellules valides. Une cellule de plus de 10 000 caractères dépasse le budget des expressions.

## Code

- `crates/projekt-graph/src/nodes/channels_table.rs` : réglages.
- `crates/projekt-engine/src/operators/channels_table.rs` : analyse, choix de ligne, tests.
- `crates/projekt-engine/src/expressions.rs` : `cell` ; le tableau analysé est partagé par l'état du nœud (`Operator::table`).
