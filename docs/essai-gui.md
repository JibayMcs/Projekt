# Banc d'essai visuel de l'éditeur

`scripts/essai-gui.sh` lance Projekt sous un serveur X privé (Xvfb), joue un scénario avec
xdotool et enregistre une capture PNG après chaque étape. Il sert à vérifier l'éditeur de nœuds
sans toucher à l'écran de l'utilisateur ni à sa session réelle.

## Utilisation

```sh
sh scripts/essai-gui.sh scripts/essai-gui/composant.essai
sh scripts/essai-gui.sh scripts/essai-gui/zoom.essai /tmp/zoom
```

Le second argument est le dossier de sortie (par défaut `target/essai-gui/<nom du scénario>`).
Il reçoit :

- une capture par étape, `NN-<étape>.png` (`00-initial.png` avant la première action) ;
- `rapport.txt` : une ligne par étape, avec les nœuds relevés et les échecs ;
- `projekt.log` : la sortie de Projekt.

Le script se termine par le code 0 si toutes les vérifications passent, 1 sinon, 2 si
l'environnement ou le scénario est incorrect. Les captures sont prises même après un échec, pour
diagnostiquer.

### Prérequis

- `xvfb-run` et `xdotool` (paquets `xvfb` et `xdotool`), `import` (ImageMagick), `python3`.
- Le binaire : `cargo build --release -p projekt-app`. Le script cherche
  `$CARGO_TARGET_DIR/release/projekt`, puis `target/release/projekt`. `PROJEKT_BIN` le remplace.

## Sécurité

- Le script se relance lui-même sous `xvfb-run -a -s "-screen 0 1600x900x24"` : la fenêtre
  s'ouvre sur un serveur X privé, jamais sur l'écran courant. `WAYLAND_DISPLAY` est retiré et
  `WINIT_UNIX_BACKEND=x11` impose X11.
- Le scénario travaille sur une **copie** du dossier du projet (dans un dossier temporaire). Le
  projet d'origine n'est jamais modifié.
- L'enregistrement automatique (autosave) écrit dans le dossier temporaire : `XDG_CONFIG_HOME`,
  `XDG_DATA_HOME` et `XDG_CACHE_HOME` pointent vers `$TMPDIR`. La session réelle de l'utilisateur
  (`~/.config/projekt/autosave.projekt`) n'est pas touchée.
- `PROJEKT_MCP=0` et `--sans-mcp` : aucun serveur MCP n'est démarré.
- Le dossier temporaire est supprimé à la fin, y compris après une interruption.

## Format du scénario

Un fichier texte, une action par ligne. Les lignes vides et celles commençant par `#` sont
ignorées. La première action doit être la directive `projet` (chemin relatif à la racine du dépôt).
Les noms de nœuds s'écrivent en clair, espaces et parenthèses compris.

| Action | Effet |
| --- | --- |
| `projet <chemin>` | Projet ouvert (copié dans le dossier temporaire). Obligatoire, en premier |
| `attendre <secondes>` | Pause |
| `deplacer <x> <y>` | Déplace la souris (coordonnées dans la fenêtre, en pixels) |
| `clic <x> <y>` / `double-clic <x> <y>` | Clic gauche, simple ou double |
| `clic-noeud <nom>` / `double-clic-noeud <nom>` | Idem, au centre de l'en-tête du nœud |
| `molette <x> <y> <n>` | Ctrl+molette à `x,y`, `n` crans (positif : zoom avant, négatif : arrière) |
| `zoomer-noeud <nom> \| <facteur>` | Zoome (ou dézoome si facteur < 1) sur le nœud, à la molette, jusqu'à ce que sa largeur atteigne `facteur` fois sa largeur au début de l'étape. Limite : 40 crans |
| `touche <combinaison>` | Touche ou combinaison xdotool (`ctrl+a`, `Home`, `F`) |
| `attendre-noeud <nom>` | Attend (20 s au plus) que le nœud soit relevé dans l'éditeur |
| `verifier-noeud <nom>` | Échec si le nœud est absent de l'éditeur ou hors de sa zone visible. Sinon, note sa position et sa largeur |

Le zoom de l'éditeur se fait à la molette avec Ctrl (sans Ctrl, la molette fait défiler la vue).
Le script donne le focus clavier à la fenêtre d'essai, faute de gestionnaire de fenêtres.

### Variables du script

| Variable | Défaut | Rôle |
| --- | --- | --- |
| `PROJEKT_BIN` | `$CARGO_TARGET_DIR/release/projekt` | Binaire à lancer |
| `PROJEKT_ESSAI_PAUSE` | `0.6` | Pause (s) après chaque action, avant la capture |
| `PROJEKT_ESSAI_DELAI` | `20` | Délai (s) d'attente de la fenêtre, des positions et d'un nœud |

## Aides d'essai de l'application

Les aides sont dans `crates/projekt-app/src/essai.rs`. Elles ne sont actives que si la variable
`PROJEKT_ESSAI` vaut `1`. Sans elle, rien n'est écrit et l'éditeur se comporte comme d'habitude.

- `PROJEKT_ESSAI=1` : active les aides.
- `PROJEKT_ESSAI_POSITIONS=<fichier>` : fichier JSON réécrit (écriture atomique) à chaque image
  où son contenu change, pendant que l'onglet Éditeur est affiché :

```json
{
  "echelle": 1.0,
  "zone": { "x": 8.0, "y": 56.0, "largeur": 1144.0, "hauteur": 771.0 },
  "noeuds": [
    { "id": 5, "nom": "Bruit de repli", "rect": { "x": 40.0, "y": 240.0, "largeur": 84.0, "hauteur": 18.0 } }
  ]
}
```

Les rectangles sont en points egui, relatifs à la fenêtre (`echelle` donne les pixels par point).
`noeuds` ne liste que les nœuds du niveau affiché (le composant courant). `rect` est la barre de
titre du nœud : c'est elle qui sert de cible aux actions `…-noeud`.

Pour lister les nœuds relevés à la main : `python3 -I scripts/essai-gui/noeud.py <fichier>`.

## Scénarios fournis

Tous les scénarios utilisent `examples/v3/soleil.projekt`.

- `scripts/essai-gui/composant.essai` : entre dans le composant « Source (Soleil ou repli) » par
  un double-clic sur son en-tête, puis vérifie que ses nœuds (Bruit de repli, Repli orangé,
  Soleil (vidéo), Vidéo sur le repli, mouvement) sont visibles dans l'éditeur. C'est la
  régression de l'éditeur noir, corrigée par 3e8d809. Le fil d'Ariane affiche « Projet › Source
  (Soleil ou repli) ». Le nœud « Soleil (vidéo) » porte une erreur ffmpeg (« No such file ») :
  c'est normal, le dossier `examples/v3/media/` n'est pas dans le dépôt.
- `scripts/essai-gui/zoom.essai` : zoom x3 sur le nœud « Soleil en relief 3D » (largeur mesurée
  x3,3 après 3 crans).
- `scripts/essai-gui/dezoom.essai` : zoom x3, puis dézoom jusqu'à environ la taille d'origine
  (x0,3 par rapport au zoom précédent).

Exemple de sortie du scénario composant : `target/essai-gui/composant/09-verifier-noeud-mouvement.png`
montre le composant ouvert avec ses nœuds.

## Limites

- Le zoom se mesure sur la largeur de la barre de titre : la mesure est fiable pour comparer deux
  instants, pas pour une valeur de zoom absolue.
- Les captures couvrent tout l'écran Xvfb (1600x900), la fenêtre de Projekt occupe 1400x860 en haut
  à gauche.
- Le rendu passe par le GPU de la machine (Vulkan) si le pilote est disponible sous Xvfb, sinon
  par le logiciel. Les résultats de rendu peuvent différer d'une machine à l'autre.
