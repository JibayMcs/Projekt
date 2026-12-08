# Presets et cues

En live, on passe d'un état de scène à l'autre : un **preset** fige les valeurs des paramètres
d'un ensemble de nœuds, un **cue** rappelle un preset avec un fondu, et la **liste de cues** se
joue dans l'ordre avec GO.

## Le modèle

- **Preset** : instantané nommé des valeurs de paramètres d'un ensemble de nœuds. On capture soit
  une sélection de nœuds, soit un composant (tout son contenu, à toute profondeur, est capturé).
  Les nœuds structurels (composants, ports) n'ont pas de valeurs propres.
- **Cue** : un preset + une durée de fondu (en secondes, de 0 à 3600 ; 0 = coupe franche) + une
  courbe (`linear`, `smooth`, `ease_in`, `ease_out`) + un libellé facultatif.
- **Liste de cues** : ordonnée ; GO passe au cue suivant, « Précédent » revient au cue d'avant,
  un clic sur un cue y va directement.

Presets et cues sont enregistrés dans le fichier `.projekt`, sous le champ `show` :

```json
"show": {
  "presets": [{ "id": 1, "name": "Calme", "values": { "4": { "speed": { "Float": 0.2 } } } }],
  "cues": [{ "preset": 1, "fade": 3.0, "curve": "smooth" }],
  "next_preset": 2
}
```

Le champ est absent d'un projet sans presets : les anciens projets se chargent comme avant, et un
projet sans presets s'enregistre à l'identique. Un preset qui cite un nœud supprimé depuis (ou un
paramètre qui n'existe plus) reste lisible : ces valeurs sont simplement ignorées au rappel.

Toute modification passe par une commande du graphe, donc s'annule : `CapturePreset`,
`UpdatePreset` (renommer, recapturer), `MovePreset` (réordonner), `RemovePreset` (emporte les
cues qui le rappellent, rendus par l'annulation), `SetCues` (ajouter, retirer, réordonner,
modifier un cue).

## Le rappel et le fondu

Un rappel (GO, cue, preset) écrit **tout de suite** les valeurs cibles dans le graphe, en une
seule étape d'historique : le fichier et le panneau de paramètres montrent l'état d'arrivée, et
**une seule annulation** revient à l'état d'avant (et arrête le fondu en cours).

Le fondu lui-même ne touche pas au graphe : à chaque image, le lecteur de cues calcule les
valeurs intermédiaires des seuls paramètres du preset et les donne au moteur, qui les utilise à la
place de celles du graphe. Rien n'est recopié, seuls les nœuds concernés sont recalculés, et
seulement pendant le fondu.

Interpolation, selon le type de paramètre :

| Type | Pendant le fondu |
| --- | --- |
| `Float`, `Vec2`, `Vec3`, `Color` | interpolation linéaire, le long de la courbe |
| `Int`, `Bool`, `Text` | **basculés à mi-fondu** (progression de la courbe à 0,5) |

Le choix de la bascule à mi-fondu : un choix (liste), un interrupteur ou un texte change une
seule fois, au milieu de la transition, quand les valeurs continues sont à mi-chemin.

Autres règles :

- un paramètre **lié à un canal** suit toujours son canal ;
- un paramètre modifié pendant le fondu (curseur, annulation, MCP) sort du fondu : sa valeur
  du graphe s'applique aussitôt ;
- un nouveau GO pendant un fondu repart des valeurs affichées à cet instant ;
- un rappel direct de preset (bouton « Rappeler ») ne déplace pas la position dans la liste.

## Le nœud `channels.cue`

Canaux publiés :

| Canal | Valeur |
| --- | --- |
| `cue` | numéro du cue courant (1 = premier, 0 = aucun) |
| `progress` | progression du fondu, de 0 à 1 (1 au repos) |
| `fading` | 1 pendant un fondu |
| `count` | nombre de cues |

Déclenchement, sur un **front montant** (passage au-dessus du `Seuil de front`, 0,5 par défaut) :

- des paramètres `Suivant` et `Précédent` (curseur, ou canal lié par modulation) ;
- des canaux `next` et `previous` de l'entrée facultative (noms réglables) ;
- en **MIDI** : relier un nœud `channels.midi_in` à l'entrée et nommer dans `Canal « suivant »`
  le canal du contrôleur (`cc_20`, `learned` après l'apprentissage) ou `gate` pour une note. Les
  valeurs MIDI sont ramenées entre 0 et 1 et le front se lit au même seuil de 0,5 que le mapping
  MIDI existant (`crates/projekt-engine/src/midi_map.rs`, `NOTE_THRESHOLD`).

La première image après l'ouverture ne déclenche jamais rien. Le nœud est calculé à chaque image,
même s'il n'est relié à aucune sortie.

## Le panneau

Menu **Affichage > Presets et cues** :

- **GO ▶** et **◀ Précédent**, le cue courant et la barre de progression du fondu ;
- **Fondu** : durée et courbe des rappels directs et des nouveaux cues ;
- **Capturer** : enregistre la sélection (ou, sans sélection, le composant ouvert) sous le nom
  saisi ;
- pour chaque preset : double-clic pour **renommer**, **Rappeler**, **Recapturer** (mêmes nœuds,
  valeurs actuelles), **+ Cue**, **↑ ↓** pour réordonner, **✖** pour supprimer ;
- pour chaque cue : clic pour y aller, durée et courbe modifiables, **↑ ↓**, **✖**.

## MCP

- `list_presets` : presets (id, nom, composant, nœuds, nombre de valeurs) et liste de cues ;
- `create_preset` : `{"name": "Calme", "nodes": [4, 7], "cue_fade": 3, "cue_curve": "smooth"}`
  capture et ajoute éventuellement un cue en fin de liste ;
- `recall_preset` : `{"action": "next"}` (GO), `{"action": "previous"}`,
  `{"action": "cue", "cue": 2}`, `{"action": "preset", "preset": "Calme", "fade": 4}` ;
- `apply_commands` accepte aussi `capture_preset`, `update_preset`, `rename_preset`,
  `remove_preset`, `move_preset` et `set_cues`.

Toutes ces actions s'annulent, avec la règle habituelle : un agent n'annule que ses propres
modifications.

## Code

- modèle : `crates/projekt-graph/src/show.rs` (presets, cues, commandes, interpolation) ;
- lecteur et fondu : `crates/projekt-engine/src/cues.rs`, nœud
  `crates/projekt-engine/src/operators/channels_cue.rs` ;
- panneau : `crates/projekt-app/src/cues_panel.rs` ;
- MCP : `crates/projekt-mcp/src/presets.rs`, outils dans `crates/projekt-mcp/src/tools.rs`,
  hôte dans `crates/projekt-app/src/mcp.rs`.
