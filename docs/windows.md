# Projekt sous Windows x64

## Construire le paquet (depuis Linux)

```
npm install
npm run dist:win
```

Le script `scripts/build-windows.sh` récupère les binaires Windows de sharp
(`@img/sharp-win32-x64`), lance `electron-vite build` puis `electron-builder`.
Le résultat est dans `release/` : un installeur NSIS `Projekt-Setup-<version>-x64.exe`
et une archive portable `Projekt-<version>-win-x64.zip`. Si NSIS ne peut pas être
construit sous Linux, le script se rabat sur l'archive zip seule.

Prérequis de construction : accès au registre npm et au téléchargement d'Electron
pour Windows (mis en cache dans `~/.cache/electron`), et wine pour NSIS.

## Installation

- Installeur : lancer le `.exe`, choisir le dossier, puis démarrer Projekt depuis le menu Démarrer.
- Archive portable : extraire le zip où l'on veut et lancer `Projekt.exe`.

Le paquet n'est pas signé : SmartScreen peut afficher un avertissement
(Informations complémentaires, puis Exécuter quand même).

## Pare-feu

Projekt écoute uniquement en local ; aucune ouverture vers l'extérieur n'est nécessaire.

- UDP 47810 (local) : réception de Projekt Link, le plugin dans Ableton.
- TCP 47800 (WebSocket, local) : pont MCP pour piloter l'app depuis une IA.

Si Windows propose d'autoriser Projekt sur les réseaux, un accès réseau privé suffit.
Avec un pare-feu tiers, autoriser le trafic de boucle locale (127.0.0.1) sur ces ports.

## Données

Tout est stocké dans `%APPDATA%\Projekt` : scène courante (`current-scene.json`),
feuilles exportées (`feuilles\`), effets personnalisés (`effets\`).
La variable d'environnement `PROJEKT_USER_DATA` permet de changer ce dossier.

## Limites connues

- La segmentation SAM (`@huggingface/transformers`, onnxruntime) n'est pas incluse
  dans le paquet Windows : cette fonction est indisponible, le reste fonctionne.
- Paquet non signé, pas de mise à jour automatique.
- Seul Windows x64 est construit (pas d'ARM).
- Le démarrage sous wine n'est pas garanti ; la référence est un vrai Windows.
