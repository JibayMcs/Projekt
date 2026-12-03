# Licences des composants tiers

Projekt embarque les composants tiers listés ci-dessous. Leurs licences s'appliquent à ces composants, pas au code de Projekt (voir `LICENSE`).

## Icônes Phosphor (police d'icônes de l'interface)

- **Composant** : jeu d'icônes Phosphor, chargé dans l'application par la crate `egui-pop-phosphor` (fork maintenu de `egui-phosphor` pour egui 0.37, nommé `egui-phosphor` dans le code).
- **Version** : `egui-pop-phosphor` 0.15 (jeu `regular`).
- **Licence des icônes** : MIT, © 2023 Phosphor Icons (https://phosphoricons.com, dépôt https://github.com/phosphor-icons/core).
- **Licence de la crate** : MIT OR Apache-2.0 (https://github.com/quazardous/egui-phosphor).

Texte de la licence MIT des icônes Phosphor :

```
MIT License

Copyright (c) 2023 Phosphor Icons

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## las et laz (lecture des nuages de points LAS et LAZ)

- **Composant** : crate `las` (lecture des fichiers LAS de l'ASPRS), avec sa fonction `laz` qui s'appuie sur la crate `laz` (portage en Rust pur de la compression LASzip, sans bibliothèque C).
- **Version** : `las` 0.11.2, `laz` 0.13.0.
- **Licence de `las`** : MIT, © 2015 Pete Gadomski (https://github.com/gadomski/las-rs).
- **Licence de `laz`** : Apache-2.0, © 2023 Thomas Montaigu (https://github.com/tmontaigu/laz-rs).
- **Dépendances ajoutées avec elles** : `chrono`, `iana-time-zone` et `iana-time-zone-haiku`, sous licence MIT OR Apache-2.0.

## flate2 (flux compressés gzip et zlib)

- **Composant** : crate `flate2`, déjà présente par la crate `image`, désormais dépendance directe du moteur pour les nuages de points compressés.
- **Version** : 1.1.
- **Licence** : MIT OR Apache-2.0 (https://github.com/rust-lang/flate2-rs).
