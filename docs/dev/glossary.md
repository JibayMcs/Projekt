# Glossaire et table de renommage (passage du code en anglais, 0.4.0)

Cette page est la référence du passage du code et des contrats à l'anglais. La source lisible par les outils est [`rename-map.json`](rename-map.json) (ancien nom -> nouveau nom) ; cette page présente les mêmes données sous une forme lisible. Les deux restent synchronisées : quand l'une change, régénérer ou modifier l'autre.

## Conventions

- **L'anglais partout dans le code** : identifiants, modules, noms de fichiers, commentaires, doc-comments, messages de journal et erreurs internes.
- **Le français seulement dans ce que lit l'utilisateur** : textes d'interface (libellés, bulles d'aide, menus, notifications, messages d'erreur affichés), documentation utilisateur, et valeurs françaises `libelle` / `description` du registre des nœuds (ce sont des données, pas des identifiants). La table de traduction de l'interface est décrite dans [`i18n.md`](i18n.md).
- **Les contrats aussi sont en anglais, sans couche de compatibilité** : types de nœuds, identifiants de paramètres, noms de ports et de canaux, outils, opérations et champs MCP, champs JSON du `.projekt`, variables d'environnement, options de la ligne de commande. Les anciens fichiers se convertissent une fois avec `scripts/migrate-projekt.py`.
- Des noms courts, idiomatiques et cohérents : `snake_case` pour les identifiants et les champs, `CamelCase` pour les types, `SCREAMING_SNAKE_CASE` pour les constantes. Un même mot français donne toujours le même mot anglais (`sortie` donne `output`, `entree` `input`, `echelle` `scale`, `decalage` `offset`, `canaux` `channels`, `valeur` `value`, `geometrie` `geometry`, `composant` `component`, `retroaction` `feedback`, `incrustation_couleur` `chroma_key`, `mise_a_jour` `update`).
- Les entrées identiques (même nom avant et après) sont gardées exprès dans le JSON : la table est exhaustive, donc un nom absent est un nom sur lequel personne n'a encore tranché.
- Les données ne sont pas renommées : valeurs des paramètres, noms des nœuds, noms de canaux choisis par l'utilisateur (texte de `channels.constant`), noms des ports d'un composant (nommés par l'utilisateur), code des shaders, chemins de fichiers.
- Contrôles : `sh scripts/check-english.sh <chemin>` liste ce qui semble encore français dans un chemin (il doit arriver à zéro sur le périmètre de chaque tâche) ; `python3 scripts/migrate-projekt.py --check examples/v3/*.projekt` ne doit signaler aucun nom inconnu.

## Fonctionnement de la migration

`scripts/migrate-projekt.py` lit `rename-map.json` et convertit les fichiers `.projekt` (et `.projekt-comp`) : types, paramètres (et leur ordre, trié comme le fait le sérialiseur), ports et liens qui les utilisent, canaux des liaisons de modulation, champs JSON, valeurs typées. Les canaux transmis par `channels.smoothing` / `channels.math` suivent leur nœud source. Le paramètre `canal` de `channels.trigger` suit son entrée. Le script ne change pas la `version` du format : c'est au code de l'incrémenter. `--rename-shader-api` est facultatif et réécrit les fonctions d'aide des shaders (`echantillon` -> `sample_texture`) dans le code de `texture.shader` / `texture.glsl` ; sans lui, le code des shaders n'est pas touché.

## Types de nœuds

| Ancien type | Nouveau type |
|---|---|
| `ableton.macros` | `ableton.macros` |
| `ableton.niveau` | `ableton.level` |
| `ableton.notes` | `ableton.notes` |
| `ableton.presence` | `ableton.presence` |
| `ableton.transport` | `ableton.transport` |
| `audio.analyse` | `audio.analysis` |
| `audio.lecteur` | `audio.player` |
| `canaux.bruit` | `channels.noise` |
| `canaux.camera3d` | `channels.camera3d` |
| `canaux.constante` | `channels.constant` |
| `canaux.declencheur` | `channels.trigger` |
| `canaux.horloge` | `channels.clock` |
| `canaux.lissage` | `channels.smoothing` |
| `canaux.maths` | `channels.math` |
| `composant` | `component` |
| `composant.entree` | `component.input` |
| `composant.sortie` | `component.output` |
| `geometrie.cube` | `geometry.cube` |
| `geometrie.cylindre` | `geometry.cylinder` |
| `geometrie.fusion` | `geometry.merge` |
| `geometrie.import_gltf` | `geometry.import_gltf` |
| `geometrie.instances` | `geometry.instances` |
| `geometrie.lumiere` | `geometry.light` |
| `geometrie.materiau` | `geometry.material` |
| `geometrie.plan` | `geometry.plane` |
| `geometrie.sphere` | `geometry.sphere` |
| `geometrie.tore` | `geometry.torus` |
| `geometrie.transformation` | `geometry.transform` |
| `sortie.ecran` | `output.screen` |
| `texture.bruit` | `texture.noise` |
| `texture.carte_couleurs` | `texture.color_map` |
| `texture.composite` | `texture.composite` |
| `texture.contours` | `texture.outlines` |
| `texture.couleur` | `texture.color` |
| `texture.datamosh` | `texture.datamosh` |
| `texture.decalage_chromatique` | `texture.chromatic_shift` |
| `texture.degrade` | `texture.gradient` |
| `texture.deplacement` | `texture.displace` |
| `texture.flou` | `texture.blur` |
| `texture.glsl` | `texture.glsl` |
| `texture.image` | `texture.image` |
| `texture.incrustation_couleur` | `texture.chroma_key` |
| `texture.incrustation_luminance` | `texture.luma_key` |
| `texture.lidar` | `texture.lidar` |
| `texture.masque` | `texture.mask` |
| `texture.mix` | `texture.mix` |
| `texture.niveaux` | `texture.levels` |
| `texture.particules` | `texture.particles` |
| `texture.recadrage` | `texture.crop` |
| `texture.relief3d` | `texture.relief3d` |
| `texture.rendu3d` | `texture.render3d` |
| `texture.retroaction` | `texture.feedback` |
| `texture.seuil` | `texture.threshold` |
| `texture.shader` | `texture.shader` |
| `texture.transformation` | `texture.transform` |
| `texture.video` | `texture.video` |
| `valeur.lfo` | `value.lfo` |

## Types de ports

| Ancien | Nouveau |
|---|---|
| `Texture` | `Texture` |
| `Canaux` | `Channels` |
| `Geometrie` | `Geometry` |
| `Valeur` | `Value` |

## Paramètres, ports et canaux par type de nœud

Seuls les noms renommés sont listés ; la table complète, entrées identiques comprises, est dans `rename-map.json`. Les paramètres de texture communs `tex_resolution`, `tex_largeur`, `tex_hauteur`, `tex_format`, `apercu_mode` deviennent `tex_resolution`, `tex_width`, `tex_height`, `tex_format`, `preview_mode`.

### `ableton.macros` -> `ableton.macros`

- sorties : `sortie` -> `output`

### `ableton.niveau` -> `ableton.level`

- sorties : `sortie` -> `output`

### `ableton.notes` -> `ableton.notes`

- paramètres : `attaque` -> `attack`, `relache` -> `release`
- sorties : `sortie` -> `output`
- canaux : `valeur` -> `value`, `velocite` -> `velocity`

### `ableton.presence` -> `ableton.presence`

- sorties : `sortie` -> `output`

### `ableton.transport` -> `ableton.transport`

- paramètres : `relache` -> `release`
- sorties : `sortie` -> `output`

### `audio.analyse` -> `audio.analysis`

- paramètres : `lissage` -> `smoothing`, `fichier` -> `file`, `lecture` -> `playing`, `boucle` -> `loop`, `muet` -> `muted`
- sorties : `sortie` -> `output`
- canaux : `basses` -> `bass`, `mediums` -> `mids`, `aigus` -> `treble`, `niveau` -> `level`, `attaque_basses` -> `bass_attack`, `attaque_mediums` -> `mids_attack`, `attaque_aigus` -> `treble_attack`

### `audio.lecteur` -> `audio.player`

- paramètres : `fichier` -> `file`, `lecture` -> `playing`, `boucle` -> `loop`, `vitesse` -> `speed`, `decalage` -> `offset`, `depart` -> `start`, `muet` -> `muted`, `relache` -> `release`
- sorties : `sortie` -> `output`
- canaux : `duree` -> `duration`, `basses` -> `bass`, `mediums` -> `mids`, `aigus` -> `treble`, `niveau` -> `level`, `attaque_basses` -> `bass_attack`, `attaque_mediums` -> `mids_attack`, `attaque_aigus` -> `treble_attack`

### `canaux.bruit` -> `channels.noise`

- paramètres : `vitesse` -> `speed`, `graine` -> `seed`
- sorties : `sortie` -> `output`
- canaux : `bruit` -> `noise`

### `canaux.camera3d` -> `channels.camera3d`

- paramètres : `azimut` -> `azimuth`, `champ` -> `fov`, `cible_x` -> `target_x`, `cible_y` -> `target_y`, `cible_z` -> `target_z`
- sorties : `sortie` -> `output`
- canaux : `azimut` -> `azimuth`, `champ` -> `fov`, `cible_x` -> `target_x`, `cible_y` -> `target_y`, `cible_z` -> `target_z`

### `canaux.constante` -> `channels.constant`

- paramètres : `canaux` -> `channels`
- sorties : `sortie` -> `output`

### `canaux.declencheur` -> `channels.trigger`

- paramètres : `canal` -> `channel`, `seuil` -> `threshold`, `duree` -> `duration`, `attaque` -> `attack`, `maintien` -> `hold`, `relache` -> `release`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`
- canaux : `declencheur` -> `trigger`

### `canaux.horloge` -> `channels.clock`

- paramètres : `numerateur` -> `numerator`, `denominateur` -> `denominator`
- sorties : `sortie` -> `output`
- canaux : `temps` -> `time`, `battement` -> `beat`, `mesure` -> `bar`, `phase_battement` -> `beat_phase`, `phase_mesure` -> `bar_phase`

### `canaux.lissage` -> `channels.smoothing`

- paramètres : `montee` -> `rise`, `descente` -> `fall`, `passe_bas` -> `low_pass`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `canaux.maths` -> `channels.math`

- paramètres : `operande` -> `operand`, `entree_min` -> `input_min`, `entree_max` -> `input_max`, `sortie_min` -> `output_min`, `sortie_max` -> `output_max`
- sorties : `sortie` -> `output`

### `composant.entree` -> `component.input`

- sorties : `sortie` -> `output`

### `composant.sortie` -> `component.output`

- entrées : `entree` -> `input`

### `geometrie.cube` -> `geometry.cube`

- paramètres : `taille_x` -> `size_x`, `taille_y` -> `size_y`, `taille_z` -> `size_z`
- sorties : `sortie` -> `output`, `apercu` -> `preview`

### `geometrie.cylindre` -> `geometry.cylinder`

- paramètres : `rayon` -> `radius`, `hauteur` -> `height`, `bouchons` -> `caps`
- sorties : `sortie` -> `output`, `apercu` -> `preview`

### `geometrie.fusion` -> `geometry.merge`

- sorties : `sortie` -> `output`, `apercu` -> `preview`

### `geometrie.import_gltf` -> `geometry.import_gltf`

- paramètres : `fichier` -> `file`, `echelle` -> `scale`
- sorties : `sortie` -> `output`, `apercu` -> `preview`

### `geometrie.instances` -> `geometry.instances`

- paramètres : `disposition` -> `layout`, `nombre` -> `count`, `grille_x` -> `grid_x`, `grille_y` -> `grid_y`, `grille_z` -> `grid_z`, `espacement` -> `spacing`, `rayon` -> `radius`, `graine` -> `seed`, `echelle` -> `scale`, `variation_echelle` -> `scale_variation`, `couleur` -> `color`, `couleur_fin` -> `end_color`, `mouvement` -> `motion`, `pas_rayon` -> `radius_step`, `vitesse` -> `speed`, `loi_vitesse` -> `speed_law`, `inclinaison` -> `tilt`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`, `apercu` -> `preview`

### `geometrie.lumiere` -> `geometry.light`

- paramètres : `genre` -> `type`, `couleur` -> `color`, `intensite` -> `intensity`, `portee` -> `range`
- sorties : `sortie` -> `output`

### `geometrie.materiau` -> `geometry.material`

- paramètres : `couleur` -> `color`, `emission_couleur` -> `emission_color`, `emission_intensite` -> `emission_intensity`, `rugosite` -> `roughness`, `deplacement` -> `displacement`
- entrées : `geometrie` -> `geometry`, `couleur` -> `color`, `deplacement` -> `displacement`
- sorties : `sortie` -> `output`

### `geometrie.plan` -> `geometry.plane`

- paramètres : `largeur` -> `width`, `profondeur` -> `depth`
- sorties : `sortie` -> `output`, `apercu` -> `preview`

### `geometrie.sphere` -> `geometry.sphere`

- paramètres : `rayon` -> `radius`, `anneaux` -> `rings`
- sorties : `sortie` -> `output`, `apercu` -> `preview`

### `geometrie.tore` -> `geometry.torus`

- paramètres : `rayon` -> `radius`, `rayon_tube` -> `tube_radius`
- sorties : `sortie` -> `output`, `apercu` -> `preview`

### `geometrie.transformation` -> `geometry.transform`

- paramètres : `echelle` -> `scale`, `echelle_x` -> `scale_x`, `echelle_y` -> `scale_y`, `echelle_z` -> `scale_z`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`, `apercu` -> `preview`

### `sortie.ecran` -> `output.screen`

- paramètres : `ecran` -> `screen`
- entrées : `entree` -> `input`

### `texture.bruit` -> `texture.noise`

- paramètres : `echelle` -> `scale`, `vitesse` -> `speed`, `graine` -> `seed`
- sorties : `sortie` -> `output`

### `texture.carte_couleurs` -> `texture.color_map`

- paramètres : `nombre` -> `count`, `couleur_1` -> `color_1`, `couleur_2` -> `color_2`, `couleur_3` -> `color_3`, `couleur_4` -> `color_4`, `couleur_5` -> `color_5`, `decalage` -> `offset`, `vitesse` -> `speed`, `posterisation` -> `posterize`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.composite` -> `texture.composite`

- paramètres : `opacite` -> `opacity`
- entrées : `dessous` -> `bottom`, `dessus` -> `top`
- sorties : `sortie` -> `output`

### `texture.contours` -> `texture.outlines`

- paramètres : `epaisseur` -> `thickness`, `seuil` -> `threshold`, `niveaux` -> `levels`, `defilement` -> `scroll`, `couleur` -> `color`, `fond` -> `background`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.couleur` -> `texture.color`

- paramètres : `couleur` -> `color`
- sorties : `sortie` -> `output`

### `texture.datamosh` -> `texture.datamosh`

- paramètres : `figer` -> `freeze`, `intensite` -> `intensity`, `taille_blocs` -> `block_size`, `qualite_mouvement` -> `motion_quality`, `melange` -> `blend`, `lissage` -> `smoothing`, `reinitialiser` -> `reset`
- entrées : `entree` -> `input`, `mouvement` -> `motion`
- sorties : `sortie` -> `output`

### `texture.decalage_chromatique` -> `texture.chromatic_shift`

- paramètres : `intensite` -> `intensity`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.degrade` -> `texture.gradient`

- paramètres : `forme` -> `shape`, `couleur_a` -> `color_a`, `couleur_b` -> `color_b`, `milieu` -> `midpoint`, `centre` -> `center`, `repetition` -> `repeat`
- sorties : `sortie` -> `output`

### `texture.deplacement` -> `texture.displace`

- paramètres : `intensite` -> `intensity`, `bord` -> `edge`
- entrées : `entree` -> `input`, `carte` -> `map`
- sorties : `sortie` -> `output`

### `texture.flou` -> `texture.blur`

- paramètres : `rayon` -> `radius`, `qualite` -> `quality`, `directionnel` -> `directional`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.glsl` -> `texture.glsl`

- sorties : `sortie` -> `output`

### `texture.image` -> `texture.image`

- paramètres : `fichier` -> `file`, `ajustement` -> `fit`
- sorties : `sortie` -> `output`

### `texture.incrustation_couleur` -> `texture.chroma_key`

- paramètres : `couleur` -> `color`, `douceur` -> `softness`, `debordement` -> `spill`, `inverser` -> `invert`, `mode_sortie` -> `output_mode`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.incrustation_luminance` -> `texture.luma_key`

- paramètres : `bas` -> `low`, `haut` -> `high`, `douceur` -> `softness`, `inverser` -> `invert`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.lidar` -> `texture.lidar`

- paramètres : `grille_largeur` -> `grid_width`, `grille_hauteur` -> `grid_height`, `taille` -> `size`, `forme` -> `shape`, `taille_point` -> `point_size`, `balayage` -> `sweep`, `persistance` -> `persistence`, `bruit` -> `noise`, `source_couleur` -> `color_source`, `proche` -> `near`, `loin` -> `far`, `fond` -> `background`, `azimut` -> `azimuth`, `champ` -> `fov`, `cible_x` -> `target_x`, `cible_y` -> `target_y`, `cible_z` -> `target_z`
- entrées : `profondeur` -> `depth`, `couleur` -> `color`
- sorties : `sortie` -> `output`

### `texture.masque` -> `texture.mask`

- paramètres : `inverser` -> `invert`
- entrées : `entree` -> `input`, `masque` -> `mask`
- sorties : `sortie` -> `output`

### `texture.mix` -> `texture.mix`

- paramètres : `facteur` -> `factor`
- sorties : `sortie` -> `output`

### `texture.niveaux` -> `texture.levels`

- paramètres : `luminosite` -> `brightness`, `contraste` -> `contrast`, `teinte` -> `hue`, `inversion` -> `invert`, `opacite` -> `opacity`, `noir` -> `black`, `blanc` -> `white`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.particules` -> `texture.particles`

- paramètres : `nombre` -> `count`, `taux` -> `rate`, `seuil` -> `threshold`, `contraste` -> `contrast`, `vie` -> `life`, `vie_alea` -> `life_random`, `vitesse` -> `speed`, `vitesse_alea` -> `speed_random`, `bruit_force` -> `noise_strength`, `bruit_echelle` -> `noise_scale`, `bruit_vitesse` -> `noise_speed`, `gravite_x` -> `gravity_x`, `gravite_y` -> `gravity_y`, `attracteur_x` -> `attractor_x`, `attracteur_y` -> `attractor_y`, `trainee` -> `trail`, `champ_force` -> `force_field`, `champ_decalage` -> `field_offset`, `explosion_nombre` -> `explosion_count`, `explosion_vitesse` -> `explosion_speed`, `rendu` -> `render`, `taille_debut` -> `start_size`, `taille_fin` -> `end_size`, `fondu_entree` -> `fade_in`, `fondu_sortie` -> `fade_out`, `intensite` -> `intensity`
- entrées : `champ` -> `field`
- sorties : `sortie` -> `output`

### `texture.recadrage` -> `texture.crop`

- paramètres : `gauche` -> `left`, `droite` -> `right`, `haut` -> `top`, `bas` -> `bottom`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.relief3d` -> `texture.relief3d`

- paramètres : `grille_largeur` -> `grid_width`, `grille_hauteur` -> `grid_height`, `taille` -> `size`, `forme` -> `shape`, `taille_point` -> `point_size`, `fond` -> `background`, `azimut` -> `azimuth`, `champ` -> `fov`, `cible_x` -> `target_x`, `cible_y` -> `target_y`, `cible_z` -> `target_z`
- entrées : `profondeur` -> `depth`, `couleur` -> `color`
- sorties : `sortie` -> `output`

### `texture.rendu3d` -> `texture.render3d`

- paramètres : `profondeur` -> `depth`, `proche` -> `near`, `loin` -> `far`, `fond` -> `background`, `environnement_intensite` -> `environment_intensity`, `brouillard` -> `fog`, `brouillard_couleur` -> `fog_color`, `halo_rayon` -> `halo_radius`, `eclairage_defaut` -> `default_lighting`, `azimut` -> `azimuth`, `champ` -> `fov`, `cible_x` -> `target_x`, `cible_y` -> `target_y`, `cible_z` -> `target_z`
- entrées : `objet1` -> `object1`, `objet2` -> `object2`, `objet3` -> `object3`, `objet4` -> `object4`, `objet5` -> `object5`, `objet6` -> `object6`, `objet7` -> `object7`, `objet8` -> `object8`, `objet9` -> `object9`, `objet10` -> `object10`, `objet11` -> `object11`, `objet12` -> `object12`, `objet13` -> `object13`, `objet14` -> `object14`, `objet15` -> `object15`, `objet16` -> `object16`, `lumiere1` -> `light1`, `lumiere2` -> `light2`, `lumiere3` -> `light3`, `lumiere4` -> `light4`, `environnement` -> `environment`
- sorties : `sortie` -> `output`

### `texture.retroaction` -> `texture.feedback`

- paramètres : `cible` -> `target`, `reinitialiser` -> `reset`, `persistance` -> `persistence`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.seuil` -> `texture.threshold`

- paramètres : `seuil` -> `threshold`, `douceur` -> `softness`, `couleur_basse` -> `low_color`, `couleur_haute` -> `high_color`, `canal` -> `channel`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.shader` -> `texture.shader`

- sorties : `sortie` -> `output`

### `texture.transformation` -> `texture.transform`

- paramètres : `echelle` -> `scale`, `echelle_x` -> `scale_x`, `echelle_y` -> `scale_y`, `bord` -> `edge`
- entrées : `entree` -> `input`
- sorties : `sortie` -> `output`

### `texture.video` -> `texture.video`

- paramètres : `fichier` -> `file`, `lecture` -> `playing`, `boucle` -> `loop`, `vitesse` -> `speed`, `decalage` -> `offset`, `mode_temps` -> `time_mode`, `ajustement` -> `fit`, `vecteurs_mouvement` -> `motion_vectors`
- sorties : `sortie` -> `output`, `mouvement` -> `motion`

### `valeur.lfo` -> `value.lfo`

- paramètres : `forme` -> `shape`, `frequence` -> `frequency`
- sorties : `sortie` -> `output`

Noms dynamiques, laissés tels quels par la migration :

- `canaux.constante` : les noms de canaux sont choisis par l'utilisateur (texte du paramètre `canaux`) : inchangés
- `canaux.lissage` : transmet les canaux de son entrée : convertis d'après le nœud en amont
- `canaux.maths` : transmet les canaux de son entrée : convertis d'après le nœud en amont
- `canaux.declencheur` : le canal de sortie est fixe (`declencheur`) ; le paramètre `canal` désigne un canal d'entrée : converti d'après le nœud en amont
- `composant` : les noms de ports sont choisis par l'utilisateur (noms des nœuds internes composant.entree / composant.sortie) : inchangés

## MCP

### Outils

| Ancien outil | Nouvel outil |
|---|---|
| `describe_capabilities` | `describe_capabilities` |
| `describe_node` | `describe_node` |
| `get_graph` | `get_graph` |
| `apply_commands` | `apply_commands` |
| `set_params` | `set_params` |
| `connect` | `connect` |
| `disconnect` | `disconnect` |
| `group_nodes` | `group_nodes` |
| `ungroup` | `ungroup` |
| `expose_param` | `expose_param` |
| `create_scene_3d` | `create_scene_3d` |
| `create_shader` | `create_shader` |
| `arrange_nodes` | `arrange_nodes` |
| `get_errors` | `get_errors` |
| `snapshot` | `snapshot` |
| `snapshot_at` | `snapshot_at` |
| `transport` | `transport` |
| `get_canaux` | `get_channels` |
| `undo` | `undo` |
| `redo` | `redo` |
| `save_project` | `save_project` |
| `open_project` | `open_project` |
| `list_examples` | `list_examples` |
| `open_example` | `open_example` |
| `get_ableton` | `get_ableton` |
| `set_preview_mode` | `set_preview_mode` |
| `get_performance` | `get_performance` |

### Opérations d'`apply_commands` (champ `op`)

| Ancienne opération | Nouvelle opération |
|---|---|
| `ajouter_noeud` | `add_node` |
| `supprimer_noeud` | `remove_node` |
| `relier` | `connect` |
| `delier` | `disconnect` |
| `regler_parametre` | `set_param` |
| `lier_modulation` | `bind_modulation` |
| `delier_modulation` | `unbind_modulation` |
| `deplacer_noeud` | `move_node` |
| `renommer_noeud` | `rename_node` |
| `ranger_noeuds` | `arrange_nodes` |
| `grouper` | `group` |
| `degrouper` | `ungroup` |
| `exposer_parametre` | `expose_param` |
| `masquer_parametre` | `hide_param` |

### Champs (paramètres des outils et champs des opérations)

| Ancien champ | Nouveau champ |
|---|---|
| `noeud` | `node` |
| `noeuds` | `nodes` |
| `param` | `param` |
| `valeur` | `value` |
| `de` | `from` |
| `vers` | `to` |
| `port` | `port` |
| `composant` | `component` |
| `nom` | `name` |
| `position` | `position` |
| `kind` | `kind` |
| `ref` | `ref` |
| `params` | `params` |
| `source` | `source` |
| `canal` | `channel` |
| `echelle` | `scale` |
| `decalage` | `offset` |
| `plage` | `range` |
| `op` | `op` |
| `commandes` | `commands` |
| `reglages` | `settings` |
| `taille_max` | `max_size` |
| `langage` | `language` |
| `code` | `code` |
| `chemin` | `path` |
| `ecraser` | `overwrite` |
| `force` | `force` |
| `mode` | `mode` |
| `pause` | `pause` |
| `action` | `action` |
| `temps` | `time` |
| `objets` | `objects` |
| `forme` | `shape` |
| `couleur` | `color` |
| `rugosite` | `roughness` |
| `emission` | `emission` |
| `camera` | `camera` |
| `lumiere` | `light` |
| `azimut` | `azimuth` |
| `elevation` | `elevation` |
| `distance` | `distance` |
| `champ` | `fov` |
| `cible` | `target` |

### Valeurs

- `transport.action` : `lecture` -> `play`, `pause` -> `pause`, `aller_a` -> `seek`
- `set_preview_mode.mode` : `tous` -> `all`, `sortie` -> `output`, `survol` -> `hover`, `fige` -> `frozen`
- `create_scene_3d.objects[].shape`: `sphere` -> `sphere`, `cube` -> `cube`, `cylindre` -> `cylinder`, `tore` -> `torus`, `plan` -> `plane`
- `create_shader.language` : `wgsl` -> `wgsl`, `glsl` -> `glsl`

### Champs des résultats

| Ancien champ | Nouveau champ |
|---|---|
| `erreur` | `error` |
| `erreurs` | `errors` |
| `applique` | `applied` |
| `ids_crees` | `created_ids` |
| `revision` | `revision` |
| `cree` | `created` |
| `enregistre` | `saved` |
| `ouvert` | `opened` |
| `exemple` | `example` |
| `exemples` | `examples` |
| `dossier` | `folder` |
| `disponible` | `available` |
| `chemin` | `path` |
| `pid` | `pid` |
| `note` | `note` |
| `id` | `id` |
| `noeud` | `node` |
| `noeuds` | `nodes` |
| `nom` | `name` |
| `kind` | `kind` |
| `message` | `message` |
| `index` | `index` |
| `effectue` | `done` |
| `peut_annuler` | `can_undo` |
| `peut_refaire` | `can_redo` |
| `modes` | `modes` |
| `mode` | `mode` |
| `pause` | `pause` |
| `projet` | `project` |
| `composant_courant` | `current_component` |
| `graphe` | `graph` |
| `libelle_type` | `kind_label` |
| `libelle` | `label` |
| `parametres` | `params` |
| `entrees` | `inputs` |
| `sorties` | `outputs` |
| `valeur` | `value` |
| `defaut` | `default` |
| `min` | `min` |
| `max` | `max` |
| `unite` | `unit` |
| `choix` | `choices` |
| `modulation` | `modulation` |
| `canaux` | `channels` |
| `canaux_erreur` | `channels_error` |
| `type` | `type` |
| `optionnel` | `optional` |
| `relie` | `connected` |
| `relie_a` | `connected_to` |
| `composant` | `component` |
| `rendu` | `render` |
| `sortie` | `output` |
| `camera` | `camera` |
| `lumiere` | `light` |
| `objets` | `objects` |
| `forme` | `shape` |
| `transformation` | `transform` |
| `materiau` | `material` |
| `ableton` | `ableton` |
| `position` | `position` |
| `types_de_noeuds` | `node_types` |
| `types_de_ports` | `port_types` |
| `commandes` | `commands` |

### JSON du catalogue (`--catalog-json`, anciennement `--catalogue-json`)

| Ancien champ | Nouveau champ |
|---|---|
| `format` | `format` |
| `projekt` | `projekt` |
| `types_de_noeuds` | `node_types` |
| `id` | `id` |
| `libelle` | `label` |
| `categorie` | `category` |
| `description` | `description` |
| `entrees` | `inputs` |
| `sorties` | `outputs` |
| `parametres` | `params` |
| `canaux` | `channels` |
| `nom` | `name` |
| `type` | `type` |
| `optionnel` | `optional` |
| `defaut` | `default` |
| `min` | `min` |
| `max` | `max` |
| `unite` | `unit` |
| `choix` | `choices` |

## Format JSON du `.projekt`

### niveau racine

| Ancien | Nouveau |
|---|---|
| `version` | `version` |
| `next_id` | `next_id` |
| `nodes` | `nodes` |
| `links` | `links` |
| `resolution` | `resolution` |
| `commentaires` | `comments` |
| `next_comment` | `next_comment` |
| `ableton` | `ableton` |

### nœud

| Ancien | Nouveau |
|---|---|
| `id` | `id` |
| `kind` | `kind` |
| `nom` | `name` |
| `position` | `position` |
| `params` | `params` |
| `liaisons` | `bindings` |
| `parent` | `parent` |
| `exposes` | `exposed` |

### lien

| Ancien | Nouveau |
|---|---|
| `from` | `from` |
| `to` | `to` |

### référence de port

| Ancien | Nouveau |
|---|---|
| `node` | `node` |
| `port` | `port` |

### liaison

| Ancien | Nouveau |
|---|---|
| `source` | `source` |
| `canal` | `channel` |
| `echelle` | `scale` |
| `decalage` | `offset` |
| `plage` | `range` |

### paramètre exposé

| Ancien | Nouveau |
|---|---|
| `node` | `node` |
| `param` | `param` |

### commentaire

| Ancien | Nouveau |
|---|---|
| `id` | `id` |
| `genre` | `kind` |
| `titre` | `title` |
| `texte` | `text` |
| `position` | `position` |
| `taille` | `size` |
| `couleur` | `color` |
| `parent` | `parent` |

### valeurs du type de commentaire

| Ancien | Nouveau |
|---|---|
| `note` | `note` |
| `cadre` | `frame` |

### ableton

| Ancien | Nouveau |
|---|---|
| `scenes` | `scenes` |
| `noms_slots` | `slot_names` |

### valeurs typées

| Ancien | Nouveau |
|---|---|
| `Float` | `Float` |
| `Int` | `Int` |
| `Bool` | `Bool` |
| `Vec2` | `Vec2` |
| `Vec3` | `Vec3` |
| `Couleur` | `Color` |
| `Texte` | `Text` |

### fichier de composant

| Ancien | Nouveau |
|---|---|
| `format` | `format` |
| `version` | `version` |
| `noeuds` | `nodes` |
| `liens` | `links` |

### valeur du format de fichier de composant

| Ancien | Nouveau |
|---|---|
| `projekt.composant` | `projekt.component` |

## Adresses OSC

Le contrat OSC (docs/projekt-link.md) est déjà en anglais : adresses, noms d'arguments, valeurs de `kind` (notes, fx, master) et actions de `/projekt/control` (scene, black, fullscreen, capture, export, export_cancel) ne changent pas. Les entrées identiques protègent contre un renommage accidentel.

| Ancienne adresse | Nouvelle adresse |
|---|---|
| `/projekt/hello` | `/projekt/hello` |
| `/projekt/note` | `/projekt/note` |
| `/projekt/macro` | `/projekt/macro` |
| `/projekt/level` | `/projekt/level` |
| `/projekt/transport` | `/projekt/transport` |
| `/projekt/control` | `/projekt/control` |
| `/projekt/audio` | `/projekt/audio` |
| `/projekt/status` | `/projekt/status` |

## Variables d'environnement

| Ancienne variable | Nouvelle variable |
|---|---|
| `PROJEKT_MCP` | `PROJEKT_MCP` |
| `PROJEKT_MCP_PORT` | `PROJEKT_MCP_PORT` |
| `PROJEKT_LINK_PORT` | `PROJEKT_LINK_PORT` |
| `PROJEKT_BACKEND` | `PROJEKT_BACKEND` |
| `PROJEKT_SANS_GPU` | `PROJEKT_NO_GPU` |
| `PROJEKT_EXEMPLES` | `PROJEKT_EXAMPLES` |
| `PROJEKT_PROFIL` | `PROJEKT_PROFILE` |
| `PROJEKT_APERCU` | `PROJEKT_PREVIEW` |
| `PROJEKT_APERCUS` | `PROJEKT_PREVIEWS` |
| `PROJEKT_MISE_A_JOUR` | `PROJEKT_UPDATE` |
| `PROJEKT_MISE_A_JOUR_URL` | `PROJEKT_UPDATE_URL` |
| `PROJEKT_ESSAI` | `PROJEKT_GUI_TEST` |
| `PROJEKT_ESSAI_DELAI` | `PROJEKT_GUI_TEST_DELAY` |
| `PROJEKT_ESSAI_PAUSE` | `PROJEKT_GUI_TEST_PAUSE` |
| `PROJEKT_ESSAI_POSITIONS` | `PROJEKT_GUI_TEST_POSITIONS` |
| `PROJEKT_ESSAI_XVFB` | `PROJEKT_GUI_TEST_XVFB` |
| `PROJEKT_VIDEO_MESURE` | `PROJEKT_VIDEO_MEASURE` |
| `PROJEKT_VIDEO_UHD` | `PROJEKT_VIDEO_UHD` |
| `PROJEKT_BIN` | `PROJEKT_BIN` |
| `PROJEKT_CHANGELOG` | `PROJEKT_CHANGELOG` |
| `PROJEKT_FFMPEG_CACHE` | `PROJEKT_FFMPEG_CACHE` |
| `PROJEKT_FFMPEG_SHA256` | `PROJEKT_FFMPEG_SHA256` |
| `PROJEKT_RELEASE_DATE` | `PROJEKT_RELEASE_DATE` |
| `PROJEKT_SIGNING_KEY` | `PROJEKT_SIGNING_KEY` |
| `PROJEKT_SIGNING_KEY_FILE` | `PROJEKT_SIGNING_KEY_FILE` |

Valeurs : `PROJEKT_MCP` acceptait aussi `non` pour désactiver le serveur ; la valeur anglaise est `no` (`0`, `false`, `off` restent).

## Options de la ligne de commande

| Ancienne option | Nouvelle option |
|---|---|
| `--sans-mcp` | `--no-mcp` |
| `--sans-mise-a-jour` | `--no-update` |
| `--info` | `--info` |
| `--catalogue-json` | `--catalog-json` |
| `--snapshot` | `--snapshot` |
| `--snapshot-position` | `--snapshot-position` |
| `--aide` | `--help` |
| `--help` | `--help` |
| `-h` | `-h` |
| `--version` | `--version` |
| `-V` | `-V` |

## API des shaders

| Ancienne fonction | Nouvelle fonction |
|---|---|
| `echantillon` | `sample_texture` |
| `u.globales` | `u.globals` |
| `materiau` (`fn materiau(s: Surface)`, hook of `geometry.material` and `texture.render3d`) | `material` |
| `effet` (`fn effet(uv)`, old default code of `texture.shader`) | `effect` |
| `SortieSommet` | `VertexOutput` |
| `Uniformes` (WGSL struct of the header) | `Uniforms` |

## Modules et fichiers

### Modules

| Ancien chemin | Nouveau chemin |
|---|---|
| `projekt_graph::composant` | `projekt_graph::component` |
| `projekt_graph::noeuds` | `projekt_graph::nodes` |
| `projekt_graph::rangement` | `projekt_graph::arrange` |
| `projekt_engine::operateurs` | `projekt_engine::operators` |
| `projekt_engine::operateur` | `projekt_engine::operator` |
| `projekt_engine::etat_gpu` | `projekt_engine::gpu_state` |
| `projekt_engine::fichiers` | `projekt_engine::files` |
| `projekt_engine::geometrie` | `projekt_engine::geometry` |
| `projekt_engine::liaisons` | `projekt_engine::bindings` |
| `projekt_engine::materiau` | `projekt_engine::material` |
| `projekt_engine::mesure_gpu` | `projekt_engine::gpu_timing` |
| `projekt_engine::plein_ecran` | `projekt_engine::fullscreen` |
| `projekt_mcp::canaux` | `projekt_mcp::channels` |
| `projekt_mcp::catalogue` | `projekt_mcp::catalog` |
| `projekt_mcp::commandes` | `projekt_mcp::commands` |
| `projekt_mcp::historique` | `projekt_mcp::history` |
| `projekt_mcp::outils` | `projekt_mcp::tools` |
| `projekt_mcp::serveur` | `projekt_mcp::server` |
| `projekt_audio::analyse` | `projekt_audio::analysis` |
| `projekt_audio::decodage` | `projekt_audio::decoding` |
| `projekt_audio::lecteur` | `projekt_audio::player` |
| `projekt_video::lecteur` | `projekt_video::player` |
| `projekt_app::mise_a_jour` | `projekt_app::update` |
| `projekt_app::aide` | `projekt_app::help` |

### Fichiers (`crates/<crate>/src/...`)

| Ancien fichier | Nouveau fichier |
|---|---|
| `projekt-app/src/aide.rs` | `projekt-app/src/help.rs` |
| `projekt-app/src/apercus.rs` | `projekt-app/src/previews.rs` |
| `projekt-app/src/app/interface.rs` | `projekt-app/src/app/ui.rs` |
| `projekt-app/src/bibliotheque.rs` | `projekt-app/src/library.rs` |
| `projekt-app/src/cadence.rs` | `projekt-app/src/frame_rate.rs` |
| `projekt-app/src/catalogue.rs` | `projekt-app/src/catalog.rs` |
| `projekt-app/src/commentaires.rs` | `projekt-app/src/comments.rs` |
| `projekt-app/src/courbes.rs` | `projekt-app/src/curves.rs` |
| `projekt-app/src/deposer.rs` | `projekt-app/src/drop.rs` |
| `projekt-app/src/diagnostic_audio.rs` | `projekt-app/src/audio_diagnostics.rs` |
| `projekt-app/src/ecrans.rs` | `projekt-app/src/screens.rs` |
| `projekt-app/src/essai.rs` | `projekt-app/src/gui_test.rs` |
| `projekt-app/src/liaison.rs` | `projekt-app/src/binding.rs` |
| `projekt-app/src/mise_a_jour/mod.rs` | `projekt-app/src/update/mod.rs` |
| `projekt-app/src/mise_a_jour/installation.rs` | `projekt-app/src/update/install.rs` |
| `projekt-app/src/mise_a_jour/manifeste.rs` | `projekt-app/src/update/manifest.rs` |
| `projekt-app/src/mise_a_jour/reseau.rs` | `projekt-app/src/update/network.rs` |
| `projekt-app/src/mise_en_page.rs` | `projekt-app/src/layout.rs` |
| `projekt-app/src/modes_apercu.rs` | `projekt-app/src/preview_modes.rs` |
| `projekt-app/src/presse_papiers.rs` | `projekt-app/src/clipboard.rs` |
| `projekt-app/src/projet.rs` | `projekt-app/src/project.rs` |
| `projekt-app/src/recherche.rs` | `projekt-app/src/search.rs` |
| `projekt-app/src/vue.rs` | `projekt-app/src/view.rs` |
| `projekt-audio/src/analyse.rs` | `projekt-audio/src/analysis.rs` |
| `projekt-audio/src/decodage.rs` | `projekt-audio/src/decoding.rs` |
| `projekt-audio/src/lecteur.rs` | `projekt-audio/src/player.rs` |
| `projekt-engine/src/etat_gpu.rs` | `projekt-engine/src/gpu_state.rs` |
| `projekt-engine/src/fichiers.rs` | `projekt-engine/src/files.rs` |
| `projekt-engine/src/geometrie.rs` | `projekt-engine/src/geometry.rs` |
| `projekt-engine/src/liaisons.rs` | `projekt-engine/src/bindings.rs` |
| `projekt-engine/src/materiau.rs` | `projekt-engine/src/material.rs` |
| `projekt-engine/src/mesure_gpu.rs` | `projekt-engine/src/gpu_timing.rs` |
| `projekt-engine/src/operateur.rs` | `projekt-engine/src/operator.rs` |
| `projekt-engine/src/operateurs/` | `projekt-engine/src/operators/` |
| `projekt-engine/src/plein_ecran.rs` | `projekt-engine/src/fullscreen.rs` |
| `projekt-engine/src/rendu3d.rs` | `projekt-engine/src/render3d.rs` |
| `projekt-engine/src/operateurs/scene_3d.rs` | `projekt-engine/src/operators/scene_3d.rs` |
| `projekt-graph/src/composant.rs` | `projekt-graph/src/component.rs` |
| `projekt-graph/src/noeuds/` | `projekt-graph/src/nodes/` |
| `projekt-graph/src/rangement.rs` | `projekt-graph/src/arrange.rs` |
| `projekt-graph/src/noeuds/composant.rs` | `projekt-graph/src/nodes/component.rs` |
| `projekt-graph/src/noeuds/composant_entree.rs` | `projekt-graph/src/nodes/component_input.rs` |
| `projekt-graph/src/noeuds/composant_sortie.rs` | `projekt-graph/src/nodes/component_output.rs` |
| `projekt-mcp/src/canaux.rs` | `projekt-mcp/src/channels.rs` |
| `projekt-mcp/src/catalogue.rs` | `projekt-mcp/src/catalog.rs` |
| `projekt-mcp/src/commandes.rs` | `projekt-mcp/src/commands.rs` |
| `projekt-mcp/src/historique.rs` | `projekt-mcp/src/history.rs` |
| `projekt-mcp/src/outils.rs` | `projekt-mcp/src/tools.rs` |
| `projekt-mcp/src/serveur.rs` | `projekt-mcp/src/server.rs` |
| `projekt-video/src/lecteur.rs` | `projekt-video/src/player.rs` |
| `projekt-graph/src/noeuds/ableton_macros.rs` | `projekt-graph/src/nodes/ableton_macros.rs` |
| `projekt-engine/src/operateurs/ableton_macros.rs` | `projekt-engine/src/operators/ableton_macros.rs` |
| `projekt-graph/src/noeuds/ableton_niveau.rs` | `projekt-graph/src/nodes/ableton_level.rs` |
| `projekt-engine/src/operateurs/ableton_niveau.rs` | `projekt-engine/src/operators/ableton_level.rs` |
| `projekt-graph/src/noeuds/ableton_notes.rs` | `projekt-graph/src/nodes/ableton_notes.rs` |
| `projekt-engine/src/operateurs/ableton_notes.rs` | `projekt-engine/src/operators/ableton_notes.rs` |
| `projekt-graph/src/noeuds/ableton_presence.rs` | `projekt-graph/src/nodes/ableton_presence.rs` |
| `projekt-engine/src/operateurs/ableton_presence.rs` | `projekt-engine/src/operators/ableton_presence.rs` |
| `projekt-graph/src/noeuds/ableton_transport.rs` | `projekt-graph/src/nodes/ableton_transport.rs` |
| `projekt-engine/src/operateurs/ableton_transport.rs` | `projekt-engine/src/operators/ableton_transport.rs` |
| `projekt-graph/src/noeuds/audio_analyse.rs` | `projekt-graph/src/nodes/audio_analysis.rs` |
| `projekt-engine/src/operateurs/audio_analyse.rs` | `projekt-engine/src/operators/audio_analysis.rs` |
| `projekt-graph/src/noeuds/audio_lecteur.rs` | `projekt-graph/src/nodes/audio_player.rs` |
| `projekt-engine/src/operateurs/audio_lecteur.rs` | `projekt-engine/src/operators/audio_player.rs` |
| `projekt-graph/src/noeuds/canaux_bruit.rs` | `projekt-graph/src/nodes/channels_noise.rs` |
| `projekt-engine/src/operateurs/canaux_bruit.rs` | `projekt-engine/src/operators/channels_noise.rs` |
| `projekt-graph/src/noeuds/canaux_camera3d.rs` | `projekt-graph/src/nodes/channels_camera3d.rs` |
| `projekt-engine/src/operateurs/canaux_camera3d.rs` | `projekt-engine/src/operators/channels_camera3d.rs` |
| `projekt-graph/src/noeuds/canaux_constante.rs` | `projekt-graph/src/nodes/channels_constant.rs` |
| `projekt-engine/src/operateurs/canaux_constante.rs` | `projekt-engine/src/operators/channels_constant.rs` |
| `projekt-graph/src/noeuds/canaux_declencheur.rs` | `projekt-graph/src/nodes/channels_trigger.rs` |
| `projekt-engine/src/operateurs/canaux_declencheur.rs` | `projekt-engine/src/operators/channels_trigger.rs` |
| `projekt-graph/src/noeuds/canaux_horloge.rs` | `projekt-graph/src/nodes/channels_clock.rs` |
| `projekt-engine/src/operateurs/canaux_horloge.rs` | `projekt-engine/src/operators/channels_clock.rs` |
| `projekt-graph/src/noeuds/canaux_lissage.rs` | `projekt-graph/src/nodes/channels_smoothing.rs` |
| `projekt-engine/src/operateurs/canaux_lissage.rs` | `projekt-engine/src/operators/channels_smoothing.rs` |
| `projekt-graph/src/noeuds/canaux_maths.rs` | `projekt-graph/src/nodes/channels_math.rs` |
| `projekt-engine/src/operateurs/canaux_maths.rs` | `projekt-engine/src/operators/channels_math.rs` |
| `projekt-graph/src/noeuds/geometrie_cube.rs` | `projekt-graph/src/nodes/geometry_cube.rs` |
| `projekt-engine/src/operateurs/geometrie_cube.rs` | `projekt-engine/src/operators/geometry_cube.rs` |
| `projekt-graph/src/noeuds/geometrie_cylindre.rs` | `projekt-graph/src/nodes/geometry_cylinder.rs` |
| `projekt-engine/src/operateurs/geometrie_cylindre.rs` | `projekt-engine/src/operators/geometry_cylinder.rs` |
| `projekt-graph/src/noeuds/geometrie_fusion.rs` | `projekt-graph/src/nodes/geometry_merge.rs` |
| `projekt-engine/src/operateurs/geometrie_fusion.rs` | `projekt-engine/src/operators/geometry_merge.rs` |
| `projekt-graph/src/noeuds/geometrie_import_gltf.rs` | `projekt-graph/src/nodes/geometry_import_gltf.rs` |
| `projekt-engine/src/operateurs/geometrie_import_gltf.rs` | `projekt-engine/src/operators/geometry_import_gltf.rs` |
| `projekt-graph/src/noeuds/geometrie_instances.rs` | `projekt-graph/src/nodes/geometry_instances.rs` |
| `projekt-engine/src/operateurs/geometrie_instances.rs` | `projekt-engine/src/operators/geometry_instances.rs` |
| `projekt-graph/src/noeuds/geometrie_lumiere.rs` | `projekt-graph/src/nodes/geometry_light.rs` |
| `projekt-engine/src/operateurs/geometrie_lumiere.rs` | `projekt-engine/src/operators/geometry_light.rs` |
| `projekt-graph/src/noeuds/geometrie_materiau.rs` | `projekt-graph/src/nodes/geometry_material.rs` |
| `projekt-engine/src/operateurs/geometrie_materiau.rs` | `projekt-engine/src/operators/geometry_material.rs` |
| `projekt-graph/src/noeuds/geometrie_plan.rs` | `projekt-graph/src/nodes/geometry_plane.rs` |
| `projekt-engine/src/operateurs/geometrie_plan.rs` | `projekt-engine/src/operators/geometry_plane.rs` |
| `projekt-graph/src/noeuds/geometrie_sphere.rs` | `projekt-graph/src/nodes/geometry_sphere.rs` |
| `projekt-engine/src/operateurs/geometrie_sphere.rs` | `projekt-engine/src/operators/geometry_sphere.rs` |
| `projekt-graph/src/noeuds/geometrie_tore.rs` | `projekt-graph/src/nodes/geometry_torus.rs` |
| `projekt-engine/src/operateurs/geometrie_tore.rs` | `projekt-engine/src/operators/geometry_torus.rs` |
| `projekt-graph/src/noeuds/geometrie_transformation.rs` | `projekt-graph/src/nodes/geometry_transform.rs` |
| `projekt-engine/src/operateurs/geometrie_transformation.rs` | `projekt-engine/src/operators/geometry_transform.rs` |
| `projekt-graph/src/noeuds/sortie_ecran.rs` | `projekt-graph/src/nodes/output_screen.rs` |
| `projekt-engine/src/operateurs/sortie_ecran.rs` | `projekt-engine/src/operators/output_screen.rs` |
| `projekt-graph/src/noeuds/texture_bruit.rs` | `projekt-graph/src/nodes/texture_noise.rs` |
| `projekt-engine/src/operateurs/texture_bruit.rs` | `projekt-engine/src/operators/texture_noise.rs` |
| `projekt-graph/src/noeuds/texture_carte_couleurs.rs` | `projekt-graph/src/nodes/texture_color_map.rs` |
| `projekt-engine/src/operateurs/texture_carte_couleurs.rs` | `projekt-engine/src/operators/texture_color_map.rs` |
| `projekt-graph/src/noeuds/texture_composite.rs` | `projekt-graph/src/nodes/texture_composite.rs` |
| `projekt-engine/src/operateurs/texture_composite.rs` | `projekt-engine/src/operators/texture_composite.rs` |
| `projekt-graph/src/noeuds/texture_contours.rs` | `projekt-graph/src/nodes/texture_outlines.rs` |
| `projekt-engine/src/operateurs/texture_contours.rs` | `projekt-engine/src/operators/texture_outlines.rs` |
| `projekt-graph/src/noeuds/texture_couleur.rs` | `projekt-graph/src/nodes/texture_color.rs` |
| `projekt-engine/src/operateurs/texture_couleur.rs` | `projekt-engine/src/operators/texture_color.rs` |
| `projekt-graph/src/noeuds/texture_datamosh.rs` | `projekt-graph/src/nodes/texture_datamosh.rs` |
| `projekt-engine/src/operateurs/texture_datamosh.rs` | `projekt-engine/src/operators/texture_datamosh.rs` |
| `projekt-graph/src/noeuds/texture_decalage_chromatique.rs` | `projekt-graph/src/nodes/texture_chromatic_shift.rs` |
| `projekt-engine/src/operateurs/texture_decalage_chromatique.rs` | `projekt-engine/src/operators/texture_chromatic_shift.rs` |
| `projekt-graph/src/noeuds/texture_degrade.rs` | `projekt-graph/src/nodes/texture_gradient.rs` |
| `projekt-engine/src/operateurs/texture_degrade.rs` | `projekt-engine/src/operators/texture_gradient.rs` |
| `projekt-graph/src/noeuds/texture_deplacement.rs` | `projekt-graph/src/nodes/texture_displace.rs` |
| `projekt-engine/src/operateurs/texture_deplacement.rs` | `projekt-engine/src/operators/texture_displace.rs` |
| `projekt-graph/src/noeuds/texture_flou.rs` | `projekt-graph/src/nodes/texture_blur.rs` |
| `projekt-engine/src/operateurs/texture_flou.rs` | `projekt-engine/src/operators/texture_blur.rs` |
| `projekt-graph/src/noeuds/texture_glsl.rs` | `projekt-graph/src/nodes/texture_glsl.rs` |
| `projekt-engine/src/operateurs/texture_glsl.rs` | `projekt-engine/src/operators/texture_glsl.rs` |
| `projekt-graph/src/noeuds/texture_image.rs` | `projekt-graph/src/nodes/texture_image.rs` |
| `projekt-engine/src/operateurs/texture_image.rs` | `projekt-engine/src/operators/texture_image.rs` |
| `projekt-graph/src/noeuds/texture_incrustation_couleur.rs` | `projekt-graph/src/nodes/texture_chroma_key.rs` |
| `projekt-engine/src/operateurs/texture_incrustation_couleur.rs` | `projekt-engine/src/operators/texture_chroma_key.rs` |
| `projekt-graph/src/noeuds/texture_incrustation_luminance.rs` | `projekt-graph/src/nodes/texture_luma_key.rs` |
| `projekt-engine/src/operateurs/texture_incrustation_luminance.rs` | `projekt-engine/src/operators/texture_luma_key.rs` |
| `projekt-graph/src/noeuds/texture_lidar.rs` | `projekt-graph/src/nodes/texture_lidar.rs` |
| `projekt-engine/src/operateurs/texture_lidar.rs` | `projekt-engine/src/operators/texture_lidar.rs` |
| `projekt-graph/src/noeuds/texture_masque.rs` | `projekt-graph/src/nodes/texture_mask.rs` |
| `projekt-engine/src/operateurs/texture_masque.rs` | `projekt-engine/src/operators/texture_mask.rs` |
| `projekt-graph/src/noeuds/texture_mix.rs` | `projekt-graph/src/nodes/texture_mix.rs` |
| `projekt-engine/src/operateurs/texture_mix.rs` | `projekt-engine/src/operators/texture_mix.rs` |
| `projekt-graph/src/noeuds/texture_niveaux.rs` | `projekt-graph/src/nodes/texture_levels.rs` |
| `projekt-engine/src/operateurs/texture_niveaux.rs` | `projekt-engine/src/operators/texture_levels.rs` |
| `projekt-graph/src/noeuds/texture_particules.rs` | `projekt-graph/src/nodes/texture_particles.rs` |
| `projekt-engine/src/operateurs/texture_particules.rs` | `projekt-engine/src/operators/texture_particles.rs` |
| `projekt-graph/src/noeuds/texture_recadrage.rs` | `projekt-graph/src/nodes/texture_crop.rs` |
| `projekt-engine/src/operateurs/texture_recadrage.rs` | `projekt-engine/src/operators/texture_crop.rs` |
| `projekt-graph/src/noeuds/texture_relief3d.rs` | `projekt-graph/src/nodes/texture_relief3d.rs` |
| `projekt-engine/src/operateurs/texture_relief3d.rs` | `projekt-engine/src/operators/texture_relief3d.rs` |
| `projekt-graph/src/noeuds/texture_rendu3d.rs` | `projekt-graph/src/nodes/texture_render3d.rs` |
| `projekt-engine/src/operateurs/texture_rendu3d.rs` | `projekt-engine/src/operators/texture_render3d.rs` |
| `projekt-graph/src/noeuds/texture_retroaction.rs` | `projekt-graph/src/nodes/texture_feedback.rs` |
| `projekt-engine/src/operateurs/texture_retroaction.rs` | `projekt-engine/src/operators/texture_feedback.rs` |
| `projekt-graph/src/noeuds/texture_seuil.rs` | `projekt-graph/src/nodes/texture_threshold.rs` |
| `projekt-engine/src/operateurs/texture_seuil.rs` | `projekt-engine/src/operators/texture_threshold.rs` |
| `projekt-graph/src/noeuds/texture_shader.rs` | `projekt-graph/src/nodes/texture_shader.rs` |
| `projekt-engine/src/operateurs/texture_shader.rs` | `projekt-engine/src/operators/texture_shader.rs` |
| `projekt-graph/src/noeuds/texture_transformation.rs` | `projekt-graph/src/nodes/texture_transform.rs` |
| `projekt-engine/src/operateurs/texture_transformation.rs` | `projekt-engine/src/operators/texture_transform.rs` |
| `projekt-graph/src/noeuds/texture_video.rs` | `projekt-graph/src/nodes/texture_video.rs` |
| `projekt-engine/src/operateurs/texture_video.rs` | `projekt-engine/src/operators/texture_video.rs` |
| `projekt-graph/src/noeuds/valeur_lfo.rs` | `projekt-graph/src/nodes/value_lfo.rs` |
| `projekt-engine/src/operateurs/valeur_lfo.rs` | `projekt-engine/src/operators/value_lfo.rs` |
| `projekt-engine/src/operateurs/geometrie_commun.rs` | `projekt-engine/src/operators/geometry_common.rs` |
| `projekt-graph/src/noeuds/geometrie_commun.rs` | `projekt-graph/src/nodes/geometry_common.rs` |

### Autres fichiers

| Ancien chemin | Nouveau chemin |
|---|---|
| `scripts/essai-gui.sh` | `scripts/gui-test.sh` |
| `scripts/essai-gui` | `scripts/gui-test` |
| `docs/essai-gui.md` | `docs/gui-test.md` |
| `docs/essai-gui` | `docs/gui-test` |

Les noms des crates et du binaire sont déjà en anglais et ne changent pas.

## Principaux types et fonctions publics

| Ancien nom | Nouveau nom |
|---|---|
| `PortType::Canaux` | `PortType::Channels` |
| `PortType::Geometrie` | `PortType::Geometry` |
| `PortType::Valeur` | `PortType::Value` |
| `ParamValue::Couleur` | `ParamValue::Color` |
| `ParamValue::Texte` | `ParamValue::Text` |
| `ParamKind::Couleur` | `ParamKind::Color` |
| `ParamKind::Texte` | `ParamKind::Text` |
| `ParamDef::libelle` | `ParamDef::label` |
| `ParamDef::defaut` | `ParamDef::default` |
| `ParamDef::unite` | `ParamDef::unit` |
| `ParamDef::choix` | `ParamDef::choices` |
| `ParamDef::valider` | `ParamDef::validate` |
| `ParamDef::plage` | `ParamDef::range` |
| `PortDef::nom` | `PortDef::name` |
| `PortDef::optionnel` | `PortDef::optional` |
| `NodeKindDef::libelle` | `NodeKindDef::label` |
| `NodeKindDef::categorie` | `NodeKindDef::category` |
| `NodeKindDef::entrees` | `NodeKindDef::inputs` |
| `NodeKindDef::sorties` | `NodeKindDef::outputs` |
| `NodeKindDef::parametres` | `NodeKindDef::params` |
| `NodeKindDef::canaux` | `NodeKindDef::channels` |
| `NodeKindDef::structurel` | `NodeKindDef::structural` |
| `NodeKindDef::avec_entree` | `NodeKindDef::with_input` |
| `NodeKindDef::avec_entree_optionnelle` | `NodeKindDef::with_optional_input` |
| `NodeKindDef::avec_sortie` | `NodeKindDef::with_output` |
| `NodeKindDef::avec_parametre` | `NodeKindDef::with_param` |
| `NodeKindDef::avec_canal` | `NodeKindDef::with_channel` |
| `NodeKindDef::avec_cadrage` | `NodeKindDef::with_framing` |
| `CadrageEntree` | `InputFraming` |
| `EnregistrementNoeud` | `NodeRegistration` |
| `definir_noeud!` | `define_node!` |
| `Node::nom` | `Node::name` |
| `Node::liaisons` | `Node::bindings` |
| `Node::exposes` | `Node::exposed` |
| `Liaison` | `Binding` |
| `Liaison::canal` | `Binding::channel` |
| `Liaison::echelle` | `Binding::scale` |
| `Liaison::decalage` | `Binding::offset` |
| `Liaison::plage` | `Binding::range` |
| `Liaison::appliquer` | `Binding::apply` |
| `Commentaire` | `Comment` |
| `GenreCommentaire` | `CommentKind` |
| `GenreCommentaire::Cadre` | `CommentKind::Frame` |
| `Command::Ungroup::composant` | `Command::Ungroup::component` |
| `Ableton::noms_slots` | `Ableton::slot_names` |
| `Ableton::nom_slot` | `Ableton::slot_name` |
| `Graph::commentaires` | `Graph::comments` |
| `ParamExpose` | `ExposedParam` |
| `FichierComposant` | `ComponentFile` |
| `FichierComposant::noeuds` | `ComponentFile::nodes` |
| `FichierComposant::liens` | `ComponentFile::links` |
| `FichierComposant::vers_json` | `ComponentFile::to_json` |
| `FichierComposant::depuis_json` | `ComponentFile::from_json` |
| `KIND_COMPOSANT` | `KIND_COMPONENT` |
| `KIND_ENTREE` | `KIND_INPUT` |
| `KIND_SORTIE` | `KIND_OUTPUT` |
| `PORT_ENTREE_INTERNE` | `PORT_INNER_INPUT` |
| `PORT_SORTIE_INTERNE` | `PORT_INNER_OUTPUT` |
| `FORMAT_FICHIER` | `FILE_FORMAT` |
| `ModeResolution` | `ResolutionMode` |
| `ModeResolution::Heritee` | `ResolutionMode::Inherited` |
| `ModeResolution::Projet` | `ResolutionMode::Project` |
| `ModeResolution::Fixee` | `ResolutionMode::Fixed` |
| `FormatTexture` | `TextureFormat` |
| `SortieTexture` | `TextureOutput` |
| `SortieTexture::largeur` | `TextureOutput::width` |
| `SortieTexture::hauteur` | `TextureOutput::height` |
| `parametres_communs` | `common_params` |
| `PARAM_LARGEUR` | `PARAM_WIDTH` |
| `PARAM_HAUTEUR` | `PARAM_HEIGHT` |
| `PREFIXE_COMMUN` | `COMMON_PREFIX` |
| `COTE_MAX` | `SIDE_MAX` |
| `RESOLUTION_PROJET_DEFAUT` | `DEFAULT_PROJECT_RESOLUTION` |
| `RESOLUTION_HISTORIQUE` | `LEGACY_RESOLUTION` |
| `ECART_COLONNES` | `COLUMN_GAP` |
| `ECART_LIGNES` | `ROW_GAP` |
| `LARGEUR_NOEUD` | `NODE_WIDTH` |
| `ranger_tous_niveaux` | `arrange_all_levels` |
| `ranger` | `arrange` |
| `est_composant` | `is_component` |
| `port_du_composant` | `component_port` |
| `est_kind_port` | `is_port_kind` |
| `exporter_composant` | `export_component` |
| `reparenter` | `reparent` |
| `plan_groupe` | `group_plan` |
| `plan_degroupe` | `ungroup_plan` |
| `parametres_exposes` | `exposed_params` |
| `commande_importer` | `import_command` |
| `GraphError::TypeNoeudInconnu` | `GraphError::UnknownNodeKind` |
| `GraphError::NoeudInconnu` | `GraphError::UnknownNode` |
| `GraphError::NoeudExistant` | `GraphError::NodeExists` |
| `GraphError::PortInconnu` | `GraphError::UnknownPort` |
| `GraphError::TypesIncompatibles` | `GraphError::IncompatibleTypes` |
| `GraphError::EntreeOccupee` | `GraphError::InputOccupied` |
| `GraphError::LienIntrouvable` | `GraphError::LinkNotFound` |
| `GraphError::ParametreInconnu` | `GraphError::UnknownParam` |
| `GraphError::MauvaisTypeValeur` | `GraphError::WrongValueType` |
| `GraphError::HorsPlage` | `GraphError::OutOfRange` |
| `GraphError::NonFinie` | `GraphError::NotFinite` |
| `GraphError::NomVide` | `GraphError::EmptyName` |
| `GraphError::VersionNonSupportee` | `GraphError::UnsupportedVersion` |
| `GraphError::IdentifiantIncoherent` | `GraphError::InconsistentId` |
| `GraphError::CompteurIncoherent` | `GraphError::InconsistentCounter` |
| `GraphError::ResolutionInvalide` | `GraphError::InvalidResolution` |
| `GraphError::ParametreNonLiable` | `GraphError::ParamNotBindable` |
| `GraphError::SourceSansCanaux` | `GraphError::SourceWithoutChannels` |
| `GraphError::CanalVide` | `GraphError::EmptyChannel` |
| `GraphError::LiaisonIntrouvable` | `GraphError::BindingNotFound` |
| `GraphError::CommentaireInconnu` | `GraphError::UnknownComment` |
| `GraphError::CommentaireExistant` | `GraphError::CommentExists` |
| `GraphError::CommentaireIncoherent` | `GraphError::InconsistentComment` |
| `GraphError::TailleInvalide` | `GraphError::InvalidSize` |
| `GraphError::CheminIntrouvable` | `GraphError::PathNotFound` |
| `GraphError::CheminAmbigu` | `GraphError::AmbiguousPath` |
| `GraphError::PasUnComposant` | `GraphError::NotAComponent` |
| `GraphError::ParentInvalide` | `GraphError::InvalidParent` |
| `GraphError::PortHorsComposant` | `GraphError::PortOutsideComponent` |
| `Operateur` | `Operator` |
| `FabriqueOperateur` | `OperatorFactory` |
| `Resultat` | `OpResult` |
| `Resultat::Canaux` | `OpResult::Channels` |
| `Contexte` | `Context` |
| `Ressources` | `Resources` |
| `Params::entier` | `Params::int` |
| `Params::texte` | `Params::text` |
| `Params::booleen` | `Params::bool` |
| `Params::couleur` | `Params::color` |
| `Entree` | `Input` |
| `TextureNoeud` | `NodeTexture` |
| `EtatGpu` | `GpuState` |
| `TextureHistorique` | `HistoryTexture` |
| `TamponProfondeur` | `DepthBuffer` |
| `Maillage` | `Mesh` |
| `Sommet` | `Vertex` |
| `Geometrie` | `Geometry` |
| `Materiau` | `Material` |
| `Lumiere` | `Light` |
| `GenreLumiere` | `LightKind` |
| `Disposition` | `Layout` |
| `Ajustement` | `Fit` |
| `TypeLiaison` | `BindingKind` |
| `MesureGpu` | `GpuTimer` |
| `MesuresImage` | `FrameTimings` |
| `ImageMesuree` | `TimedFrame` |
| `PipelinePleinEcran` | `FullscreenPipeline` |
| `OperateurPleinEcran` | `FullscreenOperator` |
| `PleinEcran` | `Fullscreen` |
| `PipelineCompute` | `ComputePipeline` |
| `PipelineRendu3d` | `Render3dPipeline` |
| `ConfigRendu3d` | `Render3dConfig` |
| `PasseScene` | `ScenePass` |
| `Cible3d` | `Target3d` |
| `Dessin` | `Draw` |
| `DispositionSommets` | `VertexLayout` |
| `Rendu3d` | `Render3d` |
| `Particules` | `Particles` |
| `Producteur` | `Producer` |
| `NoeudGeometrie` | `GeometryNode` |
| `creer_headless` | `new_headless` |
| `creer_texture` | `create_texture` |
| `VARIABLE_BACKEND` | `BACKEND_VAR` |
| `INSTANCES_MAX` | `MAX_INSTANCES` |
| `SOMMETS_MAX` | `MAX_VERTICES` |
| `Hote` | `Host` |
| `Pont` | `Bridge` |
| `Requete` | `Request` |
| `Reponse` | `Response` |
| `Moment` | `Instant` |
| `Moment::Temps` | `Instant::Time` |
| `ActionTransport` | `TransportAction` |
| `ActionTransport::Lecture` | `TransportAction::Play` |
| `ActionTransport::AllerA` | `TransportAction::Seek` |
| `DemandeApercu` | `PreviewRequest` |
| `EtatApercu` | `PreviewState` |
| `DemandeCadrage` | `SnapshotRequest` |
| `DemandeTransport` | `TransportRequest` |
| `EtatGraphe` | `GraphState` |
| `ErreurNoeud` | `NodeError` |
| `RapportErreurs` | `ErrorReport` |
| `ResultatHistorique` | `HistoryResult` |
| `CommandeMcp` | `McpCommand` |
| `NoeudMcp` | `McpNode` |
| `PortMcp` | `McpPort` |
| `ErreurCommande` | `CommandError` |
| `IdCree` | `CreatedId` |
| `ResultatLot` | `BatchResult` |
| `ServeurMcp` | `McpServer` |
| `Outils` | `Tools` |
| `CanalValeur` | `ChannelValue` |
| `NoeudCanaux` | `ChannelsNode` |
| `appliquer_commandes` | `apply_commands` |
| `annuler_depuis_mcp` | `undo_from_mcp` |
| `refaire_depuis_mcp` | `redo_from_mcp` |
| `catalogue_json` | `catalog_json` |
| `types_de_noeuds` | `node_types` |
| `FORMAT_CATALOGUE` | `CATALOG_FORMAT` |
| `produit_des_canaux` | `produces_channels` |
| `rapport_canaux` | `channels_report` |
| `TAILLE_SNAPSHOT_DEFAUT` | `DEFAULT_SNAPSHOT_SIZE` |
| `TAILLE_SNAPSHOT_MAX` | `MAX_SNAPSHOT_SIZE` |
| `PORT_DEFAUT` | `DEFAULT_PORT` |
| `VARIABLE_PORT` | `PORT_VAR` |
| `HOTES_AUTORISES` | `ALLOWED_HOSTS` |
| `ORIGINES_AUTORISEES` | `ALLOWED_ORIGINS` |
| `demarrer` | `start` |
| `demarrer_avec_reveil` | `start_with_wakeup` |
| `Reveil` | `Wakeup` |
| `valeur_json` | `value_json` |
| `REFUS_ANNULER` | `UNDO_REFUSED` |
| `REFUS_REFAIRE` | `REDO_REFUSED` |
| `png_borne` | `bounded_png` |
| `CommandeMcp::AjouterNoeud` | `McpCommand::AddNode` |
| `CommandeMcp::SupprimerNoeud` | `McpCommand::RemoveNode` |
| `CommandeMcp::Relier` | `McpCommand::Connect` |
| `CommandeMcp::Delier` | `McpCommand::Disconnect` |
| `CommandeMcp::ReglerParametre` | `McpCommand::SetParam` |
| `CommandeMcp::LierModulation` | `McpCommand::BindModulation` |
| `CommandeMcp::DelierModulation` | `McpCommand::UnbindModulation` |
| `CommandeMcp::DeplacerNoeud` | `McpCommand::MoveNode` |
| `CommandeMcp::RenommerNoeud` | `McpCommand::RenameNode` |
| `CommandeMcp::RangerNoeuds` | `McpCommand::ArrangeNodes` |
| `CommandeMcp::Grouper` | `McpCommand::Group` |
| `CommandeMcp::Degrouper` | `McpCommand::Ungroup` |
| `CommandeMcp::ExposerParametre` | `McpCommand::ExposeParam` |
| `CommandeMcp::MasquerParametre` | `McpCommand::HideParam` |
| `Hote::graphe` | `Host::graph` |
| `Hote::appliquer` | `Host::apply` |
| `Hote::erreurs` | `Host::errors` |
| `Hote::annuler` | `Host::undo` |
| `Hote::refaire` | `Host::redo` |
| `Hote::canaux` | `Host::channels` |
| `Hote::enregistrer` | `Host::save` |
| `Hote::ouvrir` | `Host::open` |
| `Hote::apercu` | `Host::preview` |
| `Hote::snapshot_a` | `Host::snapshot_at` |
| `Hote::dossier_exemples` | `Host::examples_folder` |
| `Pont::traiter` | `Bridge::process` |
| `HoteMcp` | `McpHost` |
| `LecteurFichier` | `FilePlayer` |
| `Analyseur` | `Analyzer` |
| `Mesure` | `Measure` |
| `Piste` | `Track` |
| `Instantane` | `Snapshot` |
| `EntreeAudio` | `AudioInput` |
| `Genre` | `DeviceKind` |
| `NOMS_CANAUX` | `CHANNEL_NAMES` |
| `SORTIE_SYSTEME` | `SYSTEM_OUTPUT` |
| `MONITEUR_SYSTEME` | `SYSTEM_MONITOR` |
| `Miroir` | `Mirror` |
| `Projet` | `Project` |
| `Configuration` | `Settings` |
| `Catalogue` | `Catalog` |
| `Commande::Interface` | `CliCommand::Ui` |
| `Commande::Aide` | `CliCommand::Help` |
| `Commande::Catalogue` | `CliCommand::Catalog` |
| `Apercus` | `Previews` |
| `ModeApercu` | `PreviewMode` |
| `ModeApercu::Tous` | `PreviewMode::All` |
| `ModeApercu::Sortie` | `PreviewMode::Output` |
| `ModeApercu::Survol` | `PreviewMode::Hover` |
| `ModeApercu::Fige` | `PreviewMode::Frozen` |
| `Vue` | `View` |
| `Ecran` | `Screen` |
| `Controleur` | `Controller` |
| `Manifeste` | `Manifest` |
| `Evenement` | `Event` |
| `Etape` | `Step` |
| `Progression` | `Progress` |
| `HistoriqueCanaux` | `ChannelHistory` |
| `Pilotage` | `Remote` |
| `Presse` | `Clipboard` |
| `TamponCode` | `CodeBuffer` |
| `Depot` | `Drop` |
| `EtatCommentaires` | `CommentsState` |
| `Limite` | `FrameLimit` |
| `Limite::Illimitee` | `FrameLimit::Unlimited` |

### Surface de `projekt-engine` (opérateurs, contexte, aides partagées)

Noms anglais choisis pour l'API du moteur partagée entre fichiers (les lignes `Type::membre` donnent le membre, le nom du type est le nouveau). L'en-tête WGSL construit par `header()` (anciennement `entete`) déclare `struct Uniforms`, `u` (champs `p`, `q`, `r`, `s`, `t`, `globals`), l'échantillonneur `smp` et `struct VertexOutput` ; `WGSL_FIT` déclare `source_uv` et `in_source` ; l'en-tête 3D partagé de `scene_3d.rs` utilise `background`, `near`, `far`, `depth`, `color`, `height`, `normal`, `noise`. Le point d'accroche des shaders `fn material(s: Surface)` (`geometry.material` et `texture.render3d`) et l'adaptateur historique `fn effect(uv)` de `texture.shader` sont renommés aussi : `scripts/migrate-projekt.py --rename-shader-api` les convertit dans les projets enregistrés.

Valeurs de données (texte écrit dans les fichiers, pas des libellés) : le périphérique audio de `audio.analysis` vaut `system output` (anciennement `sortie système`) et `output: <nom>` (anciennement `sortie : <nom>`), convertis par le script (`data_values` de la table de renommage). L'interface les affiche en français par le catalogue (`audio.device.*`).

| Ancien nom | Nouveau nom |
|---|---|
| `EngineError::Graphe` | `EngineError::Graph` |
| `EngineError::Adaptateur` | `EngineError::Adapter` |
| `EngineError::Peripherique` | `EngineError::Device` |
| `EngineError::PasDeTexture` | `EngineError::NoTexture` |
| `EngineError::Lecture` | `EngineError::Read` |
| `EvalReport::recalcules` | `EvalReport::recomputed` |
| `EvalReport::reutilises` | `EvalReport::reused` |
| `Engine::resolution_du_graphe` | `Engine::graph_resolution` |
| `Engine::set_dossier_projet` | `Engine::set_project_folder` |
| `Engine::dossier_projet` | `Engine::project_folder` |
| `Engine::textures_creees` | `Engine::created_textures` |
| `Engine::textures_libres` | `Engine::free_textures` |
| `Engine::texture_port` | `Engine::port_texture` |
| `Engine::taille` | `Engine::size` |
| `Engine::erreur` | `Engine::error` |
| `Engine::en_attente_de_donnees` | `Engine::awaiting_data` |
| `Engine::avertissement` | `Engine::warning` |
| `Engine::niveau_capte` | `Engine::captured_level` |
| `Engine::valeur_liee` | `Engine::bound_value` |
| `Engine::temps_calcul` | `Engine::compute_time` |
| `Engine::mesure_gpu_disponible` | `Engine::gpu_timing_available` |
| `Engine::mode_mesure_gpu` | `Engine::gpu_timing_mode` |
| `Engine::echecs_mesure_gpu` | `Engine::gpu_timing_failures` |
| `Engine::gpu_image` | `Engine::gpu_frame` |
| `Engine::gpu_image_courante` | `Engine::gpu_frame_current` |
| `Engine::commencer_mesure_apercus` | `Engine::begin_preview_timing` |
| `Engine::terminer_mesure_apercus` | `Engine::end_preview_timing` |
| `Engine::soumis_mesure_apercus` | `Engine::submitted_preview_timing` |
| `Engine::cadence_sortie` | `Engine::output_frame_rate` |
| `Engine::cout_gpu` | `Engine::gpu_cost` |
| `Engine::couts_gpu` | `Engine::gpu_costs` |
| `Engine::relever_gpu` | `Engine::collect_gpu` |
| `Engine::valeur` | `Engine::value` |
| `Engine::geometrie` | `Engine::geometry` |
| `Engine::canaux` | `Engine::channels` |
| `Engine::commande` | `Engine::command` |
| `Operateur::preparer` | `Operator::prepare` |
| `Operateur::temporel` | `Operator::time_dependent` |
| `Operateur::evaluer` | `Operator::evaluate` |
| `Operateur::pret` | `Operator::ready` |
| `Operateur::info` | `Operator::info` |
| `Operateur::niveau_capte` | `Operator::captured_level` |
| `Operateur::commande` | `Operator::command` |
| `Operateur::textures_secondaires` | `Operator::secondary_textures` |
| `Resultat::Image` | `OpResult::Image` |
| `Resultat::Valeur` | `OpResult::Value` |
| `Resultat::Geometrie` | `OpResult::Geometry` |
| `Resultat::Relais` | `OpResult::Relay` |
| `Resultat::Inchange` | `OpResult::Unchanged` |
| `FabriqueOperateur::creer` | `OperatorFactory::create` |
| `operateur!` | `operator!` |
| `plein_ecran!` | `fullscreen!` |
| `creer_par_defaut` | `create_default` |
| `fabrique` | `factory` |
| `fabriques` | `factories` |
| `format_wgpu` | `wgpu_format` |
| `Params::avec_resolus` | `Params::with_resolved` |
| `Params::empreinte` | `Params::fingerprint` |
| `Params::valeur` | `Params::value` |
| `Entree::valeur` | `Input::value` |
| `Entree::canaux` | `Input::channels` |
| `Entree::geometrie` | `Input::geometry` |
| `Entree::texture` | `Input::texture` |
| `TextureNoeud::vue` | `NodeTexture::view` |
| `TextureNoeud::largeur` | `NodeTexture::width` |
| `TextureNoeud::hauteur` | `NodeTexture::height` |
| `Contexte::encodeur` | `Context::encoder` |
| `Contexte::noeud` | `Context::node` |
| `Contexte::temps` | `Context::time` |
| `Contexte::sortie` | `Context::output` |
| `Contexte::resolution_projet` | `Context::project_resolution` |
| `Contexte::dossier_projet` | `Context::project_folder` |
| `Contexte::entree` | `Context::input` |
| `Contexte::vue_ou_vide` | `Context::view_or_empty` |
| `Contexte::texture_precedente` | `Context::previous_texture` |
| `Contexte::en_attente` | `Context::pending` |
| `Contexte::texture_du_noeud` | `Context::node_texture` |
| `Contexte::geometrie` | `Context::geometry` |
| `Contexte::valeur` | `Context::value` |
| `Contexte::canaux` | `Context::channels` |
| `Contexte::canal` | `Context::channel` |
| `Contexte::texture_sortie` | `Context::output_texture` |
| `Contexte::format_sortie` | `Context::output_format` |
| `Contexte::effacer` | `Context::clear` |
| `Contexte::dessiner` | `Context::draw` |
| `Contexte::pipeline_compute` | `Context::compute_pipeline` |
| `Contexte::calculer` | `Context::compute` |
| `Contexte::pipeline_3d` | `Context::pipeline_3d` |
| `Contexte::dessiner_3d` | `Context::draw_3d` |
| `Contexte::creer_texture` | `Context::create_texture` |
| `PleinEcran::ENTREES` | `Fullscreen::INPUTS` |
| `PleinEcran::FRAGMENT` | `Fullscreen::FRAGMENT` |
| `PleinEcran::uniformes` | `Fullscreen::uniforms` |
| `PleinEcran::temporel` | `Fullscreen::time_dependent` |
| `Uniformes::globales` | `Uniforms::globals` |
| `entete` | `header` |
| `PipelinePleinEcran::compiler` | `FullscreenPipeline::compile` |
| `PipelinePleinEcran::compiler_avec` | `FullscreenPipeline::compile_with` |
| `PipelineCompute::compiler` | `ComputePipeline::compile` |
| `PipelineCompute::executer` | `ComputePipeline::execute` |
| `PipelineRendu3d::compiler` | `Render3dPipeline::compile` |
| `PipelineRendu3d::dessiner` | `Render3dPipeline::draw` |
| `TypeLiaison::Uniforme` | `BindingKind::Uniform` |
| `TypeLiaison::Texture` | `BindingKind::Texture` |
| `TypeLiaison::TextureFiltrable` | `BindingKind::FilterableTexture` |
| `TypeLiaison::Echantillonneur` | `BindingKind::Sampler` |
| `TypeLiaison::Stockage` | `BindingKind::Storage` |
| `TypeLiaison::TextureStockage` | `BindingKind::StorageTexture` |
| `TypeLiaison::Stockage::lecture_seule` | `BindingKind::Storage::read_only` |
| `Liaison::Uniforme` | `Binding::Uniform` |
| `Liaison::Texture` | `Binding::Texture` |
| `Liaison::Echantillonneur` | `Binding::Sampler` |
| `Liaison::Stockage` | `Binding::Storage` |
| `Liaison::TextureStockage` | `Binding::StorageTexture` |
| `EtatNoeud` | `NodeState` |
| `ClePool` | `PoolKey` |
| `TempsGpu` | `GpuTimes` |
| `TextureHistorique::ecriture` | `HistoryTexture::write` |
| `TextureHistorique::precedente` | `HistoryTexture::previous` |
| `TextureHistorique::permuter` | `HistoryTexture::swap` |
| `TamponProfondeur::vue` | `DepthBuffer::view` |
| `TamponProfondeur::avec_echantillons` | `DepthBuffer::with_samples` |
| `FORMAT_PROFONDEUR` | `DEPTH_FORMAT` |
| `EtatGpu::tampon_stockage` | `GpuState::storage_buffer` |
| `EtatGpu::texture_historique` | `GpuState::history_texture` |
| `EtatGpu::profondeur` | `GpuState::depth` |
| `MesureGpu::commencer` | `GpuTimer::begin` |
| `MesureGpu::commencer_apercus` | `GpuTimer::begin_previews` |
| `MesureGpu::fin_apercus` | `GpuTimer::end_previews` |
| `MesureGpu::terminer` | `GpuTimer::finish` |
| `MesureGpu::echecs` | `GpuTimer::failures` |
| `MesureGpu::mode` | `GpuTimer::mode` |
| `MesuresImage::noeuds` | `FrameTimings::nodes` |
| `MesuresImage::apercus` | `FrameTimings::previews` |
| `MODE_PASSE` | `PASS_MODE` |
| `MODE_ENCODEUR` | `ENCODER_MODE` |
| `fonctionnalites_mesure` | `timing_features` |
| `backends_depuis` | `backends_from` |
| `Sommet::normale` | `Vertex::normal` |
| `Instance::matrice` | `Instance::matrix` |
| `Instance::couleur` | `Instance::color` |
| `Instance::identite` | `Instance::identity` |
| `Maillage::sommets` | `Mesh::vertices` |
| `Maillage::avec_texture` | `Mesh::with_texture` |
| `Maillage::nb_triangles` | `Mesh::triangle_count` |
| `Maillage::bornes` | `Mesh::bounds` |
| `Maillage::aretes` | `Mesh::edges` |
| `Maillage::tampons` | `Mesh::buffers` |
| `Maillage::vue_texture` | `Mesh::texture_view` |
| `TamponsMaillage` | `MeshBuffers` |
| `TamponsMaillage::sommets` | `MeshBuffers::vertices` |
| `TamponsMaillage::nb_indices` | `MeshBuffers::index_count` |
| `TamponsMaillage::aretes` | `MeshBuffers::edges` |
| `TamponsMaillage::nb_aretes` | `MeshBuffers::edge_count` |
| `ImageRgba` | `Rgba8Image` |
| `Geometrie::maillage` | `Geometry::mesh` |
| `Geometrie::materiau` | `Geometry::material` |
| `Geometrie::lumiere` | `Geometry::light` |
| `Geometrie::depuis_maillage` | `Geometry::from_mesh` |
| `Geometrie::avec_instances` | `Geometry::with_instances` |
| `Geometrie::heritant_de` | `Geometry::inheriting_from` |
| `Geometrie::depuis_lumiere` | `Geometry::from_light` |
| `Geometrie::avec_materiau` | `Geometry::with_material` |
| `Geometrie::avec_autres_instances` | `Geometry::with_other_instances` |
| `Geometrie::nb_sommets` | `Geometry::vertex_count` |
| `Geometrie::nb_instances` | `Geometry::instance_count` |
| `Geometrie::tampon_instances` | `Geometry::instance_buffer` |
| `Geometrie::sphere_englobante` | `Geometry::bounding_sphere` |
| `Geometrie::cuire` | `Geometry::bake` |
| `matrice_trs` | `trs_matrix` |
| `echelle` | `scale` |
| `transformer_point` | `transform_point` |
| `calculer_normales` | `compute_normals` |
| `fusionner` | `merge` |
| `plan` | `plane` |
| `tore` | `torus` |
| `cylindre` | `cylinder` |
| `Materiau::couleur` | `Material::color` |
| `Materiau::texture_couleur` | `Material::color_texture` |
| `Materiau::emission` | `Material::emission` |
| `Materiau::texture_emission` | `Material::emission_texture` |
| `Materiau::rugosite` | `Material::roughness` |
| `Materiau::deplacement` | `Material::displacement` |
| `Materiau::texture_deplacement` | `Material::displacement_texture` |
| `Materiau::emet` | `Material::emits` |
| `Lumiere::genre` | `Light::kind` |
| `Lumiere::couleur` | `Light::color` |
| `Lumiere::portee` | `Light::range` |
| `GenreLumiere::Ambiante` | `LightKind::Ambient` |
| `GenreLumiere::Directionnelle` | `LightKind::Directional` |
| `GenreLumiere::Ponctuelle` | `LightKind::Point` |
| `Ajustement::Remplir` | `Fit::Fill` |
| `Ajustement::ToutMontrer` | `Fit::ShowAll` |
| `Ajustement::Etirer` | `Fit::Stretch` |
| `Ajustement::depuis_entier` | `Fit::from_int` |
| `Ajustement::echelle` | `Fit::scale` |
| `WGSL_AJUSTEMENT` | `WGSL_FIT` |
| `resoudre_chemin` | `resolve_path` |
| `relativiser` | `relativize` |
| `Camera::cible` | `Camera::target` |
| `Camera::haut` | `Camera::up` |
| `Camera::champ_de_vision` | `Camera::field_of_view` |
| `Camera::proche` | `Camera::near` |
| `Camera::loin` | `Camera::far` |
| `Camera::orbite` | `Camera::orbit` |
| `Camera::vue` | `Camera::view` |
| `Camera::vue_projection` | `Camera::view_projection` |
| `identite` | `identity` |
| `multiplier` | `multiply` |
| `DispositionSommets::pas` | `VertexLayout::step` |
| `DispositionSommets::attributs` | `VertexLayout::attributes` |
| `Render3dConfig::topologie` | `Render3dConfig::topology` |
| `Render3dConfig::profondeur` | `Render3dConfig::depth` |
| `Render3dConfig::dispositions` | `Render3dConfig::layouts` |
| `Render3dConfig::liaisons` | `Render3dConfig::bindings` |
| `Render3dConfig::additif` | `Render3dConfig::additive` |
| `Render3dConfig::echantillons` | `Render3dConfig::samples` |
| `Render3dConfig::ecriture_profondeur` | `Render3dConfig::depth_write` |
| `Render3dConfig::comparaison` | `Render3dConfig::comparison` |
| `Render3dConfig::deuxieme_cible` | `Render3dConfig::second_target` |
| `Cible3d::couleur` | `Target3d::color` |
| `Cible3d::profondeur` | `Target3d::depth` |
| `Cible3d::fond` | `Target3d::background` |
| `Dessin::sommets` | `Draw::vertices` |
| `Dessin::nb_sommets` | `Draw::vertex_count` |
| `Dessin::nb_instances` | `Draw::instance_count` |
| `PasseScene::couleur` | `ScenePass::color` |
| `PasseScene::deuxieme` | `ScenePass::second` |
| `PasseScene::profondeur` | `ScenePass::depth` |
| `PasseScene::fond` | `ScenePass::background` |
| `PasseScene::ouvrir` | `ScenePass::open` |
| `INSTANCES_MAX` | `MAX_INSTANCES` |
| `SOMMETS_MAX` | `MAX_VERTICES` |
| `operators::geometry_common::Producteur::produire` | `Producer::produce` |
| `operators::geometry_common::Producteur::cle` | `Producer::key` |
| `operators::geometry_common::Producteur::ENTREES` | `Producer::INPUTS` |
| `operators::geometry_common::NoeudGeometrie` | `GeometryNode` |
| `operators::geometry_instances::Disposition::Grille` | `Layout::Grid` |
| `operators::geometry_instances::Disposition::Cercle` | `Layout::Circle` |
| `operators::geometry_instances::Disposition::Aleatoire` | `Layout::Random` |
| `operators::geometry_instances::Disposition::Orbites` | `Layout::Orbits` |
| `operators::texture_render3d::Reglages` | `Settings` |
| `operators::scene_3d::CHAMPS` | `FIELDS` |
| `operators::scene_3d::LIAISONS` | `BINDINGS` |
| `operators::scene_3d::EN_TETE` | `HEADER` |
| `operators::scene_3d::grille` | `grid` |
| `operators::scene_3d::tampon` | `buffer` |
| `operators::texture_glsl::traduire` | `translate` |
| `tests::moteur` | `tests::engine` |
| `tests::ajouter` | `tests::add_node` |
| `tests::lier` | `tests::link` |
| `tests::supprimer_lien` | `tests::unlink` |
| `tests::proche` | `tests::approx_eq` |
| `tests::entier` | `tests::int` |
| `tests::ableton_simule` | `tests::simulated_ableton` |
| `tests::msg_niveau` | `tests::msg_level` |
| `operators::geometry_common::tests::nouveau` | `tests::new_history` |
| `operators::geometry_common::tests::apercu_dessine` | `tests::preview_drawn` |
| `operators::geometry_common::entier_non_negatif` | `non_negative_int` |
