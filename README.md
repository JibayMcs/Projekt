# Projekt v3

Projekt est un logiciel de création visuelle temps réel, à la manière de TouchDesigner :
un graphe de nœuds typés (Texture, Canaux, Géométrie, Valeur) que l'on construit à la main,
et que l'on peut aussi piloter par une IA via MCP. La v3 est une réécriture complète en Rust
natif : le rendu passe par wgpu, l'interface par egui/eframe, et l'éditeur de graphe par
egui-snarl. La version 2 (TypeScript/Electron) n'est plus développée ici ; elle reste
disponible dans le tag git `v2-typescript`.

Le plugin VST3 **Projekt Link** (`plugins/projekt-link`) relie Projekt à Ableton Live. Il a son
propre workspace Cargo (exclu du workspace racine) et n'est pas modifié par la v3 ; voir
`docs/projekt-link.md`.

## Organisation

Le workspace Cargo racine regroupe les crates de `crates/` :

- `projekt-graph` : modèle du graphe de nœuds, sans GPU.
- `projekt-engine` : évaluation du graphe et rendu wgpu.
- `projekt-video` : décodage vidéo (`thiserror` ; `ffmpeg-next` en option, derrière la feature `ffmpeg`).
- `projekt-app` : le binaire `projekt`, l'application.

Les versions des dépendances communes sont fixées une fois dans `[workspace.dependencies]`
du `Cargo.toml` racine ; chaque crate les reprend avec `dep.workspace = true`.

Versions retenues : wgpu 30, egui/eframe 0.37 (rendu wgpu), egui-snarl 0.13. Ces versions se
résolvent ensemble (une seule version de wgpu dans l'arbre) ; egui-snarl 0.13 est la version
la plus récente compatible avec egui 0.37.

Les exemples de la v2 restent dans `examples/` comme référence pour porter les effets.

## Compiler

Il faut une toolchain Rust récente (édition 2024).

```
cargo run -p projekt-app      # affiche la version
cargo build --workspace       # compile le workspace
cargo run -p projekt-app -- --snapshot examples/v3/demo.projekt sortie.png   # rendu sans fenêtre
sh scripts/check-rust.sh      # gate : compilation et tests du workspace, puis du plugin
```

`PROJEKT_BACKEND=vulkan|dx12|metal|gl` force le backend graphique, pour la fenêtre comme pour
le rendu sans fenêtre (`--info`, `--snapshot`), qui passent tous par le même chemin dans
`projekt-engine`.

Le script `scripts/test-plugin.sh` teste le cœur du plugin Projekt Link et compile son crate VST3.
