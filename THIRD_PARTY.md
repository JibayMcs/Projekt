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

- **Composant** : crate `flate2`, déjà présente par la crate `image`, désormais dépendance directe du moteur pour les nuages de points compressés et les canaux ZIP des fichiers PSD (`texture.image_layers`, lus par un lecteur interne, sans crate PSD).
- **Version** : 1.1.
- **Licence** : MIT OR Apache-2.0 (https://github.com/rust-lang/flate2-rs).

## Modèles MediaPipe Hands (suivi des mains par caméra)

- **Composant** : modèles de détection des paumes et des 21 points de la main de MediaPipe Hands, embarqués dans le moteur pour le nœud « Suivi des mains » (`channels.hand_tracking`), dans leur conversion ONNX publiée par l'OpenCV Zoo : `palm_detection_mediapipe_2023feb.onnx` (https://huggingface.co/opencv/palm_detection_mediapipe) et `handpose_estimation_mediapipe_2023feb.onnx` (https://huggingface.co/opencv/handpose_estimation_mediapipe).
- **Licence** : Apache-2.0, © Google LLC (modèles MediaPipe, https://github.com/google-ai-edge/mediapipe) et contributeurs de l'OpenCV Zoo (conversion, https://github.com/opencv/opencv_zoo). Texte de la licence : `crates/projekt-engine/assets/models/LICENSE-APACHE-2.0`.
- **Modification** : le détecteur de paumes a été modifié pour Projekt (ses deux nœuds `Resize` reçoivent une échelle explicite au lieu d'une taille, même calcul) ; détail et provenance dans `crates/projekt-engine/assets/models/README.md`.

## ort (ONNX Runtime, profondeur par IA)

- **Composant** : crates `ort` et `ort-sys`, pour ouvrir ONNX Runtime à l'exécution (`load-dynamic`) dans la fenêtre « Calculer la profondeur » et `projekt --depth`. Aucune bibliothèque d'ONNX Runtime n'est liée ni livrée.
- **Version** : 2.0.0-rc.13.
- **Licence** : MIT OR Apache-2.0, © pyke.io (https://github.com/pykeio/ort).

## Fichiers de la profondeur par IA (téléchargés à la demande, non livrés)

Ces fichiers ne sont ni dans le dépôt, ni dans l'exécutable, ni dans les paquets. Projekt les télécharge depuis leurs sources officielles, seulement après l'accord de l'utilisateur, et vérifie leur SHA-256 (liste et empreintes : `crates/projekt-app/src/depth_files.rs`). Les textes de licence d'ONNX Runtime et de son greffon sont installés à côté d'eux.

- **Depth Anything V2 Small**, export ONNX fp16 : Apache-2.0. Modèle https://huggingface.co/depth-anything/Depth-Anything-V2-Small, export https://huggingface.co/onnx-community/depth-anything-v2-small. Texte de la licence : `crates/projekt-engine/assets/models/LICENSE-APACHE-2.0`. Les versions Base et Large, sous licence non commerciale, ne sont pas utilisées.
- **ONNX Runtime** 1.32.0 : MIT, © Microsoft Corporation (https://github.com/microsoft/onnxruntime).
- **Greffon WebGPU d'ONNX Runtime** 0.6.0 : MIT, © Microsoft Corporation (https://pypi.org/project/onnxruntime-ep-webgpu/).
- **Sous Windows, avec le greffon** : `dxcompiler.dll` (DirectX Shader Compiler, licence LLVM, https://github.com/microsoft/DirectXShaderCompiler) et `D3D12Core.dll` (DirectX 12 Agility SDK, licence Microsoft, https://www.nuget.org/packages/Microsoft.Direct3D.D3D12).

## tract (inférence des modèles ONNX)

- **Composant** : crate `tract-onnx` et ses crates `tract-core`, `tract-data`, `tract-hir`, `tract-linalg`, `tract-nnef` et `tract-onnx-opl` : exécution en Rust pur des modèles du suivi des mains, sans bibliothèque système.
- **Version** : 0.22.5.
- **Licence** : MIT OR Apache-2.0, © Sonos, Inc. (https://github.com/sonos/tract).
- **Dépendances ajoutées avec elles** : notamment `ndarray`, `matrixmultiply`, `prost`, `liquid`, `pest`, `safetensors`, `string-interner`, `stacker` et `psm`, sous licence MIT OR Apache-2.0, Apache-2.0 ou MIT ; `ar_archive_writer` sous Apache-2.0 avec l'exception LLVM.

## Photo de test du suivi des mains

- **Composant** : photo « Proclaim peace » (main levée, signe V), utilisée seulement par les tests du moteur, pas embarquée dans Projekt : `crates/projekt-engine/assets/models/testdata/hand_peace.jpg`.
- **Auteur** : Patrick Fore (Unsplash, https://unsplash.com/photos/hfv2GImBsfM), via Wikimedia Commons (https://commons.wikimedia.org/wiki/File:Proclaim_peace_(Unsplash).jpg).
- **Licence** : CC0 1.0 (domaine public).

## gilrs (manettes de jeu)

- **Composant** : crates `gilrs` et `gilrs-core`, pour le nœud « Manette de jeu » (`channels.gamepad`) : evdev et libudev sous Linux, XInput sous Windows.
- **Version** : `gilrs` 0.11.2, `gilrs-core` 0.6.8.
- **Licence** : Apache-2.0 OR MIT (https://gitlab.com/gilrs-project/gilrs).
- **Dépendances ajoutées avec elles** : `inotify` et `inotify-sys` (ISC), `libudev-sys` et `nix` (MIT), `vec_map` et `fnv` (MIT OR Apache-2.0), `rusty-xinput` et `objc2-io-kit` (Zlib OR Apache-2.0 OR MIT). Sous Linux, la bibliothèque système `libudev` (LGPL-2.1-or-later) est liée dynamiquement, pas embarquée.

## SDL_GameControllerDB (correspondance des boutons des manettes)

- **Composant** : base `gamecontrollerdb.txt` de la communauté SDL, embarquée dans le binaire par `gilrs`.
- **Licence** : Zlib, © 1997-2025 Sam Lantinga (https://github.com/mdqinc/SDL_GameControllerDB).

Texte de la licence :

```
Copyright (C) 1997-2025 Sam Lantinga <slouken@libsdl.org>

This software is provided 'as-is', without any express or implied
warranty.  In no event will the authors be held liable for any damages
arising from the use of this software.

Permission is granted to anyone to use this software for any purpose,
including commercial applications, and to alter it and redistribute it
freely, subject to the following restrictions:

1. The origin of this software must not be misrepresented; you must not
   claim that you wrote the original software. If you use this software
   in a product, an acknowledgment in the product documentation would be
   appreciated but is not required.
2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.
3. This notice may not be removed or altered from any source distribution.
```

## tungstenite et tiny_http (WebSocket et HTTP)

- **Composant** : crate `tungstenite` (client WebSocket des nœuds `channels.websocket_in` et `output.websocket`, sans TLS) et crate `tiny_http` (serveur du nœud `channels.http_in`).
- **Version** : `tungstenite` 0.30.0, `tiny_http` 0.12.0.
- **Licence** : MIT OR Apache-2.0 (https://github.com/snapview/tungstenite-rs, https://github.com/tiny-http/tiny-http).
- **Dépendances ajoutées avec elles** : `ascii`, `chunked_transfer` et `sha1` (MIT OR Apache-2.0), `data-encoding` (MIT).

## x11rb (capture d'écran sous Linux)

- **Composant** : crates `x11rb` et `x11rb-protocol`, pour le nœud « Capture d'écran » (`texture.screen_capture`) : protocole X11 en Rust pur (sans libxcb ni libX11), extensions MIT-SHM, RandR et XFixes. Déjà présentes dans l'arbre des dépendances (pile egui/winit), elles deviennent une dépendance directe de `projekt-video` sous Linux.
- **Version** : 0.13.2.
- **Licence** : MIT OR Apache-2.0 (https://github.com/psychon/x11rb).
- **Dépendances ajoutées avec elles** : aucune nouvelle (`gethostname`, `rustix`, `libc` déjà présentes).

## zbus, libloading et PipeWire (capture d'écran par le portail du bureau)

- **Composant** : crate `zbus` (client D-Bus de xdg-desktop-portal, avec `zvariant`), crate `libloading` (chargement de libpipewire à l'exécution) et crate `futures-core`, pour la source `portal` et les sessions Wayland du nœud « Capture d'écran » (`texture.screen_capture`). Déjà présentes dans l'arbre des dépendances, elles deviennent des dépendances directes de `projekt-video` sous Linux.
- **Version** : `zbus` 5.19.0, `libloading` 0.8.9, `futures-core` 0.3.
- **Licence** : `zbus` MIT (https://github.com/dbus2/zbus) ; `libloading` ISC (https://github.com/nagisa/rust_libloading) ; `futures-core` MIT OR Apache-2.0 (https://github.com/rust-lang/futures-rs).
- **Dépendances ajoutées avec elles** : aucune nouvelle.
- **PipeWire** (`libpipewire-0.3`, MIT, https://gitlab.freedesktop.org/pipewire/pipewire) : ni livrée ni liée. Celle du système est chargée si elle existe ; les constantes et les structures de son interface sont redéclarées dans `crates/projekt-video/src/screen/portal/`.

## Rhai (scripts du nœud Script)

- **Composant** : crates `rhai` et `rhai_codegen`, pour le nœud « Script » (`channels.script`) : langage de script embarqué, en Rust pur.
- **Version** : `rhai` 1.27.0, `rhai_codegen` 3.3.0.
- **Licence** : MIT OR Apache-2.0 (https://github.com/rhaiscript/rhai).
- **Dépendances ajoutées avec elles** : `thin-vec`, `const-random` et `const-random-macro` (MIT OR Apache-2.0), `tiny-keccak` (CC0-1.0), et `smartstring` (MPL-2.0+, https://github.com/bodil/smartstring), utilisée sans modification : ses sources restent disponibles sur crates.io.

## qrcode (QR codes du calibrage par téléphone)

- **Composant** : crate `qrcode`, encodeur de QR codes en Rust pur, sans son rendu d'images (`default-features = false`).
- **Version** : 0.15.0.
- **Licence** : MIT OR Apache-2.0, © 2016 kennytm (https://github.com/kennytm/qrcode-rust).
- **Dépendances ajoutées avec elle** : aucune.
