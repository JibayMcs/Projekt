# Projekt v3

Projekt est un logiciel de création visuelle temps réel, à la manière de TouchDesigner :
un graphe de nœuds typés (Texture, Canaux, Géométrie, Valeur) que l'on construit à la main.
La v3 est une réécriture complète en Rust natif : le rendu passe par wgpu, l'interface par
egui/eframe, et l'éditeur de graphe par egui-snarl. La version 2 (TypeScript/Electron) n'est
plus développée ici ; elle reste disponible dans le tag git `v2-typescript`.

Projekt est piloté à la main et par une IA via MCP, et relié à Ableton Live par le plugin VST3
**Projekt Link**. Le serveur MCP est intégré à l'application (voir *Serveur MCP* plus bas) : il
démarre avec Projekt sur `127.0.0.1:47811`. Le fichier `.mcp.json` à la racine du dépôt le déclare
pour Claude Code sous le nom `projekt-v3`.

Le plugin Projekt Link existe déjà dans `plugins/projekt-link` : c'est celui qu'utilisait la v2.
Il a son propre workspace Cargo (exclu du workspace racine) et n'est pas modifié par la v3 ;
voir `docs/projekt-link.md`.

## Organisation

Le workspace Cargo racine regroupe les crates de `crates/` :

- `projekt-graph` : modèle du graphe de nœuds, sans GPU.
- `projekt-engine` : évaluation du graphe et rendu wgpu.
- `projekt-video` : décodage vidéo (`thiserror` ; `ffmpeg-next` en option, derrière la feature `ffmpeg`).
- `projekt-app` : le binaire `projekt`, l'application.

Chaque type de nœud tient en deux fichiers, sans liste centrale à modifier : sa définition
dans `crates/projekt-graph/src/noeuds/` et son opérateur dans
`crates/projekt-engine/src/operateurs/`, enregistrés automatiquement (crate `inventory`).
Le moteur ne contient aucun nom de nœud. Mode d'emploi et exemples : `docs/ajouter-un-noeud.md`.

Chaque nœud Texture a sa résolution (héritée de sa première entrée, celle du projet, ou
fixée) et son format (`Rgba16Float` par défaut, ou `Rgba8`). La résolution du projet se
règle dans le menu Sortie (1920x1080 pour un nouveau projet ; les fichiers enregistrés
avant ce réglage gardent 1280x720).

Les versions des dépendances communes sont fixées une fois dans `[workspace.dependencies]`
du `Cargo.toml` racine ; chaque crate les reprend avec `dep.workspace = true`.

Versions retenues : wgpu 30, egui/eframe 0.37 (rendu wgpu), egui-snarl 0.13. Ces versions se
résolvent ensemble (une seule version de wgpu dans l'arbre) ; egui-snarl 0.13 est la version
la plus récente compatible avec egui 0.37.

Des exemples de la v2, seul `examples/demo/` reste dans le dépôt, comme référence.

## Compiler

Il faut Rust stable 1.88 ou plus récent (édition 2024, chaînes de `let`) ; la version minimale
est fixée par `rust-version` dans `[workspace.package]`.

```
cargo build --workspace                    # compile le workspace
cargo run -p projekt-app                   # lance l'éditeur (rouvre la dernière session)
cargo run -p projekt-app -- projet.projekt # lance l'éditeur sur un projet
cargo run -p projekt-app -- --version      # affiche la version, puis quitte
cargo run -p projekt-app -- --info         # affiche l'adaptateur GPU choisi, puis quitte
cargo run -p projekt-app -- --snapshot examples/v3/demo.projekt sortie.png   # rendu sans fenêtre
cargo run -p projekt-app -- --snapshot examples/v3/demo.projekt sortie.png --snapshot-position 300
```

`PROJEKT_BACKEND=vulkan|dx12|metal|gl` force le backend graphique, pour la fenêtre comme pour
le rendu sans fenêtre (`--info`, `--snapshot`), qui passent tous par le même chemin dans
`projekt-engine`.

## Dépendances système (Linux)

Sous Linux, la compilation demande des en-têtes système, en plus de Rust stable (Debian, Ubuntu) :

```
sudo apt install pkg-config libpulse-dev libasound2-dev libudev-dev
sudo apt install libavcodec-dev libavformat-dev libavutil-dev libswscale-dev libclang-dev
```

- `libpulse-dev` (obligatoire) : en-têtes de PulseAudio pour `projekt-audio`, qui lit les sources
  « monitor » de PulseAudio et PipeWire (`libpulse-sys`). Sans eux, la compilation échoue.
- `libasound2-dev` : ALSA, utilisé par `cpal` pour la capture audio (`alsa-sys`).
- `libudev-dev` : détection des manettes de jeu par `gilrs` (`libudev-sys`).
- `libavcodec-dev`, `libavformat-dev`, `libavutil-dev`, `libswscale-dev`, `libclang-dev` : ffmpeg du
  système pour la lecture vidéo, activée par défaut dans `projekt-app` (feature `ffmpeg`,
  `libclang-dev` pour bindgen). `cargo build --no-default-features` compile sans elle ; le build
  partagé de `scripts/ffmpeg-dev.sh` est une autre voie (voir `docs/video-v3.md`).
- À l'exécution, la liste des écrans passe par `xrandr` sous Linux (`crates/projekt-app/src/screens.rs`),
  et le rendu par un pilote Vulkan, GL ou Metal selon la plateforme.

Pour la cible Windows, voir la section « Windows ».

## Éditeur de nœuds

Sélection multiple (clic, Maj+clic, Maj+glisser pour un rectangle, Ctrl+A), déplacement et
suppression groupés (une seule annulation). Ctrl+C / X / V / D copient, coupent, collent (à la
position de la souris) et dupliquent les nœuds avec leurs liens internes et leurs liaisons, via le
presse-papiers système en JSON ; coller est un lot atomique avec de nouveaux identifiants
(`crates/projekt-app/src/clipboard.rs`). Les notes et cadres colorés (recherche Tab ou
Maj+A, menu Édition) sont stockés dans le graphe (`Command::AddComment`, `UpdateComment`, `RemoveComment`) ;
un cadre déplacé emmène les nœuds qu'il recouvre. Tab ou Maj+A ouvrent la recherche de nœud (filtre
approximatif, flèches, Entrée ; un nœud déposé sur un lien s'y insère). Les nœuds Canaux
affichent leurs courbes sur 5 secondes. Les nœuds de code (Shader WGSL, GLSL, matériau de
géométrie) ont un bouton de code dans leur en-tête : il ouvre leur fenêtre de code, amarrée à la zone
d'édition, qui se détache dans une fenêtre séparée (un autre écran) et se réintègre. F cadre la
sélection, Accueil cadre tout ; le menu Aide liste les raccourcis.

## Composants (sous-graphes)

Comme les COMP de TouchDesigner, un nœud `composant` contient un graphe. Ses ports sont les
nœuds `component.input` et `component.output` qu'il contient : le nom du nœud est le nom du
port, son paramètre `type` (Texture, Canaux, Géométrie, Valeur) son type. Ctrl+G groupe la
sélection en composant (les liens qui traversent la sélection deviennent des ports),
Ctrl+Maj+G dégroupe ; un double-clic sur le titre d'un composant y entre, le fil d'Ariane
au-dessus de l'éditeur remonte. Sous un paramètre d'un nœud contenu, « Exposer sur le
composant » le montre dans le panneau du composant (la valeur reste dans le nœud).

Tout passe par des `Command` annulables (`Group`, `Ungroup`, `Reparent`, `ExposeParam`,
`HideParam`, `RenameNode` qui renomme aussi les liens d'un port) ; `Group` et `Ungroup` sont
enregistrés sous forme de lots de commandes primitives, rejoués à l'identique.
`Graph::chemin` et `Graph::resoudre_chemin` adressent un nœud par chemin
(`Composant/Sous-composant/Nœud`, `nom#id` en cas d'homonymes), pour le MCP.

Le graphe reste à plat : chaque nœud porte son `parent` (absent à la racine, donc anciens
fichiers inchangés) et les identifiants sont uniques dans le projet. Le moteur suit les liens
à travers les ports (`Graph::entrees_effectives`) sans rien copier ; chaque instance d'un
composant a ses propres nœuds, donc ses caches et ses états (rétroaction, vidéo). Une liaison
de paramètre ne traverse pas la frontière d'un composant (le groupement est alors refusé).

Menu Composant : enregistrer le composant sélectionné dans la bibliothèque locale (dossier
`components/` de la configuration, fichiers `*.projekt-comp`), l'exporter dans un fichier,
importer depuis la bibliothèque ou un fichier (de nouveaux identifiants, un seul pas
d'annulation ; voir `projekt_graph::ComponentFile` et `crates/projekt-app/src/library.rs`).

## Sorties

Chaque nœud `output.screen` a sa fenêtre (menu Sortie, ou panneau du nœud) et son écran,
choisi par son paramètre `ecran` (0 : celui de la fenêtre). F11 bascule en plein écran les
sorties ouvertes. Les écrans viennent de `EnumDisplayMonitors` sous Windows (l'ordre de
winit), de `xrandr --listmonitors` sous Linux (`crates/projekt-app/src/screens.rs`).

## Serveur MCP

Projekt écoute sur `127.0.0.1:47811` (`/mcp`, HTTP streamable) et laisse un agent lire le graphe,
le modifier par lots annulables (une modification apparaît dans l'éditeur et s'annule par Ctrl+Z) et
voir le rendu d'un nœud. `projekt --no-mcp` ou `PROJEKT_MCP=0` le désactivent, `PROJEKT_MCP_PORT`
change le port. Détails, outils et configuration : `docs/mcp-v3.md`.

## Windows

La cible Windows est `x86_64-pc-windows-gnu`, compilée depuis Linux (cible rustup et
mingw-w64 requis) :

```
bash scripts/build-windows.sh      # compile projekt.exe et assemble dist/windows/Projekt/
```

Prérequis, contenu du livrable, essais sous Wine et ce qui reste à vérifier sur un vrai PC :
voir `docs/windows-v3.md`.

## Vidéo

L'essai de décodage vidéo matériel avec ffmpeg (crate `projekt-video`, feature `ffmpeg`) est
décrit dans `docs/video-v3.md` : builds ffmpeg partagés (`scripts/ffmpeg-dev.sh`, avec
empreinte SHA-256 épinglable par `PROJEKT_FFMPEG_SHA256`), accélérateurs essayés et résultats.

```
bash scripts/video-probe.sh        # sonde de décodage sous Linux, puis sous Wine (SANS_WINE=1 pour sauter)
```

## Exemples

`examples/v3/demo.projekt` est le projet d'exemple fourni : un Bruit et un Shader WGSL
(« Ondes ») mélangés, envoyés vers une Sortie. Il s'ouvre dans l'éditeur et se rend sans fenêtre :

```
cargo run -p projekt-app -- --snapshot examples/v3/demo.projekt demo.png
```

L'option `--snapshot-position <noires>` simule un transport Ableton arrêté à cette position, comme
un Live réel le ferait : les nœuds `ableton.*` lisent cet état. Sans l'option, le rendu se fait
sans état Ableton (valeurs neutres). `--snapshot` signale un nœud en erreur sur stderr
(avertissement) et rend quand même l'image, au lieu d'échouer.

Les projets qui servent aux tests (pendules pilotés par Ableton, rétroaction, clip du Soleil,
scène 3D avec Lecteur audio) sont dans `tests/fixtures/` : ils ne sont pas proposés aux
utilisateurs.

## Tests

```
sh scripts/check-rust.sh      # gate : compilation et tests du workspace, puis du plugin
```

Le script `scripts/test-plugin.sh` teste le cœur du plugin Projekt Link et compile son crate VST3.

Les tests de rendu (`projekt-engine`, et le rendu sans fenêtre de `projekt-app`) demandent un
adaptateur GPU : sans GPU, ils échouent en le disant. Sur une machine sans GPU, définir
`PROJEKT_NO_GPU=1` pour les sauter explicitement :

```
PROJEKT_NO_GPU=1 sh scripts/check-rust.sh
```

## Licences tierces

Les composants tiers embarqués (icônes Phosphor, MIT) et leurs licences sont listés dans
`THIRD_PARTY.md`.
