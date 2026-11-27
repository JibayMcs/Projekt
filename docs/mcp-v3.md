# Serveur MCP de Projekt (v3)

La crate `crates/projekt-mcp` expose le graphe de Projekt à un agent (Claude Code, etc.) par le
protocole MCP, en **HTTP streamable local**. L'agent lit le graphe, le modifie par lots
atomiques, vérifie le résultat (erreurs, image) et annule.

## Architecture

Le serveur **ne touche jamais le graphe**. Chaque outil envoie une `Requete` par un canal ; l'application
la traite sur son propre thread, en implémentant le trait `Hote`, et répond :

```rust
let (serveur, pont) = projekt_mcp::demarrer(projekt_mcp::port_par_defaut())?;
// ... dans la boucle de l'application, une fois par image :
pont.traiter(&mut hote); // hote : impl projekt_mcp::Hote
```

Toute modification passe ainsi par `History`, l'unique API de modification de `projekt-graph` (annulation
et lots atomiques). `projekt_mcp::appliquer_commandes(&mut history, commandes)` fait le travail pour
`Hote::appliquer` : validation à blanc de tout le lot sur une copie, puis application en **une seule entrée
d'historique** (un `undo` annule le lot entier). Si une commande est invalide, rien n'est appliqué et les
erreurs sont listées par commande.

Le trait `Hote` : `graphe`, `appliquer`, `erreurs`, `snapshot`, `annuler`, `refaire`, et `ableton`
(optionnel, `None` par défaut). `png_borne` encode et réduit une image pour `snapshot`.

## Port

`127.0.0.1:47811`, surchargé par la variable d'environnement `PROJEKT_MCP_PORT`. Le point d'entrée est
`http://127.0.0.1:47811/mcp`. Le serveur n'écoute que sur la boucle locale.

## Configuration de Claude Code

Entrée `.mcp.json` (à la racine du projet, ou `claude mcp add --transport http projekt http://127.0.0.1:47811/mcp`) :

```json
{
  "mcpServers": {
    "projekt": {
      "type": "http",
      "url": "http://127.0.0.1:47811/mcp"
    }
  }
}
```

Projekt doit être lancé (et son serveur MCP activé) avant que Claude Code s'y connecte.

## Outils

| Outil | Rôle |
| --- | --- |
| `describe_capabilities` | Types de nœuds du registre (ports, paramètres, plages, libellés, catégories) et format des commandes. |
| `get_graph` | Graphe courant en JSON, composant courant, possibilité d'annuler / refaire. |
| `apply_commands` | Lot atomique de commandes ; renvoie les ids créés, ou les erreurs de validation sans rien appliquer. |
| `create_shader` | Crée un nœud shader WGSL (`texture.shader`) ou GLSL (`texture.glsl`) avec son code ; renvoie son id et l'erreur de compilation éventuelle. |
| `get_errors` | Erreurs par nœud (évalue le graphe d'abord). |
| `snapshot` | Image PNG d'un nœud (`noeud`) ou de la sortie, en contenu image MCP ; `taille_max` borne le plus grand côté (512 par défaut, 2048 au plus). Sans GPU, renvoie une erreur claire. |
| `undo` / `redo` | Annule / rétablit la dernière modification. |
| `get_ableton` | Instantané de l'état Ableton (Projekt Link) s'il est disponible : `{"disponible": false}` sinon. |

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

`cargo test -p projekt-mcp` : un vrai client rmcp appelle chaque outil d'un serveur branché sur un hôte en
mémoire (graphe et `History` réels, rendu headless via `projekt-engine`). Sans adaptateur GPU, les tests
échouent, sauf avec `PROJEKT_SANS_GPU=1` : le rendu est alors sauté et `snapshot` renvoie son erreur claire.
