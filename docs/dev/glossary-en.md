# Glossaire français -> anglais

Référence unique pour toutes les traductions de Projekt (catalogues `locales/en/` et documentation). Un terme présent ici se traduit toujours de la même façon. Un terme absent et réutilisé à plusieurs endroits s'ajoute ici.

## Règles de style

- **Anglais simple et direct** : phrases courtes, mots courants. Les lecteurs ne sont pas tous anglophones.
- **Anglais américain** : color, center, gray, behavior, analyze.
- **Sentence case** pour les textes de l'interface, comme en français : menus, boutons, titres de fenêtres et de panneaux, paramètres, choix (`Save as`, `Check for updates`, `Point size`).
- **Exception, les noms des types de nœuds** sont des noms propres, avec une majuscule à chaque mot : `Screen Output`, `Audio Player`, `3D Render`. On les écrit ainsi partout où l'on cite le nœud (descriptions, messages d'erreur, documentation).
- **Les types de ports** cités comme types prennent une majuscule : Texture, Channels, Geometry, Value.
- **Pas de tiret cadratin ni demi-cadratin** : un tiret simple `-`, ou deux phrases.
- **Adresse à l'utilisateur** : « vous » devient « you » ; une action s'écrit à l'impératif (`Drop a file`, `Restart Projekt`).
- **Bulles d'aide et descriptions de nœuds** à la 3e personne : « Charge une image » -> `Loads an image`.
- **Ponctuation anglaise** : pas d'espace avant `:` `?` `!`, guillemets droits `\"...\"` à la place de « ... », point décimal (`0.5`, « 0,01 à 10 » -> `0.01 to 10`).
- **Unités** : `Mo` -> `MB`, `octets` -> `bytes`, `i/s` -> `fps`, `images par seconde` -> `frames per second`.
- **Touches** : `Maj` -> `Shift`, `Entrée` -> `Enter`, `Échap` -> `Esc`, `Suppr` -> `Delete`, `Retour arrière` -> `Backspace`, `Accueil` -> `Home`, `Espace` -> `Space`, `Molette` -> `Mouse wheel`, `Clic droit` -> `Right-click`, `glisser` -> `drag`, `ZQSD` -> `WASD`.
- **Ne se traduisent pas** : les clés, les `{arguments}`, les identifiants (types de nœuds, paramètres, ports, noms de canaux), les noms d'options et de variables d'environnement, les noms de produits (Projekt, Projekt Link, Ableton Live, Spout, NDI, Leap Motion).

## Points d'attention dans les catalogues

- `toast.guess.*` : ce sont des **listes de mots-clés** séparés par `|`, comparés aux messages affichés pour choisir la couleur de la notification. Mettre les mots anglais que contiennent réellement les messages traduits (`not found|invalid|cannot|error|failed`).
- `*.keywords` : mots de recherche de la bibliothèque, séparés par des virgules. Mettre les mots qu'un anglophone taperait.
- « image » désigne souvent une **frame** (une image calculée) et parfois un fichier image : « temps GPU par image » -> `GPU time per frame`, « nœud Image » -> `Image node`.
- « canal » désigne un signal nommé (`channel`), mais les canaux d'une texture sont aussi des `channels` (red, green, blue, alpha).
- « scène » : scène 3D ou scène Ableton, `scene` dans les deux cas.
- « cadre » (rectangle qui regroupe des nœuds) -> `frame` ; « cadrer » -> `frame` (la vue) ; « Cadrage » (fenêtre de la caméra) -> `Framing` ; « recadrer » -> `crop`.

## Graphe et nœuds

| Français | Anglais |
|---|---|
| nœud | node |
| lien, fil, câble | link, wire (préférer `wire` pour le trait, `link` pour la relation) |
| relier, brancher | connect |
| délier, débrancher | unlink, disconnect |
| port | port |
| entrée | input |
| sortie | output |
| Texture | Texture |
| Canaux | Channels |
| canal | channel |
| Géométrie | Geometry |
| Valeur | Value |
| paramètre | parameter |
| réglage | setting (ou `parameter` quand il s'agit d'un paramètre de nœud) |
| liaison (à un canal) | binding |
| Lier à un canal | Bind to a channel |
| Délier (un réglage lié) | Unbind |
| modulation | modulation |
| convertisseur | converter |
| Composant | Component |
| Entrée de composant, Sortie de composant | Component Input, Component Output |
| Grouper en composant, Dégrouper | Group into component, Ungroup |
| Replicator, copie | Replicator, copy |
| graphe | graph |
| éditeur (de nœuds) | (node) editor |
| note, cadre | note, frame |
| Ranger les nœuds | Arrange nodes |

## Interface et fichiers

| Français | Anglais |
|---|---|
| Bibliothèque | Library |
| Arborescence | Project tree |
| panneau | panel |
| fenêtre | window |
| Visionneuse | Viewer |
| aperçu | preview |
| miniature | thumbnail |
| épingler | pin |
| figé | frozen |
| au survol | on hover |
| infobulle, bulle d'aide | tooltip |
| notification | notification |
| journal | log |
| raccourci clavier | keyboard shortcut |
| Fichier, Édition, Vue, Aide | File, Edit, View, Help |
| Langue, Automatique (système) | Language, Automatic (system) |
| Nouveau, Ouvrir, Enregistrer, Enregistrer sous | New, Open, Save, Save as |
| Annuler (l'action précédente), Rétablir | Undo, Redo |
| Annuler (un dialogue, une tâche) | Cancel |
| Copier, Couper, Coller, Dupliquer, Supprimer | Copy, Cut, Paste, Duplicate, Delete |
| déposer (un fichier) | drop |
| Parcourir… | Browse… |
| Recharger | Reload |
| mise à jour | update |
| projet | project |
| exemple | example |
| Exporter la vidéo | Export video |
| hors ligne | offline |

## Rendu, sortie et performance

| Français | Anglais |
|---|---|
| rendu | render, rendering |
| Rendu 3D | 3D Render |
| Sortie écran | Screen Output |
| plein écran | fullscreen |
| écran | screen (moniteur : display) |
| projecteur (vidéo) | projector |
| projecteur (lumière dirigée) | spotlight |
| image (calculée) | frame |
| cadence (d'images) | frame rate |
| fluidité | smoothness |
| carte graphique, processeur | graphics card (GPU), processor (CPU) |
| coût GPU | GPU cost |
| pilote | driver |
| résolution, largeur, hauteur | resolution, width, height |
| Partage d'image | Video sharing |
| Capture d'écran (nœud) | Screen Capture |

## Image et texture

| Français | Anglais |
|---|---|
| rétroaction | feedback |
| traînée | trail |
| Flou | Blur |
| Mélange | Mix |
| fusion (mode de) | blend (mode) |
| Fusion (de géométries ou de canaux) | Merge |
| Composite | Composite |
| Recadrage | Crop |
| Déplacement, carte de déplacement | Displace, displacement map |
| Déformation par carte | Remap |
| Dégradé | Gradient |
| Bruit | Noise |
| Contours | Edges |
| Seuil | Threshold |
| Niveaux | Levels |
| Masque | Mask |
| Incrustation couleur, Incrustation luminance | Chroma Key, Luma Key |
| Décalage chromatique | Chromatic Shift |
| Carte de couleurs | Color Map |
| Teinte / Saturation | Hue / Saturation |
| décalage (position, temps) | offset |
| Réinitialiser | Reset |
| Étirer, Répéter, Miroir (bords) | Stretch, Repeat, Mirror |
| luminosité, luminance | brightness, luminance |
| halo | glow (nœud : Bloom) |
| Flux optique | Optical Flow |
| Tuiles | Tile |
| Sélecteur de textures | Texture Switch |
| Cache temporel | Time Cache |
| Sous-titres, paroles | Subtitles, lyrics |
| Particules | Particles |
| shader, datamosh | shader, datamosh |

## 3D, nuages de points et projection

| Français | Anglais |
|---|---|
| Cadrage | Framing |
| Point de vue | Viewpoint |
| Caméra 3D | 3D Camera |
| cible | target |
| orbite, mode vol, panoramique | orbit, fly mode, pan |
| roulis, azimut, élévation | roll, azimuth, elevation |
| champ de vision | field of view |
| guizmo | gizmo |
| image clé | keyframe |
| Clés d'animation | Keyframes |
| trajectoire | path |
| maillage | mesh |
| sommet | vertex |
| fil de fer | wireframe |
| brouillard | fog |
| Matériau | Material |
| rugosité, métal | roughness, metalness |
| Lumière | Light |
| ombre portée | cast shadow |
| environnement, ciel | environment, sky |
| occlusion ambiante | ambient occlusion |
| profondeur | depth |
| Transformation 3D | 3D Transform |
| Sphère, Plan, Tore, Cylindre | Sphere, Plane, Torus, Cylinder |
| Instances | Instances |
| nuage de points | point cloud |
| splats, Gaussian splats | splats, Gaussian splats |
| Décimer des points | Decimate Points |
| Recadrer des points | Crop Points |
| Dispersion de points | Scatter Points |
| Bruit de points, Coloration de points | Point Noise, Point Color |
| Balayage lidar | Lidar Sweep |
| Mesh vers points | Mesh to Points |
| Coin 4 points | Corner Pin |
| mapping (projection) | projection mapping |
| Mapping de pixels | Pixel Map |
| dôme | dome |

## Canaux, temps et logique

| Français | Anglais |
|---|---|
| Constante | Constant |
| Maths, Mathématiques | Math |
| Lissage | Smoothing |
| Déclencheur, impulsion | Trigger, pulse |
| front (montant) | (rising) edge |
| attaque, relâche | attack, release |
| Enveloppe | Envelope |
| Horloge | Clock |
| Minuteur | Timer |
| Compteur | Counter |
| Logique | Logic |
| Tempo | Tempo |
| temps (musical) | musical time |
| mesure | bar |
| battement | beat |
| noire (unité de position) | quarter note |
| Retard | Delay |
| Inertie | Lag |
| Maintien | Hold |
| Ressort | Spring |
| Bornes, Borner | Limit, Clamp |
| Aiguillage | Switch |
| Fusion de canaux | Merge Channels |
| Éventail | Fan |
| Sélection de canaux, Renommage de canaux | Select Channels, Rename Channels |
| Traîne de canaux | Channel Trail |
| Motif | Pattern |
| Onde | Wave |
| Vitesse | Speed |
| graine (aléatoire) | seed |
| plage (de valeurs) | range |
| signature (musicale) | time signature |
| boucle | loop |
| Lecture, pause, arrêt | Play, pause, stop |

## Audio, musique et entrées-sorties

| Français | Anglais |
|---|---|
| Lecteur audio | Audio Player |
| Analyse audio | Audio Analysis |
| basses, médiums, aigus | bass, mids, treble |
| Muet | Muted |
| sortie système | system output |
| niveau | level |
| attaques (détectées dans le son) | onsets |
| périphérique | device |
| piste | track |
| preset | preset |
| cue, liste de cues | cue, cue list |
| fondu | fade |
| rappeler (un preset) | recall |
| capturer | capture |
| Contrôle Ableton | Ableton Control |
| Entrée MIDI, Sortie MIDI | MIDI In, MIDI Out |
| Entrée OSC, Sortie OSC | OSC In, OSC Out |
| Sortie DMX | DMX Out |
| Manette de jeu | Gamepad |
| Clavier, Souris | Keyboard, Mouse |
| Suivi des mains | Hand Tracking |
| geste, pincement, poing, balayage, tape | gesture, pinch, fist, swipe, tap |
| capteur | sensor |
| Suivi de blobs | Blob Tracking |
| association (canal vers MIDI) | mapping |
| Webcam virtuelle | Virtual Webcam |
