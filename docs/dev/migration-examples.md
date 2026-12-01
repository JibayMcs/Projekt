# Migration of the protected examples (`examples/v3/*.projekt`)

The ten examples were converted with `python3 scripts/migrate-projekt.py --in-place examples/v3/*.projekt` (node kinds, parameter ids, ports, channels, JSON fields and typed values follow [`rename-map.json`](rename-map.json)). Then the format `version` was raised from 1 to 2 by hand (the script does not change it). Nothing else was modified: names, positions, values and shader code are untouched, and the `.wgsl` files needed no change (no contract name in them).

`python3 scripts/migrate-projekt.py --check examples/v3/*.projekt` reports no unknown name.

## Same picture before and after

For each example, `projekt --snapshot` was run:

- **A** and **B**: the starting commit (before the refactor), compiled apart, run twice (with the original examples);
- **N**: the migrated examples with the new code.

Each cell gives `(max channel difference, mean difference, pixels that differ by more than 2 levels)` between two captures (RGBA, 8 bits).

| Example | A vs B (noise of the starting code) | A vs N | B vs N |
|---|---|---|---|
| demo | 0, 0, 0 | 0, 0, 0 | 0, 0, 0 |
| deus-ex-solaris-live | 0, 0, 0 | 0, 0, 0 | 0, 0, 0 |
| deus-ex-solaris | 0, 0, 0 | 0, 0, 0 | 0, 0, 0 |
| glsl | 0, 0, 0 | 0, 0, 0 | 0, 0, 0 |
| pendules-ableton | 0, 0, 0 | 0, 0, 0 | 0, 0, 0 |
| retroaction | 0, 0, 0 | 0, 0, 0 | 0, 0, 0 |
| scene-3d-audio | 163, 0.069, 5195 | 163, 0.069, 5195 | 0, 0, 0 |
| soleil | 0, 0, 0 | 0, 0, 0 | 0, 0, 0 |
| systeme-solaire-3d | 64, 0.0004, 48 | 64, 0.0004, 48 | 0, 0, 0 |
| voyage | 0, 0, 0 | 0, 0, 0 | 0, 0, 0 |

Eight examples are pixel for pixel identical. `scene-3d-audio` and `systeme-solaire-3d` are not strictly reproducible even with the starting code (A vs B differ by the same amount; some timing of the first frames changes the picture a little), and one of the two starting captures is identical to the migrated one (B vs N: 0): the difference is run-to-run noise, not a regression. The nodes that need `ffmpeg` or the audio files are in error in this environment, before and after, with the same messages.

Old files are refused by the code with a message that names `scripts/migrate-projekt.py` (format version 1, or the `projekt.composant` marker for components); see the test `legacy_file_is_refused_with_the_migration_script_in_the_message` in `crates/projekt-graph/src/tests.rs`.

## Audio device names and shader hook (second pass)

The device of `audio.analysis` is stored as data: `sortie système` became `system output` and `sortie : <name>` became `output: <name>` (`data_values` of [`rename-map.json`](rename-map.json), applied by the script to the `device` parameter). The examples that use the system output (`deus-ex-solaris`, `deus-ex-solaris-live`, `soleil`, `systeme-solaire-3d`) were converted again with `python3 scripts/migrate-projekt.py --in-place --rename-shader-api examples/v3/*.projekt`; the script reports no unknown name, and a second run changes nothing. The new name designates the same output (`projekt_audio::SYSTEM_OUTPUT`), so the same device is analyzed. No example uses the shader hook `materiau` or `effet`.
