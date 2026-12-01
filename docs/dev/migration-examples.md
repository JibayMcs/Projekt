# Migration des exemples protégés (`examples/v3/*.projekt`)

Les dix exemples ont été convertis par `python3 scripts/migrate-projekt.py --in-place examples/v3/*.projekt`. Les types de nœuds, identifiants de paramètres, ports, canaux, champs JSON et valeurs typées suivent [`rename-map.json`](rename-map.json).

La `version` du format est ensuite passée de 1 à 2 à la main : le script ne la change pas. Rien d'autre n'a été modifié :
- noms, positions, valeurs et code des shaders sont intacts ;
- les fichiers `.wgsl` n'ont demandé aucun changement (aucun nom de contrat dedans).

`python3 scripts/migrate-projekt.py --check examples/v3/*.projekt` ne signale aucun nom inconnu.

## Même image avant et après

Pour chaque exemple, `projekt --snapshot` a été lancé :
- **A** et **B** : le commit de départ (avant le passage à l'anglais), compilé à part et lancé deux fois, avec les exemples d'origine ;
- **N** : les exemples migrés, avec le nouveau code.

Chaque case donne `(écart maximal sur un canal, écart moyen, pixels qui diffèrent de plus de 2 niveaux)` entre deux captures (RGBA, 8 bits).

| Exemple | A contre B (bruit du code de départ) | A contre N | B contre N |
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

Huit exemples sont identiques pixel pour pixel.

`scene-3d-audio` et `systeme-solaire-3d` ne sont pas strictement reproductibles, même avec le code de départ :
- A et B diffèrent déjà d'autant : le moment exact des premières images change un peu l'image ;
- l'une des deux captures de départ est identique à la version migrée (B contre N : 0).

L'écart est donc du bruit d'une exécution à l'autre, pas une régression.

Dans cet environnement, les nœuds qui ont besoin de `ffmpeg` ou des fichiers audio sont en erreur, avant comme après, avec les mêmes messages.

Le code refuse les anciens fichiers avec un message qui cite `scripts/migrate-projekt.py` : version de format 1, ou marqueur `projekt.composant` pour les composants. Voir le test `legacy_file_is_refused_with_the_migration_script_in_the_message` dans `crates/projekt-graph/src/tests.rs`.

## Noms des périphériques audio et points d'accroche des shaders (second passage)

Le périphérique de `audio.analysis` est enregistré comme une donnée :
- `sortie système` est devenu `system output` ;
- `sortie : <nom>` est devenu `output: <nom>`.

C'est la rubrique `data_values` de [`rename-map.json`](rename-map.json), que le script applique au paramètre `device`.

Les exemples qui utilisent la sortie système (`deus-ex-solaris`, `deus-ex-solaris-live`, `soleil`, `systeme-solaire-3d`) ont été convertis de nouveau par `python3 scripts/migrate-projekt.py --in-place --rename-shader-api examples/v3/*.projekt`. Le script ne signale aucun nom inconnu, et un second passage ne change plus rien.

Le nouveau nom désigne la même sortie (`projekt_audio::SYSTEM_OUTPUT`) : c'est le même périphérique qui est analysé. Aucun exemple n'utilise les points d'accroche de shader `materiau` ou `effet`.
