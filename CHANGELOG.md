# Journal des modifications

Format : une section `## [X.Y.Z] - AAAA-MM-JJ` par version. Le script `scripts/release.sh`
refuse de publier une version sans section ici, et la CI reprend cette section comme notes
de la release.

## [0.3.1] - 2026-12-01

Première version publiée sur https://projekt.jibaymcs.fr.

### Nouveautés
- Mises à jour automatiques : Projekt vérifie au démarrage s'il existe une nouvelle version
  (désactivable dans le menu Aide), la télécharge, contrôle son empreinte et sa signature,
  remplace ses fichiers et redémarre sur le même projet. « Rechercher des mises à jour » dans
  le menu Aide, et `--version`.
- Documentation en ligne : bien démarrer, musique et Ableton, Claude et MCP, référence des
  nœuds générée depuis l'application, une documentation par version.
- `projekt --catalogue-json` : catalogue de tous les types de nœuds en JSON.
- Releases construites et signées par la CI : Windows (avec le dossier Claude et Projekt
  Link) et Linux (lanceur `projekt.sh`, ffmpeg LGPL fourni).

## [0.3.0] - 2026-11-29

Premier état publié de la v3 (réécriture complète en Rust natif).

### Nouveautés
- Audio : capter le son joué vers n'importe quelle sortie, y compris une carte son externe.
- Analyse audio : `audio.analyse` accepte une source Fichier (lecture, boucle, muet), sans Ableton.
- Interface : choisir clairement ce qu'on écoute (sortie système, périphérique ou fichier).
- Serveur MCP intégré à l'application : lecture des Canaux, capture de n'importe quel nœud,
  annulation sûre, enregistrement, nouveaux outils.
- Paquet Windows (compilation croisée depuis Linux, ffmpeg LGPL en DLL séparées), guide
  Claude Desktop, installateur PowerShell du MCP et skill `projekt-vj`.
- Nœuds : scène 3D (rendu, matériaux, lumières, caméra), géométries 3D (primitives,
  instances, glTF), particules GPU, déplacement, relief et lidar, incrustation, contours,
  couleurs, datamoshing, lecture vidéo (UHD, 10 bits, ProRes, vecteurs de mouvement).
- Coût GPU réel, total et par nœud ; effets indépendants de la cadence et limite de cadence.
- Refonte de l'interface : zoom net et fluide, éditeur à 60 i/s, nouveau design des nœuds,
  rangement automatique, modes d'aperçu et pause de l'animation.
- Exemples : système solaire en 3D avec lecteur audio, Deus Ex Solaris (dont une version
  pilotée en direct par Ableton via Projekt Link).

### Corrections
- Relecture : carte son externe et source fichier.
- Relecture : performance GPU, netteté et fluidité de l'éditeur, corrections MCP.
