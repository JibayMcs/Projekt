# Modèles du suivi des mains

Modèles embarqués dans le moteur (`include_bytes!`, voir `src/hand_models.rs`) pour le nœud `channels.hand_tracking`. Licences et attributions : `THIRD_PARTY.md` à la racine du dépôt.

| Fichier | Rôle | Origine |
| --- | --- | --- |
| `palm_detection_mediapipe_2023feb.onnx` | détection des paumes (entrée 192 x 192) | MediaPipe Hands (Google), conversion ONNX de l'OpenCV Zoo, **modifiée** (voir plus bas) |
| `handpose_estimation_mediapipe_2023feb.onnx` | 21 points de la main (entrée 224 x 224) | MediaPipe Hands (Google), conversion ONNX de l'OpenCV Zoo, inchangée |
| `LICENSE-APACHE-2.0` | licence Apache 2.0 des deux modèles | dépôt de l'OpenCV Zoo |
| `testdata/hand_peace.jpg` | photo des tests (main levée, signe V) | « Proclaim peace », Patrick Fore (Unsplash), CC0, via Wikimedia Commons |

## Sources

- Détection des paumes : https://huggingface.co/opencv/palm_detection_mediapipe (fichier `palm_detection_mediapipe_2023feb.onnx`, SHA-256 d'origine `78ff51c38496b7fc8b8ebdb6cc8c1abb02fa6c38427c6848254cdaba57fcce7c`).
- Points de la main : https://huggingface.co/opencv/handpose_estimation_mediapipe (fichier `handpose_estimation_mediapipe_2023feb.onnx`, SHA-256 `db0898ae717b76b075d9bf563af315b29562e11f8df5027a1ef07b02bef6d81c`).
- Les deux sont des conversions (tf2onnx puis onnx-simplifier, par l'OpenCV Zoo) des modèles TFLite de MediaPipe Hands, publiés par Google sous licence Apache 2.0.
- Photo : https://commons.wikimedia.org/wiki/File:Proclaim_peace_(Unsplash).jpg (vignette de 500 x 333 pixels).

## Modification du détecteur de paumes

Avis de modification (licence Apache 2.0, section 4b) : le fichier `palm_detection_mediapipe_2023feb.onnx` a été modifié pour Projekt le 4 décembre 2026. Ses deux nœuds `Resize` (`Resize__235` et `Resize__264`) recevaient une entrée `scales` vide et une entrée `sizes` (doublement de 6 x 6 vers 12 x 12, puis de 12 x 12 vers 24 x 24) ; tract lit alors l'entrée vide comme « pas de mise à l'échelle » et le calcul échoue. Ils reçoivent désormais l'entrée `scales` équivalente `[1, 1, 2, 2]`, sans `sizes`. Le calcul du modèle est identique ; rien d'autre n'a changé.

Pour refaire la modification (Python avec le paquet `onnx`) :

```python
import onnx, numpy as np
from onnx import numpy_helper
m = onnx.load("palm_detection_mediapipe_2023feb.onnx")
for n in m.graph.node:
    if n.op_type == "Resize" and len(n.input) == 4:
        name = n.name + "_scales"
        m.graph.initializer.append(numpy_helper.from_array(np.array([1, 1, 2, 2], np.float32), name))
        del n.input[3]
        n.input[2] = name
onnx.save(m, "palm_detection_mediapipe_2023feb.onnx")
```
