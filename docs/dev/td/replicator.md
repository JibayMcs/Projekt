# Replicator : dupliquer un composant N fois

Équivalent du Replicator COMP de TouchDesigner : N copies d'un composant modèle, chacune avec son
index, sans dupliquer le contenu dans le fichier du projet.

## Utilisation

1. Grouper en composant ce qu'il faut dupliquer : c'est le **modèle**.
2. Dans le modèle, ajouter un nœud **Index de copie** (`component.replicator_index`) et lier ses
   canaux aux paramètres à faire varier (couleur, position, vitesse...) :
   - `index` : 0 à N-1 ;
   - `count` : N ;
   - `fraction` : index / (N - 1), 0 pour une seule copie (pratique pour un dégradé de 0 à 1).
3. Au même niveau que le modèle, ajouter un **Replicator** (`component.replicator`), choisir le
   modèle dans le panneau (paramètre `template`) et le nombre de copies (`copies`, 1 à 64).

Le Replicator présente :

- les **mêmes entrées** que le modèle : chacune alimente la même entrée de toutes les copies ;
- pour chaque sortie `o` du modèle, une **sortie fusionnée** `o` et une **sortie par copie**
  `o0`, `o1`... `o{N-1}`.

La sortie fusionnée dépend du type :

| Type | Sortie fusionnée |
|------|------------------|
| Texture | `texture.layout` (grille), imbriqué par groupes de 16 au-delà de 16 copies |
| Géométrie | `geometry.merge`, imbriqué par groupes de 4 |
| Canaux, valeur | la copie 0 (les canaux des copies portent les mêmes noms : les fusionner les écraserait) |

Le modèle reste un composant ordinaire : il n'est évalué que si quelque chose lit ses sorties, et
son nœud Index de copie garde alors ses propres valeurs (copie 0 sur 1 par défaut).

## Choix : un nœud plutôt qu'un paramètre `copies` sur le composant

Un paramètre `copies` sur le composant aurait changé le sens de ses sorties selon N et mêlé deux
rôles (le modèle édité et ses instances). Le nœud séparé, comme le Replicator COMP qui désigne un
« master », garde :

- le composant inchangé (ses ports, son aperçu, son export en `.projekt-comp`) ;
- un modèle éditable et prévisualisable pour lui-même ;
- plusieurs Replicators possibles sur le même modèle (des N différents) ;
- aucune exception dans les validations de placement, de regroupement et d'export des
  composants.

## Mise en œuvre

- **Fichier** : seuls le Replicator (`template`, `copies`) et le modèle sont enregistrés. Aucune
  copie n'est écrite, aucun champ nouveau : le format ne change pas.
- **Vue aplatie** (`Graph::expanded`, `crates/projekt-graph/src/replicator.rs`) : le moteur évalue
  une vue où chaque Replicator devient un composant qui contient les N copies du modèle (tout son
  contenu, ses liens internes et ses liaisons de paramètres), ses ports et ses nœuds de fusion.
  Les copies sont des nœuds ordinaires : l'aplatissement existant (`effective_input_ports`,
  `is_structural`, `evaluation_order`) les traverse sans rien de spécial.
- **Identifiants** : les nœuds de la vue aplatie ont un identifiant synthétique (bit de poids fort
  à 1, `replicator::is_synthetic`), dérivé du Replicator, de l'index de copie et du nœud copié.
  Il reste le même d'une révision à l'autre : changer un paramètre ou N garde les caches et états
  du moteur des copies existantes (vidéo, feedback, particules).
- **Index** : chaque copie d'un nœud Index de copie reçoit `index` et `count` en paramètres ;
  l'opérateur publie les canaux. Avec des Replicators imbriqués (un modèle qui contient un
  Replicator et son modèle), c'est le Replicator le plus proche qui fixe l'index : les plus
  profonds sont instanciés d'abord.
- **N en direct** : `copies` est un paramètre ordinaire, modifié par `SetParam` : annulable,
  rejouable. Le Replicator est un nœud structurel : les presets ne capturent pas `copies`. Il n'est
  pas modulable (une liaison
  sur un Replicator est refusée) : les copies sont instanciées à chaque changement du graphe, pas
  à chaque image.

### Performances

- La vue aplatie est calculée au premier appel après un changement du graphe, puis mémorisée
  (`OnceLock` dans `Graph`, vidée par `Graph::apply`). Le moteur la demande à chaque
  `Engine::evaluate` : hors changement, c'est une lecture.
- **Projet sans Replicator** : la vue aplatie est le graphe lui-même (même référence). Le seul
  coût est un parcours des nœuds une fois par révision ; le hash des paramètres mémorisé par nœud
  (`Graph::params_hash`), la révision et le chemin d'évaluation sont inchangés.
- Projet avec Replicator : la vue est reconstruite à chaque révision (copie du graphe et des
  modèles), les hash de paramètres des nœuds synthétiques sont calculés à ce moment-là, jamais par
  image.

## Limites connues

- Le modèle doit être au même niveau que le Replicator. Regrouper l'un sans l'autre, ou supprimer
  le modèle, laisse le Replicator sans ports ; ses liens sont conservés (et rechargés) et
  reprennent vie quand le modèle revient (annulation).
- Renommer une sortie du modèle ne renomme pas les liens du Replicator vers l'ancienne sortie.
- Une sortie par copie liée au-delà de N (après une baisse de N) reste dans le graphe mais
  n'alimente rien ; elle revient si N remonte.
- Un nom de sortie de modèle qui ressemble à une sortie par copie (`a` et `a1`) : la sortie du
  modèle `a1` l'emporte sur la copie 1 de `a`.
- Un `texture.feedback` dont la cible est dans le modèle vise, dans les copies, le nœud du modèle
  (le paramètre `target` est un entier 32 bits, trop court pour un identifiant synthétique).
- La grille fusionnée au-delà de 16 copies est une grille de grilles (groupes de 16).

## Tests

- `crates/projekt-graph/src/replicator.rs` : copies indexées et sorties fusionnées, changement de N
  avec annulation et rétablissement (identifiants des copies conservés), plafond, sérialisation
  (fichier sans copie, rechargement identique, modèle perdu), grilles imbriquées, liaison refusée,
  Replicators imbriqués, graphe sans Replicator.
- `crates/projekt-engine/src/operators/component_replicator_index.rs` : chaque copie évaluée avec
  son index, changement de N (les copies existantes gardent leur identifiant, donc leur état).
