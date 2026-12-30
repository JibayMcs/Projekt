# Export vidéo : enregistrement en direct et export hors ligne

Projekt écrit des vidéos de deux façons :

| | Enregistrement en direct | Export hors ligne |
|---|---|---|
| Où | nœud **Sortie fichier vidéo** (`output.file`) | `projekt --export …` ou menu **Fichier > Exporter la vidéo…** |
| Horloge | l'horloge murale, pendant le jeu | l'horloge du projet, image par image |
| Vitesse | temps réel (des images peuvent être perdues) | aussi vite que la machine le permet, sans perte |
| Son | sortie système (ce que joue la machine) | le premier `audio.player` du projet, rendu hors ligne |
| Résultat | ce qui s'est passé, imprévus compris | déterministe : deux exports donnent les mêmes images |

Le code est dans `crates/projekt-video/src/export.rs` (codecs, séquence PNG, fil d'encodage),
`crates/projekt-video/src/encoder.rs` (ffmpeg), `crates/projekt-engine/src/operators/output_file.rs`
(le nœud) et `crates/projekt-app/src/export.rs` (l'export hors ligne et sa ligne de commande).

## Codecs disponibles selon la machine

Chaque codec a une liste d'encodeurs ffmpeg essayés dans l'ordre : le premier qui s'ouvre gagne.
Les encodeurs matériels passent d'abord, puis les encodeurs logiciels libres.

| Codec (paramètre `codec`, option `--codec`) | Conteneur | Encodeurs essayés |
|---|---|---|
| Automatique (`auto`) | `.mp4` | H.264 matériel, `libx264`, `libopenh264`, HEVC matériel, `libsvtav1`, `mpeg4` |
| H.264 (`h264`) | `.mp4` | `h264_nvenc`, `h264_qsv`, `h264_amf`, `h264_vaapi`, `libx264`, `libopenh264` |
| HEVC (`hevc`) | `.mp4` | `hevc_nvenc`, `hevc_qsv`, `hevc_amf`, `hevc_vaapi`, `libx265`, `libkvazaar` |
| AV1 (`av1`) | `.mp4` | `av1_nvenc`, `av1_qsv`, `av1_amf`, `av1_vaapi`, `libsvtav1`, `libaom-av1`, `librav1e` |
| VP9 (`vp9`) | `.webm` | `vp9_qsv`, `vp9_vaapi`, `libvpx-vp9` |
| ProRes 422 (`prores`), pour le montage | `.mov` | `prores_ks`, `prores` |
| Séquence PNG (`png`) | dossier | aucun ffmpeg : `frame_000000.png`… et `audio.wav` |

- **NVENC** : cartes NVIDIA (Linux et Windows). **QSV** : Intel. **AMF** : AMD sous Windows.
  **VAAPI** : Intel et AMD sous Linux (les images sont envoyées sur le GPU par
  `av_hwframe_transfer_data`). Un encodeur matériel absent ou refusé par le pilote est simplement
  sauté.
- **Build Windows** : ffmpeg LGPL partagé de BtbN, donc **sans `libx264` ni `libx265`**. Le
  repli logiciel en H.264 est `libopenh264` (Cisco, BSD) ; en AV1 `libsvtav1`, `libaom-av1` ou
  `librav1e` ; en VP9 `libvpx-vp9` ; ProRes et MPEG-4 sont natifs. Le build Linux LGPL de BtbN a
  la même liste (plus VAAPI) ; un ffmpeg de distribution a souvent `libx264` et `libx265` en plus.
- Le son est en AAC (`.mp4`, `.mov`, `.mkv`) ou en Opus (`.webm`), stéréo 48 kHz, 192 kbit/s.
- L'image est convertie de RGBA en YUV BT.709 plage limitée (NV12 pour le matériel, 4:2:0
  pour le logiciel, 4:2:2 10 bits pour ProRes). Largeur et hauteur sont rendues paires.
- Débit vidéo : le paramètre `bitrate` (Mbit/s), ou par défaut environ 0,08 bit par pixel
  (12 Mbit/s en 1080p60, 50 Mbit/s en 4K60).

Pour savoir ce qui s'ouvre sur une machine :

```sh
projekt --codecs
# auto : h264_nvenc, libx264, hevc_nvenc, libsvtav1, mpeg4
# h264 : h264_nvenc, libx264
# ...
```

(sortie relevée sur un portable RTX 4070 sous Linux avec le ffmpeg du système.)

## Enregistrement en direct : `output.file`

Branchez une texture sur l'entrée du nœud, puis cliquez sur **⏺ Enregistrer** dans le panneau
(ou cochez le paramètre `recording`, qui peut aussi être lié à un canal : un bouton MIDI, une note
Ableton…). Un nouveau clic ferme le fichier.

- **Fichier** : `<dossier>/<nom>-AAAAMMJJ-HHMMSSZ.<ext>`, l'heure en UTC (marquée `Z`). Le
  dossier (`folder`, `recordings` par défaut) est relatif au fichier du projet. Le nom est réservé
  à l'ouverture : deux nœuds lancés dans la même seconde écrivent `…Z.mp4` et `…Z-2.mp4`.
- **Arrêt** : le panneau affiche « Finalisation », sans bloquer le rendu, puis « Enregistré » une
  fois le fichier fermé, ou l'erreur. À la fermeture de l'application, les enregistrements en cours
  sont fermés et attendus (10 s au plus, `finish_live`).
- **Taille** : celle de l'entrée, ou `width` x `height`. **Cadence** : `fps` (60 par défaut).
- **Son** (`audio`) : *Aucun*, ou *Sortie système* : le son joué par la machine (moniteur de la
  sortie par défaut sous Linux via PulseAudio / PipeWire, boucle WASAPI sous Windows). Le son d'un
  `audio.player` joué sur la sortie par défaut y est donc mixé avec le reste. La capture est mono,
  recopiée sur les deux canaux et rééchantillonnée à 48 kHz.
- **Images perdues** : le panneau affiche `● Enregistrement fichier | encodeur | taille | durée |
  N images | M perdues`. Une image est perdue quand le rendu a sauté une période de `fps`, quand
  les quatre tampons de lecture GPU sont encore en vol, ou quand l'encodeur a plus de six images de
  retard. Les horodatages suivent l'horloge murale : la durée du fichier est la durée réelle.
- Le fil de rendu n'attend jamais : la texture est copiée dans un anneau de tampons lu une ou deux
  images plus tard, puis l'encodage se fait sur un fil dédié (`projekt-recorder`).
- Les `.mp4`, `.mov` et `.m4v` enregistrés en direct sont **fragmentés** : si Projekt s'arrête sans
  fermer le fichier, ce qui a été écrit reste lisible. Les autres conteneurs (dont `.webm`) ne
  bénéficient pas de cette garantie : un enregistrement coupé en `.webm` peut ne pas se lire.
- Le nœud est évalué à chaque image, affiché ou non (comme les sorties NDI et Spout).

## Export hors ligne

```sh
projekt --export <projet> <sortie> --duration <s> --fps <n> --size <LxH> \
        [--start <s>] [--position <temps>] [--bpm <tempo>] [--link-slot <slot>=<stem|JSON>]... \
        [--warmup <s>] [--codec <codec>] [--bitrate <Mbit/s>]

projekt --export tests/fixtures/scene-3d-audio.projekt clip.mp4 --duration 30 --fps 60 --size 3840x2160
```

La même chose depuis l'interface : **Fichier > Exporter la vidéo…** (fichier de sortie, durée,
cadence, taille, début ou position, codec, débit), avec une barre de progression et un bouton
**Annuler**. L'export tourne dans un fil à part, avec son propre moteur sans fenêtre : le rendu en
direct continue pendant ce temps. Le projet exporté est celui qui est en mémoire (pas besoin
d'enregistrer avant), les chemins relatifs partent du dossier du projet.

- Le codec par défaut vient de l'extension : `.webm` VP9, `.mov` ProRes, `.png` ou sans extension
  séquence PNG, sinon automatique.
- **Image par image** : l'image `k` est calculée à l'instant `début + k / fps` du projet, quel que
  soit le temps que prend son rendu. Le moteur est en mode hors ligne (`Engine::set_offline`) :
  les `audio.player` avancent avec l'horloge du projet (`Context::now`) et ne jouent aucun son.
- **Lecteurs audio** : tous les `audio.player` qui ont un fichier tournent dès la première image,
  même ceux qu'une entrée inactive d'un sélecteur ne lit que plus tard. Chacun démarre à son
  paramètre `start` plus `--start` fois sa vitesse (ou à la position donnée par `--position`,
  convertie avec son `tempo` et son `offset`), modulo la durée s'il boucle.
- **Son** : le premier `audio.player` du projet qui a un fichier. Ses canaux d'analyse (graves, médiums, aigus, niveau, attaques, temps,
  mesures) sont calculés hors ligne pour l'instant exact de chaque image, et le son du même
  intervalle (vitesse, volume, boucle, muet) est rendu depuis le fichier et muxé dans la vidéo.
- **Calage sur des temps** : `--position <temps>` simule un transport Ableton qui joue à partir de
  cette position (en noires), daté sur l'horloge du projet : les nœuds `ableton.*` (transport,
  phases, pulsations) suivent l'export image par image. C'est le transport simulé de
  `--snapshot-position`, mais en lecture. Sans `--start`, le temps du projet de la première image
  est `position × 60 / tempo` (voir la simulation ci-dessous).
- **Chargement** : avant la première image, l'export attend la première image des vidéos et le
  décodage du fichier audio (30 s au plus) ; une vidéo en mode calé est attendue à chaque image
  (5 s au plus).
- **4K 60** : la lecture GPU se fait avec une image de recouvrement (la copie de l'image `k` est
  en vol pendant la conversion de l'image `k - 1`) et l'encodage sur le fil d'encodage. Sur un
  RTX 4070 portable, `scene-3d-audio` s'exporte en 4K 60 à environ 20 images par seconde
  (3 s de vidéo en 9 s) avec `h264_nvenc` ; la conversion RGBA vers YUV (swscale, un seul fil) est
  le poste le plus lourd.
- **Déterminisme** : deux exports du même projet donnent les mêmes images (testé par une empreinte
  de chaque image rendue ; avec NVENC, même les fichiers décodés sont identiques).
- **Fichiers existants** : l'export s'écrit dans un fichier ou dossier temporaire voisin
  (`<nom>.partial-…`), mis en place seulement une fois complet. Un export annulé ou en échec ne
  supprime que ce temporaire. Si la mise en place échoue, le résultat y reste et le message donne
  son chemin. La fenêtre demande confirmation avant de remplacer une vidéo ; `--export` remplace
  sans demander.
- **Séquence PNG dans un dossier qui en contient déjà une** : depuis la fenêtre, la nouvelle va
  dans `<dossier>-2` (puis `-3`…), annoncé avant l'export. Avec `--export`, elle va dans le dossier
  demandé et y remplace les images de même nom ; les images restantes d'une ancienne séquence plus
  longue ne sont pas supprimées, et un avertissement donne leur nombre.

## Simulation : tempo, slots Projekt Link, warmup

Les mêmes options existent pour `--export`, `--snapshot` et l'outil MCP `snapshot_at`
(`crates/projekt-app/src/simulation.rs`). Absentes, le rendu ne change pas, aux deux exceptions
du tempo de la scène et du warmup par défaut d'une capture.

```sh
projekt --snapshot clip.projekt image.png --snapshot-position 244.5 --bpm 183 \
        --link-slot 5=stems/LOWs.wav --link-slot '1={"bass_attack":1}' --warmup 8

projekt --export clip.projekt clip.mp4 --duration 30 --fps 30 --size 1920x1080 --position 232 \
        --link-slot 5=stems/LOWs.wav --warmup 8
```

### Tempo (`--bpm`)

Dans l'ordre : l'option (1 à 999), sinon le tempo écrit dans la scène, sinon (`snapshot_at`
seulement) le tempo reçu de Live, sinon 120. Le « tempo de la scène » est celui du premier
`audio.player` avec un fichier ; sinon la valeur commune aux nœuds qui en ont une (clés
d'animation, horloge, motif, retard, battement, sous-titres). Une valeur de 120, le défaut, est
ignorée ; si les nœuds ne sont pas d'accord, la scène n'a pas de tempo. Une capture avec
`--warmup 0` ignore le tempo de la scène et celui de Live : l'option, sinon 120.

### Slots Projekt Link (`--link-slot <slot>=<source>`)

Option répétable, une par slot (1 à 16). Les nœuds `audio.analysis` en source Ableton,
`ableton.level` et `ableton.macros` lisent le slot simulé comme un plugin Projekt Link FX.

- **Un stem** (wav, mp3, flac, ogg) qui commence au début du morceau (position 0) : il est analysé
  hors ligne comme par le plugin (même code `projekt-dsp` sur la moyenne mono, RMS et crête de la
  stéréo, 60 messages par seconde, attaques qui décroissent entre deux messages). Silence avant le
  début et après la fin.
- **Des valeurs**, en JSON sur la ligne de commande (la source commence par `{`) ou dans un fichier
  `.json` : `{"level": 0.5, "bass": [[0, 0], [10, 1]]}`. Un nombre est une constante, une liste
  donne des clés `[secondes du morceau, valeur]` interpolées. Canaux : `bass`, `mids`, `treble`,
  `level`, `bass_attack`, `mids_attack`, `treble_attack`, `rms` (par défaut `level`), `peak` (par
  défaut `rms`), `macro1` à `macro8`, de 0 à 1.

Un chemin relatif est cherché dans le dossier du projet, puis dans le dossier courant. Les notes
MIDI (`ableton.notes`) ne sont pas simulées.

### Warmup (`--warmup <s>`)

Les particules, la rétroaction, le datamosh, les lissages, ressorts, enveloppes, déclencheurs,
compteurs et fondus dépendent des images précédentes. Le warmup évalue toutes les images des
`<s>` secondes (600 au plus) qui précèdent l'instant demandé, à pas fixe, avec le transport, les
slots et les lecteurs audio qui avancent.

- **Capture** (`--snapshot`, `snapshot_at`) : pas de 1/30 s. Par défaut 4 s si la scène contient
  un de ces nœuds, sinon 0. Le transport simulé reste « arrêté » (canal `playing` à 0), seule sa
  position avance.
  **Changement de 0.9.0** : une capture d'une scène à état (retour, particules, lissage...) sans
  `--warmup` est préchauffée sur 4 s, ce qui change son rendu et son coût (environ 120 évaluations de
  plus). `--warmup 0` (ou `warmup: 0` côté MCP) redonne l'ancien rendu : 30 évaluations jusqu'à
  l'instant, sans rejeu (transport fixe, lecteurs audio non placés).
- **Export** : pas de `1 / fps`, images non écrites. Par défaut 0.
- **Coût** : une évaluation de la scène par image simulée (`30 × s` pour une capture, `fps × s`
  pour un export), à la résolution du projet (ou de `--size`). Sur la scène d'un clip en 1080p
  (RTX 4070 portable, build release) : environ 5 ms par image, soit 0,6 s de plus pour 4 s de
  warmup. Les vidéos en mode calé sont attendues à chaque image et peuvent coûter bien plus.
- Le warmup ne remonte que de la durée demandée : un compteur ou une longue traînée qui dépend de
  tout le morceau demande un warmup aussi long.
- Les sources en temps réel ne sont pas rejouées : vidéo en mode libre, caméras, et la source
  Fichier d'`audio.analysis`, qui suit l'horloge murale (utilisez un `audio.player` ou un slot
  simulé).

## Limites

- **Ce qui dépend du monde extérieur n'est pas déterministe** : caméras, entrées NDI / Spout,
  entrées audio (`audio.analysis`), MIDI, OSC, souris et clavier ; une vidéo en mode libre suit
  l'horloge murale de son décodeur. Pour un export reproductible, utilisez des vidéos en mode calé
  et un `audio.player`.
- L'export n'emporte que le son du premier `audio.player` ; l'enregistrement en direct, que la
  sortie système (en mono). Le son d'un `audio.player` joué sur une autre sortie que celle par
  défaut n'est pas capturé.
- L'heure du nom de fichier est en UTC (pas de base de fuseaux horaires embarquée).
- La taille d'un enregistrement est fixée à son début ; une entrée qui change de taille est mise à
  l'échelle.
- **Capture d'une vraie lecture Ableton** : non faite. L'idée : pendant une lecture dans Live,
  enregistrer les messages datés du Master reçus par Projekt Link (transport, notes, macros,
  niveaux) dans un fichier, puis les rejouer pendant l'export à leur date relative, à la place du
  transport simulé (`LinkState::apply` sur l'horloge hors ligne). Cela demande un format de
  journal des messages et une option `--ableton-log <fichier>` ; le transport simulé de
  `--position` couvre déjà l'export calé sur des temps.

## Tests

- `projekt-video` (`tests/export.rs`, feature `ffmpeg`) : chaque codec qui s'ouvre écrit 30 images
  et une piste audio, relues par ffprobe ; séquence PNG et WAV dans `export.rs`.
- `projekt-engine` (`output_file`) : un enregistrement en direct de 0,5 s écrit des images sans
  bloquer l'évaluation ; rééchantillonnage du son capturé.
- `projekt-app` (`export`) : export de 2 s en 640x360 à 30 i/s de `scene-3d-audio` : 60 images,
  2 s, une piste audio, et deux exports identiques image par image ; annulation ; lecture des
  options ; deux lecteurs audio à la bonne position avec `--position`.
- `projekt-app` (`simulation`, `cli`) : niveau d'un slot simulé par un stem aux bons instants,
  valeurs et clés, tempo de la scène, options de `--snapshot`, warmup.
