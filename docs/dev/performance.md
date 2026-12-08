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

### Ce qui est mesuré

- La charge du mode d'aperçus « tous » : chaque image évalue tous les nœuds du projet, sorties
  comprises.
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
du graphe, signatures, soumission au GPU. La signature de chaque nœud (qui formate tous ses
paramètres en texte) est calculée avant le chronomètre du nœud : le coût des gros paramètres
n'apparaît donc dans aucun nœud.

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
