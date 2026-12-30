# Performance : le banc de mesure

`projekt --bench` mesure, sans fenêtre, le coût de l'évaluation d'un projet sous la charge de
l'éditeur. C'est la référence pour chiffrer le gain (ou la perte) d'une modification.

## Lancer le banc

Toujours sur un binaire optimisé :

```sh
cargo run --release -p projekt-app -- --bench-scene examples/bench/charge-clip.projekt
cargo run --release -p projekt-app -- --bench examples/bench/charge-clip.projekt --json rapport.json
```

La première commande génère la scène synthétique (non versionnée). Pour la mesurer sans rien
écrire dans le dépôt : `--bench synthetic`, qui la génère dans un dossier temporaire. Un fichier
de projet nommé `synthetic` se désigne par `./synthetic`.

| Option | Défaut | Effet |
|---|---|---|
| `--frames <n>` | 300 | nombre d'images mesurées |
| `--size <LxH>` | celle du projet | force la résolution du projet (les nœuds à taille fixe gardent la leur) |
| `--json <fichier>` | aucun | écrit le rapport JSON |
| `--position <noires>` | 0 | position du transport à la première image mesurée |
| `--bpm <tempo>` | celui de la scène, sinon 120 | tempo du transport simulé |
| `--link-slot <slot>=<stem\|JSON>` | analyse constante à 0,5 | contenu d'un slot Projekt Link, comme pour `--snapshot` |
| `--warmup <s>` | 2 | secondes jouées avant la mesure |
| `--preview-mode <all\|output\|hover\|frozen>` | `all` | mode d'aperçu de l'éditeur dont la charge est mesurée |

### Ce qui est mesuré

- La charge de l'éditeur dans le mode de `--preview-mode`. Par défaut « tous » : chaque image
  évalue tous les nœuds du projet, sorties comprises. Les autres modes reprennent la sélection de
  l'éditeur (`preview_modes::needs`), tous les nœuds à l'écran, sans sélection, survol ni
  épingle : « sortie seule », « au survol » et « figés » évaluent alors les mêmes nœuds.
- Le temps avance de 1/60 s par image, quel que soit le coût réel des images : deux mesures
  évaluent les mêmes instants. Un transport Ableton simulé joue.
- Le travail GPU d'une image est attendu avant la suivante : les images ne s'empilent pas.
- Les médias sont chargés puis `--warmup` secondes sont jouées avant la mesure (shaders compilés,
  fichiers lus, nœuds à état stabilisés).
- Le moteur est en mode hors ligne : aucun son, aucun enregistrement, rien n'est envoyé à Live.
  Les nœuds qui émettent vers l'extérieur (NDI, Spout, v4l2loopback, `output.file`, MIDI, OSC,
  `ableton.control`) ne sont pas évalués. Le dossier du projet n'est que lu.

Non mesurés : l'interface egui elle-même et la réduction des miniatures de l'éditeur.

### Lire le rapport

| Champ JSON | Sens |
|---|---|
| `cpu.evaluation_ms` `{avg,p95,max}` | appel complet à `Engine::evaluate` |
| `cpu.nodes_ms` | somme des temps par nœud d'une image |
| `gpu_frame_ms` | temps GPU des nœuds recalculés (`null` si l'adaptateur ne le mesure pas) |
| `gpu_timing` | `encoder`, `passes` (mode de repli, un peu plus coûteux) ou `unavailable` |
| `frame_ms` | évaluation puis attente du GPU |
| `recomputed_per_frame` `{avg,min,max}` | nœuds recalculés par image |
| `nodes` | les 25 nœuds les plus coûteux en CPU : `avg_ms` (une image qui réutilise le nœud compte zéro), `max_ms`, `recomputed`, comme `get_performance` |
| `errors` | nœuds en erreur à la dernière image : leur coût n'est pas représentatif |

Le champ `schema` change si un champ est renommé ou retiré.

L'écart entre `cpu.evaluation_ms` et `cpu.nodes_ms` est le coût du moteur hors nœuds : parcours
du graphe, signatures, soumission au GPU. La signature de chaque nœud est calculée avant le
chronomètre du nœud : son coût n'apparaît dans aucun nœud.

## La scène synthétique

La scène synthétique reproduit la forme d'un vrai clip sans ses médias (102 nœuds,
1920x1080) :

- 14 `geometry.import_gltf` (boîtes `.glb` d'environ 1,6 Ko), 14 `geometry.shader_material`
  (environ 8 Ko de WGSL chacun), 12 `geometry.transform`, 3 lampes, 2 `texture.render3d` ;
- 44 `channels.keyframes` d'environ 40 Ko de paramètres chacun, sur le transport Ableton ;
- 3 `texture.shader`, 3 `texture.composite`, transport, analyses audio et lissages.

Elle est plus lourde que le clip sur les courbes (le clip n'en a que 8 d'environ 40 Ko, les 36
autres font moins de 4 Ko), et bien plus légère sur les maillages et sans vidéo.

`projekt --bench-scene <sortie.projekt>` l'écrit, de façon déterministe, avec les maillages
`.glb` à côté (copies de ceux de `examples/bench/`, embarqués dans le binaire). Le fichier pèse
environ 2 Mo : il est ignoré par Git (`examples/bench/*.projekt`). La scène se modifie dans
`crates/projekt-app/src/bench.rs`. **Changer la scène invalide la référence.**

## Mesure de référence

Mesurée le 8 décembre 2026 sur Projekt 0.9.0, avant toute optimisation :

- Intel Core i9-13900HX, NVIDIA GeForce RTX 4070 Laptop (pilote 595.99.02), Linux, Vulkan ;
- build `--release`, options par défaut (300 images, 1920x1080), médiane de 3 mesures ;
- machine **non dédiée** (charge moyenne de 5 à 8 pendant la mesure) : comparer avant et après sur
  la même machine, dans les mêmes conditions, et ne pas conclure sur un écart de moins de 10 %.

Le clip est `printemps_francais.projekt` (129 nœuds, 128 évalués : `output.file` est écarté), hors
dépôt, lu sans être modifié.

| Mesure (ms) | Synthétique | Clip |
|---|---|---|
| Évaluation CPU, moyenne | 5,04 | 6,29 |
| Évaluation CPU, p95 | 5,59 | 7,67 |
| Évaluation CPU, max | 9,83 | 9,01 |
| dont dans les nœuds, moyenne | 0,58 | 4,07 |
| GPU par image, moyenne | 0,91 | 2,36 |
| GPU par image, p95 | 0,98 | 2,79 |
| Image complète, moyenne | 6,25 | 9,09 |
| Image complète, p95 | 6,87 | 10,70 |
| Nœuds recalculés par image | 99 | 123 |

Nœuds les plus coûteux (CPU, moyenne en ms) :

| Synthétique | ms | Clip | ms |
|---|---|---|---|
| Scène (rendu 3D) | 0,14 | Montage couleur (`texture.video`) | 0,34 |
| Écran 1 (`texture.shader`) | 0,03 | Montage profondeur (`texture.video`) | 0,32 |
| Moniteur seul (rendu 3D) | 0,02 | Fond de régie (`geometry.import_gltf`) | 0,27 |
| Maillage 01 (`geometry.import_gltf`) | 0,02 | Vague 12 (`geometry.import_gltf`) | 0,23 |
| Placement 01 (`geometry.transform`) | 0,01 | Vague 05 (`geometry.import_gltf`) | 0,19 |

À retenir : sur la scène synthétique, près de 90 % de l'évaluation est hors des nœuds. Sur le
clip, environ un tiers l'est, et le reste se répartit entre les vidéos et les maillages.

À la noire 256 (`--position 256`), le clip donne des chiffres du même ordre (évaluation moyenne
6,34 ms) : en mode « tous les aperçus », la charge dépend peu du passage mesuré.

## Signatures des nœuds sans formatage texte

La signature d'un nœud, calculée à chaque image, dit s'il faut le recalculer. Elle formatait en
texte tous ses paramètres puis hachait ce texte (environ 2 Mo par image sur le clip), et les
nœuds Geometry recommençaient avec `Params::fingerprint()`.

Désormais :

- `Graph` mémorise un condensé des paramètres de chaque nœud (`Graph::params_hash`), recalculé au
  chargement et quand une commande touche le nœud ; une image ne fait que le lire ;
- les valeurs résolues des liaisons sont hachées directement (`hash_param_map`, flottants par
  leurs bits), sans allocation ;
- `Params::fingerprint()` repose sur les mêmes deux éléments.

Le reste de la signature (type, versions amont, liens, sortie, dossier du projet, signature
externe) est inchangé. Le condensé ne dépend que du contenu : annuler puis refaire, recharger ou
cloner un graphe redonne la même valeur. Un nouveau chemin de modification des nœuds doit
déclarer ceux qu'il modifie dans `Applied::touched`, sinon leur condensé reste périmé.

Mesuré le 8 décembre 2026 sur la machine de la référence, médiane de 5 mesures par binaire,
avant et après alternés (charge moyenne de 4 à 11) :

| Mesure (ms) | Synthétique avant | Synthétique après | Clip avant | Clip après |
|---|---|---|---|---|
| Évaluation CPU, moyenne | 5,61 | 1,41 | 6,72 | 5,72 |
| Évaluation CPU, p95 | 6,59 | 1,71 | 8,07 | 7,00 |
| dont dans les nœuds, moyenne | 0,68 | 0,71 | 4,35 | 4,49 |
| Image complète, moyenne | 6,84 | 2,60 | 9,79 | 8,54 |
| Nœuds recalculés par image | 99 | 99 | 123 | 123 |

L'évaluation baisse de 75 % sur la scène synthétique et de 15 % sur le clip, où les courbes sont
plus petites. Le coût hors nœuds (évaluation moins nœuds) passe d'environ 4,9 à 0,7 ms et de 2,4
à 1,2 ms. Les mêmes nœuds sont recalculés.

## Mode « Figés » : rien ne se calcule hors des sorties

En « Figés », seuls sont calculés les chaînes des sorties (projecteur, partages) et les aperçus
épinglés. Ce qui y échappait, et la règle désormais :

- un nœud visible sans image restait calculé à chaque image tant que sa texture manquait (relais
  sans source, par exemple). Une première image est maintenant demandée jusqu'à ce que le nœud
  soit calculé et que rien en amont n'attende de données (`Operator::ready`), 10 s au plus
  (`preview_modes::FirstImages`), puis plus tant que le graphe ne change pas ;
- les miniatures des sorties étaient animées : seules les épinglées le sont ;
- une miniature sans réduction utile (petite texture, fort zoom) montrait la texture du nœud, donc
  bougeait avec lui : une miniature fixe est toujours une copie ;
- déplacer ou redimensionner un nœud refaisait toutes les miniatures : il faut désormais un
  changement de ce qui est rendu (`preview_modes::content_key`) ;
- l'outil MCP `get_errors` évaluait tous les nœuds : en « Figés », seulement ceux qu'aucune
  évaluation n'a parcourus depuis le dernier changement du graphe. `snapshot` évalue toujours le
  nœud demandé, une fois par appel.

Une miniature recréée (zoom qui change sa taille, nœud qui revient à l'écran, graphe modifié)
reprend l'image courante du nœud, puis reste fixe.

Mesuré le 8 décembre 2026 sur la machine de la référence, médiane de 3 mesures par mode, modes
alternés, machine très chargée (charge moyenne de 19 à 28) : comparer les modes entre eux, pas
avec les tableaux précédents. L'interface et les miniatures ne sont pas mesurées.

| Scène synthétique (102 nœuds) | tous | sortie seule | au survol | figés |
|---|---|---|---|---|
| Nœuds recalculés par image | 99 | 76 | 76 | 76 |
| Évaluation CPU, moyenne (ms) | 2,58 | 1,24 | 1,26 | 1,22 |
| Évaluation CPU, p95 (ms) | 3,62 | 1,57 | 1,62 | 1,85 |
| dont dans les nœuds (ms) | 1,05 | 0,52 | 0,53 | 0,51 |
| GPU par image (ms) | 0,92 | 0,83 | 0,84 | 0,83 |

| Clip (129 nœuds) | tous | sortie seule | au survol | figés |
|---|---|---|---|---|
| Nœuds recalculés par image | 123 | 93 | 93 | 93 |
| Évaluation CPU, moyenne (ms) | 7,65 | 2,20 | 2,07 | 2,15 |
| Évaluation CPU, p95 (ms) | 11,26 | 3,45 | 3,50 | 3,76 |
| dont dans les nœuds (ms) | 5,43 | 1,05 | 0,98 | 1,00 |
| GPU par image (ms) | 2,48 | 1,84 | 1,91 | 1,85 |

Le clip n'a aucune branche morte : ses 129 nœuds alimentent une sortie. Les 93 nœuds recalculés en
« Figés » sont ceux dont l'image change ; l'écart avec « tous » vient surtout des aperçus tournants
des géométries, que personne ne regarde.

## Bilan avant / après

État intégré de toutes les optimisations (`53342dd`) contre le commit de départ. Le binaire
« avant » est `ea0f97e` : le commit de départ (`8dcce73`) avec le seul banc, moteur inchangé.

Mesuré le 8 décembre 2026 sur la machine de la référence, build `--release`, options par défaut
(300 images, 1920x1080), médiane de 5 mesures par binaire, binaires alternés (charge moyenne sur
une minute de 2 à 7). Les deux binaires lisent les mêmes fichiers.

```sh
projekt --bench examples/bench/charge-clip.projekt --json rapport.json
projekt --bench printemps_francais.projekt --json rapport.json
projekt --bench <projet> --preview-mode output|frozen --json rapport.json
```

### Tous les aperçus animés (`--preview-mode all`)

| Mesure (ms) | Synthétique avant | Synthétique après | Écart | Clip avant | Clip après | Écart |
|---|---|---|---|---|---|---|
| Évaluation CPU, moyenne | 7,13 | **1,31** | -82 % | 8,04 | **5,80** | -28 % |
| Évaluation CPU, p95 | 8,29 | **1,46** | -82 % | 9,53 | **7,25** | -24 % |
| Évaluation CPU, max | 9,40 | 2,94 | -69 % | 11,96 | 9,61 | -20 % |
| dont dans les nœuds, moyenne | 0,79 | 0,53 | -33 % | 4,77 | 4,36 | -9 % |
| GPU par image, moyenne | 0,90 | 0,89 | = | 2,75 | 2,71 | = |
| GPU par image, p95 | 0,96 | 0,95 | = | 4,66 | 4,69 | = |
| Image complète, moyenne | 8,48 | 2,62 | -69 % | 11,28 | 9,34 | -17 % |
| Image complète, p95 | 9,68 | 3,19 | -67 % | 15,08 | 12,46 | -17 % |
| Nœuds recalculés par image | 99 | 99 | = | 123 | 123 | = |

Le gain est côté processeur. Le temps GPU ne change pas : le travail de dessin est le même, et
les images aussi.

### Sorties seules et « Figés », après optimisation

Le binaire de départ n'a pas l'option `--preview-mode` : ces colonnes se comparent à la colonne
« après » du tableau précédent. La comparaison avant / après dans ce mode est dans
[`perf/t3.md`](perf/t3.md) (évaluation du clip de 5,81 à 2,24 ms, nœuds recalculés de 107 à 93).

| Mesure (ms) | Synthétique « sortie seule » | Synthétique « figés » | Clip « sortie seule » | Clip « figés » |
|---|---|---|---|---|
| Évaluation CPU, moyenne | 1,07 | 1,11 | 2,17 | 2,02 |
| Évaluation CPU, p95 | 2,06 | 1,95 | 3,14 | 3,24 |
| Évaluation CPU, max | 2,82 | 2,95 | 4,52 | 4,39 |
| GPU par image, moyenne | 0,83 | 0,83 | 1,96 | 1,90 |
| Nœuds recalculés par image | 76 | 76 | 93 | 93 |

### Ce que le banc ne voit pas

- Vidéo en lecture temps réel : les pics à environ 50 ms des vidéos du clip tombent sous 9 ms
  ([`perf/t4.md`](perf/t4.md)).
- Interface de l'éditeur de nœuds : de 32 à 62 % moins coûteuse selon le zoom
  ([`perf/t5.md`](perf/t5.md)).
- Détail des ressources GPU réutilisées d'une image à l'autre et des attentes supprimées :
  [`perf/t6.md`](perf/t6.md).

### Rendu inchangé

Binaire « avant » contre binaire « après », comparés octet par octet, tous identiques :

- `--snapshot` de la scène synthétique, de `examples/v3/demo.projekt` et du clip, sans position
  puis aux noires 0, 17,5, 64 et 256 ;
- `--export --codec png` de ces trois projets (2 s à 30 images/s, 640x360, `--position 40`,
  slots 1 à 3 à un niveau de 0,5) : 60 images distinctes par projet, aucune différence.

## Protection des shaders contre les boucles infinies

Le code WGSL ou GLSL de l'utilisateur est transformé avant d'atteindre le GPU : ses boucles
s'arrêtent au-delà de `LOOP_BUDGET` (16 384) itérations par pixel. Principe et limites :
[`td/shader-guard.md`](td/shader-guard.md).

Mesuré le 30 décembre 2026 (RTX 4070 Laptop, pilote 620.73, Vulkan), en 1920x1080 et
`Rgba16Float`, médiane de 30 séries de 10 dessins, versions avec et sans protection alternées,
attente du GPU comprise, machine non dédiée :

| Shader | Sans protection (ms) | Protégé (ms) | Écart | Itérations comptées, pire pixel |
|---|---|---|---|---|
| Ray marcher WGSL (ombres, occlusion, 2 reflets, volume) | 15,16 | 14,52 | -4,2 % | 530 |
| Ray marcher GLSL (fractale, style Shadertoy) | 4,24 | 4,30 | +1,4 % | 184 |
| `pendules-ableton` (fixture, 34 tours constants) | 3,10 | 3,11 | +0,2 % | 0 |

- Les images sont identiques au bit près (test `ray_marchers_render_the_same_image`, en 320x180).
- L'écart négatif du premier vient du compilateur du pilote, qui organise le code autrement : ce
  n'est pas un gain à attendre ailleurs.
- Ni `examples/` ni les fixtures ne contiennent de ray marcher : les deux premiers ont été écrits
  pour ce test (`shader_guard_tests.rs`).
- Un shader sans boucle à compter garde son module d'origine : aucun coût.
- Les courtes boucles à nombre d'itérations constant ne sont pas comptées. Quand elles l'étaient,
  le ray marcher GLSL coûtait 30 % de plus : le pilote ne pouvait plus les dérouler.
- À la compilation, le code est analysé et validé deux fois (l'original puis le module protégé),
  seulement quand il change.

Coût d'une image dont tous les pixels tournent sans fin (`sin` et `cos` à chaque tour) :

| Taille | 240x135 | 480x270 | 960x540 | 1920x1080 |
|---|---|---|---|---|
| Budget de 16 384 (retenu) | 3,5 ms | 9,4 ms | 33 ms | 150 ms |
| Budget de 65 536 (écarté) | 13 ms | 39 ms | 144 ms | 528 ms |

Le budget retenu laisse environ 30 fois ce que compte le plus gourmand des shaders mesurés.
L'interface reste utilisable pendant qu'on corrige le code. Sur un GPU intégré, ou avec un corps de
boucle bien plus lourd, une telle image peut dépasser la seconde.

Refaire la mesure, machine au repos (environ 20 s) :

```sh
cargo test --release -p projekt-engine --lib measure_the_loop_guard -- --ignored --nocapture
```

## Tests de vitesse (ignorés par défaut)

Les tests qui comparent un temps GPU ou CPU à un budget serré ne tournent pas avec `cargo test` :
une autre application qui occupe la carte graphique ferait échouer le test sans rien casser. Ils
sont marqués `#[ignore]` et se lancent à la main, machine au repos, sans changer le budget :

| Test | Commande |
|---|---|
| Fluide 1080p (`texture.fluid`, budget 8 ms à mi-résolution) | `cargo test -p projekt-engine --lib texture_fluid::tests::cost_in -- --ignored --nocapture` |
| Surfaces 1080p (budget GPU dans `texture_surfaces.rs`) | `cargo test -p projekt-engine --lib surfaces_cost -- --ignored --nocapture` |
| Bruit des points, un million de points (budget 0,5 ms par image) | `cargo test --release -p projekt-engine --lib points_noise::tests::node_cost -- --ignored --nocapture` |
| Aperçu du bruit animé, un million de points (budget 2 ms par image) | `cargo test --release -p projekt-engine --lib geometry_common::tests::geometry_preview_cost -- --ignored --nocapture` |

Lancer ces tests un par un, sur une machine au repos : les résultats d'une machine chargée ne sont
pas comparables.
