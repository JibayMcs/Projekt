# Serveur MCP de Projekt (v3)

Projekt expose son graphe à un agent (Claude Code, etc.) par le protocole MCP, en **HTTP streamable
local**. L'agent lit le graphe, le modifie par lots atomiques, vérifie le résultat (erreurs, image)
et annule. Le serveur est **intégré à l'application** : il démarre avec Projekt, sans processus à part.

Crates : `crates/projekt-mcp` (le serveur et les outils, indépendant de l'interface) et
`crates/projekt-app/src/mcp.rs` (l'hôte qui branche le serveur sur l'application).

## Lancement

Au démarrage, Projekt écoute sur `127.0.0.1:47811` (boucle locale uniquement). Il suffit de lancer
l'application : le serveur est actif par défaut.

| Réglage | Effet |
| --- | --- |
| `projekt --sans-mcp [projet]` | Ne démarre pas le serveur pour cette session. |
| `PROJEKT_MCP=0` (ou `false`, `off`, `non`) | Ne démarre pas le serveur (variable d'environnement). |
| `PROJEKT_MCP_PORT=5000` | Écoute sur un autre port (le défaut est 47811). |

Si le port est occupé (une autre instance de Projekt, par exemple), l'application **ne plante pas** :
la barre d'état affiche un message qui indique le port et les moyens de le changer, et l'éditeur
fonctionne normalement sans MCP.

## Configuration de Claude Code

Le dépôt contient un `.mcp.json` d'exemple à sa racine, nommé `projekt-v3` :

```json
{
  "mcpServers": {
    "projekt-v3": {
      "type": "http",
      "url": "http://127.0.0.1:47811/mcp"
    }
  }
}
```

Claude Code le lit quand on ouvre le dépôt. Projekt doit être lancé (et son serveur actif) avant
que Claude Code s'y connecte. Pour un autre port, changer `url` ou utiliser
`claude mcp add --transport http projekt-v3 http://127.0.0.1:<port>/mcp` (configuration utilisateur,
hors du dépôt).

## Architecture

Le serveur **ne touche jamais le graphe**. Chaque outil envoie une `Requete` par un canal ; le thread
de l'application la traite à chaque image, en implémentant le trait `Hote` (`HoteMcp` dans
`projekt-app/src/mcp.rs`), et répond :

```rust
// dans la boucle de l'application (eframe::App::ui), une fois par image :
let mut hote = HoteMcp { history, moteur: Some(&mut moteur), composant, temps };
pont.traiter(&mut hote);
```

Les requêtes sont donc traitées sur le thread de l'interface, entre la lecture des commandes du
Master et l'évaluation de l'image. Toute modification passe par `History`, l'unique API de
modification de `projekt-graph` : `projekt_mcp::appliquer_commandes` valide le lot à blanc sur une
copie, puis l'applique en **une seule entrée d'historique**.

Le trait `Hote` : `graphe`, `appliquer`, `erreurs`, `snapshot`, `annuler`, `refaire`, `canaux`,
`enregistrer`, `ouvrir`, et `ableton` (optionnel). `png_borne` encode et réduit une image pour `snapshot`.

L'hôte de l'application (`HoteMcp`) tient le projet ouvert (`Projet`, avec son historique) et le projet
principal quand une scène est chargée. Une ouverture par un agent (`open_project`) remplace le document
affiché : l'application le réinitialise après le traitement des requêtes de l'image.

## Modifications et annulation

- Une modification faite par un outil apparaît dans l'éditeur à l'image suivante : `Miroir` se
  resynchronise sur le graphe, comme après un geste de l'utilisateur.
- Elle s'annule avec **Ctrl+Z** dans Projekt, et `undo` la défait aussi. Un lot de `apply_commands`
  est une seule étape : un seul Ctrl+Z (ou `undo`) annule tout le lot.
- **Origine des modifications.** Chaque entrée de l'historique (`projekt_graph::History`) porte son
  origine : `Origin::User` (geste à l'écran, raccourcis) ou `Origin::Mcp` (lot d'un outil MCP). Les
  modifications du MCP passent par `History::with_origin(Origin::Mcp, ...)`. Une entrée fusionnée
  d'un geste utilisateur et d'un lot du MCP est de l'origine `Mcp`, par prudence.
- **Annulation par l'agent.** `undo` (et `redo`) n'agissent que si la dernière entrée vient du MCP.
  Sinon ils refusent avec un message clair : la modification est un geste de l'utilisateur, à annuler
  avec Ctrl+Z (ou Ctrl+Maj+Z). `force=true` annule (rétablit) quand même. Ce garde-fou est dans
  `projekt_mcp::annuler_depuis_mcp` et `refaire_depuis_mcp`.
- Un lot invalide n'est pas appliqué du tout (les erreurs sont listées par commande).
- Le code d'un shader tapé dans l'éditeur mais pas encore envoyé (délai de frappe) est envoyé avant
  le traitement des requêtes. Si l'agent modifie le même code dans le même instant, la version
  envoyée en dernier l'emporte.

## Port

`127.0.0.1:47811`, surchargé par `PROJEKT_MCP_PORT`. Le point d'entrée est `http://127.0.0.1:47811/mcp`.
Le serveur n'écoute que sur la boucle locale.

## En-têtes Host et Origin

Protection contre le DNS rebinding, configurée explicitement dans `crates/projekt-mcp/src/serveur.rs`
(rmcp 3.12, `StreamableHttpServerConfig`) :

- `Host` : seuls `localhost`, `127.0.0.1` et `::1` (port libre) sont acceptés. Un autre nom, même
  résolu vers 127.0.0.1, reçoit `403 Forbidden`.
- `Origin` : s'il est présent, seules les origines `http://localhost`, `http://127.0.0.1` et
  `http://[::1]` (tout port) sont acceptées. Un client sans navigateur (Claude Code) n'envoie pas
  d'`Origin` et n'est pas concerné.

Le test `les_hotes_et_origines_etrangers_sont_refuses` vérifie ces refus sur de vraies requêtes HTTP.
Le défaut de rmcp était déjà de ces trois hôtes locaux, mais sans liste d'origines : la liste est
désormais explicite et ne dépend plus de la version de rmcp.

## Outils

| Outil | Rôle |
| --- | --- |
| `describe_capabilities` | Types de nœuds du registre (ports, paramètres, plages, libellés, catégories) et format des commandes. |
| `get_graph` | Graphe courant en JSON, composant courant, possibilité d'annuler / refaire. |
| `apply_commands` | Lot atomique de commandes ; renvoie les ids créés, ou les erreurs de validation sans rien appliquer. |
| `create_shader` | Crée un nœud shader WGSL (`texture.shader`) ou GLSL (`texture.glsl`) avec son code ; renvoie son id et l'erreur de compilation éventuelle. |
| `get_errors` | Erreurs par nœud (évalue le graphe d'abord). |
| `snapshot` | Image PNG d'un nœud (`noeud`) ou de la sortie, en contenu image MCP ; `taille_max` borne le plus grand côté (512 par défaut, 2048 au plus). |
| `get_canaux` | Valeurs courantes des canaux des nœuds Canaux (`noeuds` optionnel : tous par défaut). |
| `undo` / `redo` | Annule / rétablit la dernière modification du MCP. `force` (faux par défaut) permet de passer outre le refus sur un geste de l'utilisateur. |
| `save_project` | Enregistre le projet ouvert, dans `chemin` s'il est donné (`.projekt` uniquement, dossier existant), sinon dans son fichier. Écrase un autre fichier seulement avec `ecraser=true`. |
| `open_project` | Ouvre un fichier `.projekt` à la place du projet courant (refusé si celui-ci a des modifications non enregistrées). |
| `get_ableton` | Instantané de l'état Ableton (Projekt Link) s'il est disponible : `{"disponible": false}` sinon. |

### Rendu (`snapshot`)

L'image est rendue par le moteur de l'application, avec le même temps que l'affichage : c'est le rendu
réel, pas une approximation. Le nœud demandé est évalué à l'instant courant avant d'être lu. Une
lectures (`snapshot`, `get_errors`, `get_canaux`) évaluent au temps de la dernière image. Une évaluation
à ce même temps ne refait que les nœuds dont les entrées ont changé : un nœud qui ne mène à aucune sortie
(ou un nœud de rétroaction déjà évalué dans l'image) n'avance donc pas d'un pas de plus. Un nœud tout juste
ajouté est évalué à la demande, avec ses amonts.

Sans adaptateur GPU, `snapshot` et `get_errors` renvoient une erreur claire ; les modifications et
l'annulation restent disponibles.

### Canaux (`get_canaux`)

Les valeurs viennent du moteur, telles que la dernière image rendue les a produites : aucune évaluation
n'est lancée, les nœuds temporels ne bougent pas. Chaque nœud donne son nom et son type, et chaque canal
son nom et sa valeur :

```json
{"noeuds": [
  {"id": 4, "nom": "LFO grave", "kind": "valeur.lfo", "canaux": [{"nom": "valeur", "valeur": 0.42}]},
  {"id": 7, "nom": "Analyse", "kind": "audio.analyse", "canaux": [{"nom": "basses", "valeur": 0.1}]}
]}
```

`audio.analyse` ne fournit ses canaux qu'avec une entrée audio ouverte : sans entrée, le nœud est listé
avec `canaux` vide. `noeuds` demande des nœuds précis : un identifiant inconnu, ou d'un nœud qui ne produit
pas de canaux, est une erreur. Sans GPU, l'outil répond par une erreur claire.

### Enregistrement et ouverture (`save_project`, `open_project`)

- `save_project` écrit le projet ouvert (ou la scène chargée) dans son fichier, ou dans `chemin` s'il est
  donné (il devient alors le fichier du projet). Le projet principal modifié pendant une scène est enregistré aussi.
  Un `chemin` donné est refusé dans ces cas, sans rien écrire :
  - il ne se termine pas par `.projekt` (la comparaison ne tient pas compte de la casse) ;
  - son dossier parent n'existe pas (le dossier n'est pas créé) ;
  - il existe et n'est pas le projet ouvert (ni la scène ou le projet principal chargés) : il n'est écrasé
    qu'avec `ecraser=true`. Réécrire le projet ouvert ne demande pas `ecraser`.
- `open_project` ouvre un fichier à la place du projet courant. `chemin` doit se terminer par `.projekt`, sinon
  l'ouverture est refusée. Elle est aussi refusée si le projet courant a des modifications non enregistrées,
  pour ne jamais effacer un travail qui n'est que dans la copie de session. Après l'ouverture,
  l'éditeur est réinitialisé comme après « Ouvrir ».
- L'enregistrement automatique (environ 3 secondes après une modification) n'écrit que la copie de
  session : le fichier du projet n'est jamais modifié à son insu. Le fichier est écrit par Ctrl+S, par
  `save_project`, ou une seule fois à la création : un projet lancé sur un chemin qui n'existe pas
  (`projekt mon.projekt`) est créé à ce chemin dès le lancement.

### État Ableton (`get_ableton`)

Quand Projekt Link reçoit l'état d'Ableton Live, `get_ableton` renvoie :

```json
{"disponible": true, "ableton": {
  "tempo": 120.0, "lecture": true, "position": 16.5, "signature": [4, 4],
  "slots": [{"slot": 0, "macros": [0.0, 0.5, ...], "niveau_rms": 0.2, "niveau_crete": 0.6, "genre": "..."}]
}}
```

Seuls les slots présents (dont le dernier `hello` est récent) sont listés. Le contenu vient de l'état
que le moteur reçoit à chaque image, le même que celui de la barre d'état.

### Commandes de `apply_commands`

Chaque commande est un objet avec un champ `op`. Un nœud se désigne par son id (nombre) ou par la
`ref` d'un `ajouter_noeud` placé plus haut dans le même lot, ce qui permet de créer et relier en un seul appel.

```json
{
  "commandes": [
    {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c", "params": {"couleur": [1, 0, 0.2, 1]}},
    {"op": "ajouter_noeud", "kind": "sortie.ecran", "ref": "s", "position": [240, 0]},
    {"op": "relier", "de": {"noeud": "c", "port": "sortie"}, "vers": {"noeud": "s", "port": "entree"}},
    {"op": "regler_parametre", "noeud": "c", "param": "couleur", "valeur": [0, 1, 0, 1]}
  ]
}
```

Opérations : `ajouter_noeud`, `supprimer_noeud`, `relier`, `delier`, `regler_parametre`, `lier_modulation`
(`noeud`, `param`, `source`, `canal`, `echelle`, `decalage`, `plage`), `delier_modulation`, `deplacer_noeud`,
`renommer_noeud`. Les valeurs de paramètres sont du JSON : nombre, booléen, texte, ou tableau de 2 / 3 / 4
nombres (vec2 / vec3 / couleur) ; le genre attendu vient du registre.

Réponse en cas de succès : `{"applique": true, "ids_crees": [{"ref": "c", "id": 1}, ...], "revision": 5}`.
En cas d'erreur (`isError`) : `{"applique": false, "erreurs": [{"index": 1, "message": "..."}]}`.

## Tests

- `cargo test -p projekt-mcp` : un vrai client rmcp appelle chaque outil d'un serveur branché sur un
  hôte en mémoire (graphe et `History` réels, rendu headless si GPU). Couvre l'annulation qui refuse un
  geste de l'utilisateur sans `force` (geste fait avant le serveur, `banc_avec`), `get_canaux`,
  `save_project` et `open_project`.
- `cargo test -p projekt-app --lib` : la politique d'annulation de l'hôte réel (`HoteMcp`), l'ouverture
  refusée sur un projet modifié, et la création du fichier d'un chemin inexistant au lancement (une seule
  fois), et l'enregistrement automatique, qui ne touche pas au fichier ouvert. Refus de chemin : extension
  non `.projekt`, dossier parent absent, écrasement d'un autre fichier sans `ecraser`.
- `cargo test -p projekt-app --test mcp` : l'application lance le serveur (`projekt_app::mcp::lancer`),
  un client rmcp liste les outils, ajoute deux nœuds par un lot, les annule puis les rétablit, sur
  l'hôte réel (`HoteMcp`) traité dans la boucle de test comme dans la boucle d'images. Le test du port
  occupé vérifie le message sans plantage.

Sans adaptateur GPU, les tests de rendu échouent, sauf avec `PROJEKT_SANS_GPU=1` : le rendu est alors
sauté et `snapshot` renvoie son erreur claire. Les modifications, l'annulation et `get_ableton` sont
testées dans tous les cas.
