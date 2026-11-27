# Projekt v3 sous Windows

Compilation croisée de `projekt` (crate `projekt-app`) depuis Linux, vers `x86_64-pc-windows-gnu`,
et essais sous Wine. La cible live est un portable Windows : ce document dit ce qui est
vérifié et ce qui reste à vérifier sur une vraie machine.

## Compiler

Prérequis sous Linux :

- la cible rustup `x86_64-pc-windows-gnu` (`rustup target add x86_64-pc-windows-gnu`) ;
- mingw-w64 (`x86_64-w64-mingw32-gcc`, `x86_64-w64-mingw32-objdump`).

```sh
bash scripts/build-windows.sh
```

Le script :

1. lance `cargo build --release -p projekt-app --bin projekt --target x86_64-pc-windows-gnu`
   avec `-C target-feature=+crt-static -C link-arg=-static-libgcc -C link-arg=-static`
   (même méthode que `plugins/projekt-link/build-windows.sh`) : libgcc, libstdc++ et winpthread
   sont liés statiquement, aucune DLL mingw n'est à livrer ;
2. vérifie les DLL importées par `projekt.exe` (`objdump -p`) contre une liste blanche de DLL
   système Windows, et échoue si une DLL inconnue apparaît ;
3. assemble `dist/windows/Projekt/` : `projekt.exe`, `examples/v3/` et `README.txt`.

`dist/` est ignoré par git. Le chemin de sortie est `dist/windows/Projekt/projekt.exe`.

### Dépendances du .exe

Le `projekt.exe` produit n'importe que des DLL système (kernel32, user32, gdi32, advapi32, ntdll,
ole32, oleaut32, combase, dxgi, dwmapi, opengl32, setupapi, shell32, bcryptprimitives, msvcrt,
api-ms-win-*, etc.). Le backend Vulkan (`vulkan-1.dll`) et `d3dcompiler_47.dll` ne sont pas
importés : ils sont chargés à l'exécution, depuis le pilote GPU.

La liste blanche du script a dû recevoir `combase.dll` (DLL système, interface COM) lors du premier
essai. Aucune DLL MinGW (`libgcc_s_seh-1.dll`, `libstdc++-6.dll`, `libwinpthread-1.dll`) n'apparaît.

### Choix de la cible

La cible `x86_64-pc-windows-gnu` compile et lie sans problème wgpu 30 ni eframe 0.37. La cible
`x86_64-pc-windows-msvc` (avec cargo-xwin) n'a donc pas été nécessaire, et n'a pas été essayée.

## Modifications du code

Aucune modification de `crates/` n'a été nécessaire pour la compilation Windows. Le mode `--info`
et le mode `--snapshot` existaient déjà, et le choix du backend passe déjà par `PROJEKT_BACKEND`
(`crates/projekt-app/src/gpu.rs`).

## Essais sous Wine

Environnement : Wine 9.0 (Ubuntu), préfixe dédié `WINEPREFIX=~/.wine-projekt` (le préfixe
`~/.wine-ableton` n'a pas été touché). GPU hôte : NVIDIA GeForce RTX 4070 Laptop (pilote 595.99.02).

Commandes exécutées depuis `dist/windows/Projekt/` :

```sh
export WINEPREFIX=$HOME/.wine-projekt WINEDEBUG=-all
wine projekt.exe --info
wine projekt.exe --snapshot examples\v3\demo.projekt sortie.png
PROJEKT_BACKEND=dx12 wine projekt.exe --info
PROJEKT_BACKEND=dx12 wine projekt.exe --snapshot examples\v3\demo.projekt sortie.png
```

| Essai | Backend | Résultat |
| --- | --- | --- |
| `--info` | Vulkan (par défaut) | OK : `NVIDIA GeForce RTX 4070 Laptop GPU`, type `DiscreteGpu`, backend `Vulkan`, pilote 595.99.02 |
| `--snapshot demo.projekt` | Vulkan (par défaut) | OK : `sortie.png` écrit en 1280x720, rendu vérifié à l'œil (dégradé d'anneaux bleu et orange, pas d'image vide) |
| `--info` | DX12 (`PROJEKT_BACKEND=dx12`) | ÉCHEC : `création du périphérique GPU impossible : Parent device is lost` |
| `--snapshot` | DX12 (`PROJEKT_BACKEND=dx12`) | ÉCHEC, même erreur, pas de PNG |

Lecture de l'échec DX12 : sous Wine, DX12 passe par vkd3d-proton, qui s'appuie sur Vulkan. La perte
du périphérique parent indique une incompatibilité entre vkd3d et le pilote NVIDIA sous Wine 9.0 :
ce n'est pas un défaut du code Projekt, puisque Vulkan réussit avec le même binaire. Le backend
Vulkan est donc le seul validé sous Wine.

Cet essai ne dit rien de DX12 natif sur Windows : il faut le tester sur un vrai PC (voir ci-dessous).

## Reste à tester sur un vrai PC Windows

- **DX12 natif** : `PROJEKT_BACKEND=dx12 projekt.exe --info` et `--snapshot` sur un PC réel, avec
  le pilote GPU du constructeur.
- **Vulkan natif** : même chose avec `PROJEKT_BACKEND=vulkan` (le `vulkan-1.dll` vient du pilote,
  qui doit l'installer dans System32).
- **Choix du GPU dédié sur un portable à deux GPU** (iGPU Intel/AMD + dGPU NVIDIA ou AMD) : vérifier
  que `--info` annonce le GPU dédié. `configuration_eframe` et `creer_headless` demandent
  `PowerPreference::HighPerformance`, mais Windows peut aussi imposer le GPU par défaut dans
  Paramètres > Système > Affichage > Graphiques. À confirmer sur la machine réelle.
- **Interface eframe** : lancement de `projekt.exe` sans argument, redimensionnement, DPI à 125 %
  et 150 %.
- **Plein écran sur le projecteur** : sortie plein écran sur un second écran, résolution et
  fréquence du projecteur, changement de moniteur à chaud.
- **Vidéo** : décodage matériel (voir `docs/video-v3.md`) avec D3D11VA sous Windows, non testé ici.
- **Antivirus et SmartScreen** : le binaire n'est pas signé, Windows Defender peut le bloquer au
  premier lancement.

## Arborescence livrée

```
dist/windows/Projekt/
  projekt.exe
  README.txt
  examples/v3/demo.projekt
```
