# Caméra de profondeur

Aucun capteur réel (Kinect, RealSense, etc.) n'est pris en charge, et aucune bibliothèque de
pilote n'est liée. Les nœuds lisent une scène simulée ou un enregistrement, et l'interface le dit.

## Morceaux

| Où | Rôle |
|---|---|
| `projekt-engine/src/depth_source.rs` | trait `DepthSource`, fil `DepthStream`, sources `Simulated` et `RecordingSource`, format d'enregistrement |
| `texture.depth_camera` | profondeur normalisée (`output`), couleur (`color`), canaux |
| `geometry.depth_points` | nuage de points à partir d'une texture de profondeur |

## Source

Une image (`DepthFrame`) porte la profondeur en mètres (0 : non mesuré), une couleur RGBA
facultative alignée sur la profondeur (même taille), les focales et le centre optique en pixels,
et un horodatage en secondes. Repère caméra : x à droite, y vers le bas, z vers l'avant. Le pixel
`(i, j)` couvre `[i, i + 1) x [j, j + 1)`.

La source tourne sur son fil ; le rendu prend la dernière image sans attendre (`try_lock`). Le
temps du projet est transmis à la source : la scène simulée et les enregistrements suivent la
timeline. Pendant un export hors ligne, la source est lue directement, sans fil : deux exports
donnent les mêmes images de profondeur.

## Nœuds

- `output` : 0 à `near`, 1 à `far`, comme la sortie `depth` du Rendu 3D. Les trous et ce qui
  dépasse `far` valent 1. L'alpha est nul hors de l'image (ajustement).
- SSAO : relier `output` à `depth`, et reporter `near`, `far` et le champ vertical affiché sur le
  nœud caméra dans les paramètres `near`, `far`, `fov` du SSAO.
- Relief 3D : relier `output` à `depth` (et `color` à `color`). La hauteur suit la luminance :
  cocher « Inverser » (ou mettre un relief négatif) pour que le proche ressorte.
- Points de profondeur : relier `output` à `depth`, `color` à `color` et `channels` à `optics`.
  Le pas grandit de lui-même pour rester sous `max_points` (500 000 au plus). La relecture GPU
  est asynchrone : le nuage a une ou deux images de retard.
- « Boucher les trous » ferme les suites d'au plus 24 pixels source, avec la plus lointaine des
  deux profondeurs voisines (lignes, puis colonnes).

## Format d'enregistrement `.pjdepth`, version 1

Petit-boutiste. En-tête de 44 octets :

| Octets | Contenu |
|---|---|
| 0 à 7 | `PJDEPTH\0` |
| 8 | u32 version (1) |
| 12, 16 | u32 largeur, hauteur (1 à 2048) |
| 20 | u32 options : bit 0, couleur présente ; les autres à 0 |
| 24 à 39 | f32 fx, fy, cx, cy |
| 40 | u32 nombre d'images (1 à 100 000) |

Puis, pour chaque image, un bloc de taille fixe : f64 horodatage (secondes depuis la première,
croissant), largeur x hauteur u16 de profondeur en millimètres (0 : non mesuré), et avec la
couleur largeur x hauteur triplets RGB8.

La longueur du fichier doit correspondre exactement à l'en-tête : elle est vérifiée avant toute
allocation. Les images sont lues une à une. Lecture en boucle, la dernière image durant
l'intervalle moyen.

Écriture : `write_recording(chemin, &images)`, ou `RecordingWriter` image par image (`new`,
`push`, `finish`). Sans `finish`, le nombre d'images reste à 0 et le fichier est refusé.

## Ajouter un pilote

1. Implémenter `DepthSource` : `frame_rate` et `next_frame`. `next_frame` ignore `clock`, attend
   la prochaine image du capteur (100 ms au plus, pour que le fil puisse s'arrêter), aligne la
   couleur sur la profondeur, convertit en mètres. Un capteur absent ou débranché renvoie une
   erreur : le fil rouvre la source une seconde plus tard.
2. L'ouvrir dans `open_source` (`operators/texture_depth_camera.rs`) et ajouter un choix au
   paramètre `source` (définition du nœud et catalogues `nodes_depth.toml`).
3. Retirer les mentions « aucun capteur réel » des catalogues. Pendant un export hors ligne, un
   capteur réel n'a pas de sens : garder une source rejouable pour l'export.

Rien d'autre ne change : fil, envoi au GPU, canaux et nuage de points sont communs. Une
bibliothèque de pilote se charge de préférence à l'exécution (voir `leapc.rs`), et sa licence
s'ajoute à `THIRD_PARTY.md`.
