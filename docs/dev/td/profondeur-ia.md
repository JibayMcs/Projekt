# Profondeur par IA : essai et mesures

Essai du 30 décembre 2026, fait pour choisir. Modèles, vidéos et code d'essai sont restés hors du
dépôt. Ce qui en est sorti est décrit à la fin (« Calcul hors ligne : mise en œuvre et essai réel »,
puis « Nœud en direct »).

## Recommandation

| Choix | Valeur |
|---|---|
| Modèle | Depth Anything V2 Small, ONNX fp16 (50 Mo, Apache-2.0) |
| Exécution | ONNX Runtime par `ort` en chargement dynamique, greffon WebGPU |
| Résolution | 672x378 (petit côté 378, image 16:9) |
| Direct | **oui à 15 profondeurs par seconde, non à 30** |

- Le direct tient à 15 par seconde quand le GPU est à sa fréquence normale. Quand le portable garde
  le GPU vers 800 MHz (vu pendant une bonne partie de l'essai), il tombe vers 10. Le rendu doit donc
  tourner à sa propre cadence et reprendre la dernière profondeur prête, sans jamais l'attendre.
- 60 par seconde n'est pas tenable à cette résolution avec cette exécution.
- Hors ligne (export), chaque image peut avoir sa profondeur : le temps ne compte plus.
- CUDA est environ 3 fois plus rapide et tiendrait 30 par seconde, mais il ajoute environ 1,8 Go,
  sous licence propriétaire, pour les seules cartes NVIDIA. Ce n'est pas un choix par défaut.
- **À lever avant de livrer sous Windows** : le greffon WebGPU n'a pas été vu en train de calculer
  sous Windows (voir plus bas).

## Licences

Vérifiées sur les dépôts officiels (fichier LICENSE de GitHub, fiche Hugging Face).

| Élément | Licence | Source |
|---|---|---|
| Depth Anything V2 Small, poids et code | Apache-2.0 | `depth-anything/Depth-Anything-V2-Small`, `DepthAnything/Depth-Anything-V2` |
| Son export ONNX | Apache-2.0 | `onnx-community/depth-anything-v2-small`, révision `4472b736` |
| Video Depth Anything Small, poids et code | Apache-2.0 | `depth-anything/Video-Depth-Anything-Small`, `DepthAnything/Video-Depth-Anything` |
| Depth Anything 3 Small, poids et code | Apache-2.0 | `depth-anything/DA3-SMALL`, `ByteDance-Seed/Depth-Anything-3` |
| Son export ONNX | Apache-2.0 | `onnx-community/depth-anything-v3-small` |
| ONNX Runtime et greffon WebGPU | MIT, avec `ThirdPartyNotices.txt` à livrer | `microsoft/onnxruntime` |
| `ort`, tract | MIT ou Apache-2.0 | crates.io |
| cuBLAS, cuDNN, cuRAND, CUDA runtime | propriétaire NVIDIA, redistribution sous conditions | licences des paquets PyPI NVIDIA |

**Exclus** : les versions Base et Large de Depth Anything V2 et de Video Depth Anything, déclarées
`cc-by-nc-4.0` sur leurs fiches.

Limite : les fiches `onnx-community` ne publient pas le script exact de l'export. La fiche de V2 cite
le modèle d'origine et conseille Optimum (Apache-2.0) ; celle de DA3 ne contient que la licence.
Video Depth Anything n'a pas d'export officiel : il a été exporté pour l'essai avec `torch.onnx`,
en mode image par image (l'historique du modèle devient une entrée et une sortie). Écart maximal
avec PyTorch : 0,0001 pour une étendue de 2,7.

## Conditions de mesure

- RTX 4070 Laptop 8 Go (pilote 620.73.04), i9-13900HX, Linux, tout en `--release`.
- `ort` 2.0.0-rc.15, ONNX Runtime 1.32.0, greffon WebGPU 0.6.0, CUDA 13 avec cuDNN 9.29,
  tract 0.22.5.
- Vidéos d'exemple du dépôt Video Depth Anything : `Tokyo-Walk` (195 images) et
  `davis_rollercoaster` (70 images). Aucune image de l'utilisateur, aucun envoi en ligne.
- Le temps va de l'image normalisée en mémoire centrale à la profondeur revenue en mémoire centrale.
  La normalisation prend en plus 0,1 à 1 ms. Redimensionnement et lecture GPU de Projekt non compris.
- **La machine n'était pas dédiée** : d'autres agents compilaient et testaient. Les essais croisant un
  autre calcul GPU ont été rejetés, sauf pour les lignes marquées d'une étoile.

La fréquence du GPU change tout. Elle est restée longtemps vers 800 MHz, puis est montée à
2325 MHz sous charge soutenue. La cause n'a pas été établie ; la machine était sur secteur et le GPU
entre 55 et 63 °C à ce moment. Sous longue charge, il a aussi atteint 87 °C et baissé un instant à
2070 MHz pour cause thermique. Les deux régimes sont donc donnés.

## Temps par image

Médiane, avec le 95e centile entre parenthèses, en millisecondes.

GPU à fréquence haute :

| Modèle et exécution | 448x252 | 672x378 | 924x518 |
|---|---|---|---|
| V2 Small fp16, CUDA | 4,4 (4,8) * | 9,9 (11,0) | 35,1 (36,0) |
| V2 Small fp32, CUDA | 6,5 (7,0) * | 19,2 (20,8) | 59,7 (61,2) |
| **V2 Small fp16, WebGPU** | 11,3 (12,1) * | **28,6 (33,7)** | 70,1 (76,6) * |
| Video Depth Anything Small fp16, CUDA | 9,1 (10,6) | 22,9 (24,7) | 65,5 (66,3) |
| DA3 Small fp32, CUDA | 8,4 (9,4) | 28,8 (30,9) | 66,5 (67,2) |

\* Première série, faite avant de relever la fréquence et la présence d'autres calculs GPU.
En 924x518, Video Depth Anything et DA3 ont tourné à 2100 et 1815 MHz de médiane, les autres lignes
sans étoile à 2325 MHz.

GPU à fréquence basse (780 à 1300 MHz, la fréquence montant pendant les essais longs) :

| Modèle et exécution | 448x252 | 672x378 | 924x518 |
|---|---|---|---|
| V2 Small fp16, CUDA | 15,1 (16,7) | 30,1 (35,4) | 66,5 (86,0) |
| **V2 Small fp16, WebGPU** | 45,1 (51,3) | **94,4 (104,5)** | 164,4 (239,4) |
| Video Depth Anything Small fp16, CUDA | 25,3 (28,9) | 46,4 (58,7) | 78,6 (118,7) |
| DA3 Small fp32, CUDA | 26,1 (29,5) | 50,1 (61,8) | 86,7 (124,1) |

En image carrée (première série, V2 Small fp16), 252, 378 et 518 px : 3,2, 5,6 et 12,2 ms avec CUDA ;
7,7, 14,2 et 28,7 ms avec WebGPU. Écraser l'image en carré coûte moitié moins, mais déforme ce que
voit le modèle ; l'effet sur la qualité n'a pas été mesuré.

Sur CPU, V2 Small fp32, machine chargée :

| Exécution | 448x252 | 672x378 | 924x518 |
|---|---|---|---|
| ONNX Runtime, 8 fils | 124 à 219 | 389 | 873 |
| ONNX Runtime int8, 8 fils | 282 | 420 | 851 |
| ONNX Runtime, 1 fil | 404 | non mesuré | non mesuré |
| tract 0.22.5, 1 fil | 4 552 | 17 638 | non relevé |
| tract 0.22.5, 8 fils (`multithread-mm`) | 3 067 | non mesuré | non mesuré |

- **tract est écarté** : 11 fois plus lent qu'ONNX Runtime à un fil. Il refuse en plus le modèle tel
  quel (`Resize` cubique) ; il a fallu figer la taille au préalable. Ses résultats sont justes
  (écart de 0,005 %). Il reste adapté au suivi des mains.
- L'int8 n'apporte rien de net sur ce CPU.

## Accélérateur réellement utilisé

Le repli silencieux est réel. Sans les bibliothèques CUDA dans le chemin, une session demandée en CUDA
s'ouvre sans erreur et calcule sur le CPU : 124 ms, 519 nœuds sur `CPUExecutionProvider`, aucun
processus vu par `nvidia-smi`. Trois garde-fous vérifiés :

1. `error_on_failure()` sur CUDA : l'ouverture échoue en nommant `libcublasLt.so.13`.
2. `with_disable_cpu_fallback()` : l'ouverture échoue si un nœud irait sur le CPU. Elle réussit avec
   CUDA et WebGPU **si la taille d'entrée est figée** (`with_dimension_override` sur `batch_size`,
   `height`, `width`).
3. Le profil d'ONNX Runtime, à taille figée : 488 nœuds par image sur CUDA, 711 sur WebGPU, zéro sur
   le CPU. Sans taille figée, 56 à 64 petits nœuds de calcul de formes restent sur le CPU.

À reprendre dans le futur nœud : taille figée, repli interdit, et accélérateur affiché dans l'interface.

Les sorties concordent : écart moyen avec CUDA fp32 de 0,02 % de l'étendue en CUDA fp16, et de
0,13 % en WebGPU fp16 (672x378).

## Mémoire GPU et place laissée à Projekt

Mémoire du processus, lue par `nvidia-smi`, en Mio :

| Modèle et exécution | 448x252 | 672x378 | 924x518 |
|---|---|---|---|
| V2 Small fp16, CUDA | 286 | 414 | 670 |
| **V2 Small fp16, WebGPU** | 236 | **369** | 826 |
| V2 Small fp32, CUDA | 408 | 664 | 1176 |
| Video Depth Anything Small fp16, CUDA | 1184 | 2208 | 3240 |
| DA3 Small fp32, CUDA | 410 | 666 | 1178 |

Avec le bureau, Projekt et l'inférence WebGPU ensemble, le total a culminé à 2015 Mio sur 8188 : il
reste environ 6 Go. La mémoire n'est pas le facteur limitant.

Cohabitation, avec `projekt --bench synthetic --frames 600` (102 nœuds, 1920x1080, sans limite de
cadence) et V2 Small fp16 en 672x378, GPU à 2325 MHz, deux passages :

| Charge | Image complète de Projekt, moyenne | 95e centile | Inférence, médiane (95e centile) |
|---|---|---|---|
| Projekt seul | 2,6 et 3,2 ms | 3,3 et 4,7 ms | |
| CUDA demandé à 30/s | 3,3 et 6,3 ms | 6,3 et 9,2 ms | 12,9 (17,3) et 12,8 (15,7) ms |
| WebGPU demandé à 30/s | 5,2 et 6,8 ms | 7,8 et 9,9 ms | 37,2 (46,9) et 39,2 (48,0) ms |
| **WebGPU demandé à 15/s** | 3,8 et 5,1 ms | 5,7 et 8,9 ms | 37,3 (53,8) et 38,4 (54,3) ms |

- WebGPU à 30/s ne tient pas : il faut 33 ms, il en prend 37 à 39.
- À 15/s il reste sous les 66 ms, sauf un pic isolé à 108 ms.
- Le rendu perd 1 à 2 ms en moyenne, avec des pics jusqu'à 21 ms : une image de 60 i/s peut sauter.
- Cette scène est légère pour le GPU. Un vrai clip chargé laissera moins de place ; il n'a pas été mesuré.

## Stabilité dans le temps

Scintillement : chaque profondeur est recalée sur la suivante par flux optique (DIS d'OpenCV, pixels
cohérents dans les deux sens), puis on prend l'écart moyen, en pourcentage de l'étendue de la
profondeur sur la vidéo. Plus bas est mieux.

| Modèle | Tokyo 448x252 | Tokyo 672x378 | Tokyo 924x518 | Montagnes russes 672x378 |
|---|---|---|---|---|
| V2 Small | 0,77 % | 0,54 % | 0,52 % | 1,83 % |
| Video Depth Anything Small | 0,46 % | 0,37 % | 0,35 % | 1,54 % |
| DA3 Small | 1,82 % | 1,80 % | 1,84 % | 4,99 % |

- Video Depth Anything est le plus stable (environ 30 % de moins que V2 en 672x378), pour 2,3 fois le
  temps et 5 fois la mémoire avec CUDA. Il n'a pas été essayé avec WebGPU. C'est la piste pour un
  futur mode hors ligne, pas pour le direct.
- DA3 Small, conçu pour plusieurs vues et utilisé ici image par image, est le moins stable.
- Lisser V2 (moitié image courante, moitié passé) ramène Tokyo de 0,54 à 0,36 %, au niveau de Video
  Depth Anything. Mais sur les montagnes russes il aggrave un peu (1,83 à 1,93 %) : il laisse des
  traînées quand l'image bouge vite. À proposer en réglage, pas à imposer.
- Scène fixe avec bruit de capteur ajouté : 0,27 % d'écart entre images pour V2, 0,10 % pour Video
  Depth Anything.

Pourquoi 378 : par rapport à V2 en 924x518, l'écart moyen est de 0,82 % en 672x378 et de 2,67 % en
448x252, où les contours et les petits objets se perdent à l'œil. Il s'agit d'un accord avec la plus
haute résolution, pas d'une justesse contre une profondeur réelle.

## Windows gnu

`scripts/build-windows.sh` vise `x86_64-pc-windows-gnu`.

| Point | Résultat |
|---|---|
| Binaires fournis par `ort` | MSVC seulement. Pour gnu, la compilation s'arrête : `no prebuilt binaries available for target x86_64-pc-windows-gnu` |
| `ort` avec `load-dynamic` | compile et se lie avec les options du script ; l'exe n'importe que des DLL système |
| Exe gnu avec l'`onnxruntime.dll` officielle (MSVC), sur CPU | calcule sous Wine 9, écart de 0,006 % avec Linux |
| Greffon WebGPU sous Wine | carte détectée, puis rien au bout de 45 s : **non concluant** |
| Vrai Windows | **non essayé**, aucun poste disponible |

La compatibilité gnu est donc établie pour le chargement et le calcul CPU, pas pour le GPU.
Les DLL de Microsoft demandent le runtime Visual C++ (`MSVCP140.dll`, `VCRUNTIME140.dll` et, pour le
greffon, `MSVCP140_ATOMIC_WAIT.dll`) : Wine fournit les siennes, un Windows neuf peut ne pas les avoir.
Le README du paquet Windows le dit, et Projekt nomme les DLL manquantes.

DirectML n'a pas été mesuré. Son dernier paquet NuGet pour ONNX Runtime est en 1.24.4, quand le
paquet principal est en 1.32.0.

## Taille ajoutée au paquet

Fichiers décompressés, en Mo :

| Élément | Windows | Linux |
|---|---|---|
| Code `ort` dans l'exécutable | 0,3 | non mesuré |
| ONNX Runtime | 20,6 | 34,8 |
| Greffon WebGPU | 14,0 | 17,4 |
| `dxcompiler.dll`, livré avec le greffon | 18,0 | |
| Modèle fp16 | 49,6 | 49,6 |
| **Total** | **environ 103** | **environ 102** |

Pour comparer, CUDA sous Linux : 289 Mo de fournisseur ONNX Runtime et 1 543 Mo de bibliothèques
NVIDIA, sans compter le modèle. Le modèle et les bibliothèques gagneraient à être téléchargés à la
demande plutôt que mis dans chaque paquet.

## Pour le futur nœud

- **Version d'`ort`** : la rc.15 demande Rust 1.92, le projet déclare 1.88. La rc.13 demande 1.88 et
  passe les mêmes essais (CUDA et WebGPU en mode strict, CPU sous Wine). Prendre `=2.0.0-rc.13`, ou
  relever la version de Rust. L'API change entre ces versions : épingler.
- La sortie de V2 est relative, sans unité, et **grande quand c'est proche**. `texture.depth_camera`
  fait l'inverse (0 à `near`) : il faut l'inverser, et ne pas promettre des mètres.
- Inférence sur son propre fil, comme `DepthStream` ; en export, attendre la profondeur de chaque image.
- La première inférence prend 0,1 à 0,5 s : la faire au chargement, pas en plein direct.
- La documentation d'`ort` qualifie WebGPU d'expérimental. Prévoir un message clair quand il manque.

## Commandes

Bancs jetables, non versionnés : `depth-ort` (Rust, `ort`) et `depth-tract` (Rust, tract), compilés par
`cargo build --release`. `S` vaut `448x252`, `672x378` ou `924x518`.

```sh
# Vidéo d'essai, à la taille du modèle
ffmpeg -i Tokyo-Walk_rgb.mp4 -vf scale=672:378:flags=bicubic -pix_fmt rgb24 -f rawvideo tokyo_672x378.rgb

# CUDA (LD_LIBRARY_PATH vers cuBLAS, cuDNN, cuRAND), puis WebGPU, à GPU chaud
depth-ort --ort libonnxruntime.so --ep cuda --fixed --model v2s_model_fp16.onnx \
  --size $S --video tokyo_$S.rgb --frames 100 --warmup 5 --warmsecs 12
depth-ort --ort libonnxruntime.so --ep webgpu --plugin libonnxruntime_providers_webgpu.so --fixed \
  --model v2s_model_fp16.onnx --size $S --video tokyo_$S.rgb --frames 100 --warmup 5 --warmsecs 12

# Première série : --frames 195 (CUDA) ou 100 (WebGPU), sans --fixed ni --warmsecs
# Fréquence basse : mêmes commandes sans --warmsecs ni --warmup

# Preuve de l'accélérateur
depth-ort ... --fixed --strict --profile prof

# Video Depth Anything (état gardé sur le GPU) et DA3
depth-ort ... --init vda16_init_$S.onnx --model vda16_step_$S.onnx
depth-ort ... --rank5 --model da3/model.onnx

# CPU
depth-ort --ort libonnxruntime.so --ep cpu --threads 8 --model v2s_model.onnx --size $S --video tokyo_$S.rgb --frames 15 --warmup 3
depth-tract fixed_$S.onnx $S tokyo_$S.rgb 4

# Cohabitation : l'inférence cadencée tourne pendant le banc de Projekt
depth-ort ... --fixed --fps 15 --frames 250 & projekt --bench synthetic --frames 600 --json rapport.json

# Fréquence et mémoire
nvidia-smi --query-gpu=clocks.sm,utilization.gpu,memory.used --format=csv,noheader,nounits -lms 250

# Windows gnu, sous Wine
cargo build --release --target x86_64-pc-windows-gnu
wine depth-ort.exe --ort onnxruntime.dll --ep cpu --model v2s_model.onnx --size 448x252 --video tokyo_448x252.rgb --frames 5 --warmup 1
```

## Calcul hors ligne : mise en œuvre et essai réel

Fenêtre « Calculer la profondeur » (bouton sous le fichier d'un nœud Vidéo ou Image) et
`projekt --depth ENTREE --output SORTIE`.

| Rôle | Fichier |
|---|---|
| Modèle sur son fil, normalisation, lissage | `crates/projekt-engine/src/depth_model.rs` |
| Écriture de la vidéo de profondeur | `crates/projekt-video/src/depth.rs` |
| Téléchargement, empreintes, fichiers locaux | `crates/projekt-app/src/depth_files.rs` |
| Calcul complet et ligne de commande | `crates/projekt-app/src/depth.rs` |
| Fenêtre et ajout du lecteur | `crates/projekt-app/src/depth_window.rs` |

### Choix

- **Sens** : le modèle donne de grandes valeurs quand c'est proche. Par défaut le résultat est
  inversé (proche noir, loin blanc), comme `texture.depth_camera` et la sortie `depth` de
  `texture.render3d`. L'option « Proche en blanc » sert à Relief 3D (blanc relevé) et à Lidar.
- **Normalisation** : minimum et maximum de toute la vidéo. Les valeurs brutes passent par un
  fichier d'appoint (12 bits par image, compressé) sans nom sur le disque sous Linux, effacé à la
  fermeture sous Windows : rien ne reste, même si le programme est tué.
- **Format** : ProRes 422 HQ 10 bits en `.mov`, lu sans perte de niveaux par le nœud Vidéo. Pour une
  image : `.exr` (conseillé, le nœud Image réduit les PNG à 8 bits) ou `.png` 16 bits.
- **Durée** : celle du conteneur source, sur laquelle le nœud Vidéo boucle. Si le son est plus long
  que l'image, la dernière image est répétée à la même cadence.
- **Synchronisation** : le lecteur ajouté copie les réglages de la source. Deux vidéos en mode libre
  ont chacune leur horloge et se décalent : les deux passent alors sur l'horloge du projet.
- **`ort` est épinglé en 2.0.0-rc.13** pour Rust 1.88. Après une ouverture ratée, cette version croit
  sa bibliothèque chargée et fait planter le programme, au plus tard à sa fermeture : Projekt ouvre
  et contrôle lui-même la bibliothèque avant de la lui donner.

### Essai réel

Même poste, 30 décembre 2026, `Tokyo-Walk` remis en H.264 1920x1080 à 23,976 images par seconde
(195 images, 8,13 s) avec un son de 8,5 s. D'autres agents compilaient : les temps varient.

| Contrôle | Résultat |
|---|---|
| Sans accord | rien n'est téléchargé, code de sortie 1 |
| Téléchargement réel, 70,3 Mo depuis GitHub, PyPI et Hugging Face | empreintes bonnes, fichiers installés |
| Calcul sur la carte graphique (WebGPU), petit côté 378 | 10,0 à 18,9 s en tout, 30 à 38 ms de modèle par image |
| Calcul sur le processeur (50 images), pendant une compilation | 657 ms par image ; 223 ms sur une machine plus calme |
| Écart processeur et carte graphique | 0,10 % de l'étendue en moyenne |
| Durée et dates des images | 8,500 s des deux côtés, 195 dates identiques à 0,1 ms, puis 9 répétitions de la dernière image |
| Paliers | 816 niveaux distincts par image en médiane (une vidéo 8 bits en a 220 au plus) |
| Stabilité | la moyenne d'une image à l'autre bouge de 1,1 % au plus : pas de pompage |
| Vidéo tournée par son conteneur | profondeur droite, superposable à l'image |
| Destination existante | refusée sans `--replace`, fichier intact |
| Programme tué pendant le calcul | seul un fichier `.partial` vide reste à côté de la destination |
| Fenêtre, sous Xvfb | accord, calcul, résultat et ajout du lecteur vérifiés sur captures |

Compilation `x86_64-pc-windows-gnu` avec la vidéo : réussie, et l'exécutable n'importe toujours que
des DLL système et celles de ffmpeg. **Le calcul n'a pas été essayé sur un vrai Windows** : ni la
carte graphique, ni le message sur le runtime Visual C++.

## Nœud en direct : `texture.depth_estimate`

| Rôle | Fichier |
|---|---|
| Définition (ports, réglages, canaux) | `crates/projekt-graph/src/nodes/texture_depth_estimate.rs` |
| Lecture GPU, normalisation, lissage, dessin | `crates/projekt-engine/src/operators/texture_depth_estimate.rs` |
| Modèle partagé par les nœuds | `crates/projekt-engine/src/depth_model.rs` (`SharedModel`) |
| Fichiers installés donnés au moteur | `crates/projekt-app/src/depth.rs` (`register_provider`) |

- **En direct, le rendu n'attend jamais le modèle** : lecture GPU asynchrone, image abandonnée si le
  modèle est occupé, dernière profondeur gardée. La cadence est plafonnée (15 par seconde par défaut,
  30 au plus). L'interface annonce les mesures ci-dessus (environ 15 par seconde, vers 10 GPU bridé)
  et ne promet pas 60. La mesure du nœud complet avec le vrai modèle, plus bas, donne 11 à 13 par seconde.
- **Hors ligne** (export, snapshot), le nœud soumet ce que l'image a déjà dessiné, relit son entrée
  et attend le modèle : une profondeur par image, sans retard. Une entrée identique à la précédente
  n'est pas recalculée. Le lissage suit le temps du projet : deux exports donnent les mêmes images.
  Les canaux `fps` et `latency` valent alors 0.
- **Un seul modèle par moteur** (l'export a son propre moteur). Sa taille d'entrée est figée : c'est
  celle demandée par le nœud qui l'a ouvert. Les autres nœuds y déforment leur image et le signalent.
- **Modèle absent** : erreur sur le nœud. Ses réglages affichent alors le bouton « Installer le
  modèle... » juste sous cette erreur, avant les réglages, et seulement pour cette erreur (ni pour une
  entrée non reliée, ni pour une carte graphique refusée) ; il ouvre la fenêtre d'accord. Le moteur ne
  télécharge jamais rien ; en direct, il réessaie toutes les 5 s.
- **Convention** : proche noir, loin blanc. Relief 3D et Lidar attendent l'inverse : activer
  « Inversion ».
- La normalisation suit le minimum et le maximum de chaque image, lissés (0,5 s par défaut), au lieu
  de ceux de toute la vidéo comme le calcul hors ligne.

### Cadence du nœud complet, avec le vrai modèle

Mesure du 30 décembre 2026, sur le même poste (portable, GPU RTX 4070), pendant que d'autres
agents compilaient. Vidéo 1920x1080, analyse en 672x378, nœud `texture.depth_estimate` complet.

| Mesure | Résultat |
|---|---|
| Profondeurs par seconde | 11 à 13 |
| Retard de la profondeur sur l'image | 56 à 116 ms |

C'est la mesure que l'interface annonce. Elle est plus basse que les 15 par seconde de l'essai du
modèle seul : le plafond de 15 par défaut reste une limite, pas une cadence tenue.
