# Journal des modifications

Format : une section `## [X.Y.Z] - AAAA-MM-JJ` par version. Le script `scripts/release.sh`
refuse de publier une version sans section ici, et la CI reprend cette section comme notes
de la release.

## [0.16.0] - 2026-12-31

Cette version apporte le mapping par surfaces, le calibrage avec un téléphone ou une caméra, le calage 3D d'un projecteur et la profondeur estimée par IA, ainsi que les expressions sur les réglages, les simulations et les particules 3D sur la carte graphique, de nouvelles sources d'images, et corrige les cas où un projet, une scène ou un export pouvait être perdu.

### Nouveautés
- **Surfaces** : un seul nœud porte toutes les surfaces de mapping d'une sortie (quadrilatères, triangles, ellipses, polygones, grilles), chacune avec sa source, sa région, son opacité, son bord adouci et son mode de fusion. Elles s'éditent à la souris, avec aimantation, et une disposition de départ crée les fenêtres d'une façade.
- **Calibrer avec une caméra** (menu Projection) : Projekt projette des motifs, filmés par un téléphone (QR code, sans application à installer, aussi par câble USB ou point d'accès), une webcam ou un fichier vidéo, et mesure où tombe chaque pixel du projecteur. La projection clignote : un avertissement le dit avant de la lancer.
- **Surfaces sur la photo** : après la mesure, posez les surfaces sur la photo de la façade, avec des propositions à vérifier, et replacez-les si le projecteur a bougé.
- **Redresser l'image** : l'image paraît droite depuis l'endroit de la caméra, avec un ou plusieurs projecteurs, fondus compris.
- **Calage 3D** : le nœud **Projecteur calé** retrouve la position et l'optique d'un projecteur à partir de points d'un modèle 3D, placés à la souris ou cliqués sur la photo. Les caméras 3D ont un décalage d'optique (`shift_x`, `shift_y`).
- **Profondeur par IA** : un nœud estime une profondeur **relative** (pas en mètres) d'une caméra ou d'une vidéo en direct (11 à 13 par seconde sur un portable RTX 4070), et **Calculer la profondeur** l'écrit pour un fichier. Le modèle est téléchargé à la demande, après votre accord.
- Le calibrage et le calage 3D n'ont été vérifiés qu'en simulation : pas encore avec un vrai projecteur, un vrai téléphone ni sous Windows.
- **Expressions** : un réglage peut être calculé par une formule (icône de lien, **Calculer par une expression**, ou `=` dans un champ numérique) à partir du temps, du tempo d'Ableton, des canaux d'un autre nœud ou des cellules d'un tableau, avec complétion et erreurs signalées sous le champ. Claude peut aussi les poser par MCP.
- **Tableau** : un nœud lit un CSV ou un TSV, saisi ou dans un fichier, publie les colonnes numériques en canaux et fournit des textes aux expressions.
- **Compute** : un nœud exécute un shader compute WGSL avec une mémoire conservée d'une image à l'autre.
- **Fluide** et **Réaction-diffusion** : deux simulations sur la carte graphique, pour la fumée, l'encre et les motifs vivants.
- **Particules 3D** : jusqu'à un million de particules, avec **Force de particules** et **Collision de particules** (dont une force écrite en WGSL), rendues en points, sprites, traits ou maillages, avec ombres pour les maillages et tri des sprites transparents.
- **Calques Photoshop** : un nœud lit un fichier PSD et sort l'image fusionnée, un calque ou un groupe, rechargé à chaque enregistrement.
- **Caméra de profondeur** et **Points de profondeur** : profondeur **simulée** ou rejouée depuis un enregistrement, en texture et en nuage de points. Aucun capteur réel n'est pris en charge.
- **Capture d'écran sous Wayland** (source `portal`) par la fenêtre de partage du système. Elle n'a pas encore été essayée sur une vraie session Wayland.
- **Anticrénelage** (FXAA) et **Points en texture** : adoucir les bords, et lire les points d'une géométrie dans un shader.
- **Shaders protégés** : une boucle infinie s'arrête après un budget d'itérations et le nœud avertit, au lieu de figer la carte graphique.
- **Caler à la souris** : les nœuds Coin 4 points, Grille de déformation, Masque dessiné et Fondu de bord ont un bouton **Caler à la souris** dans leurs paramètres. Il lance le mode mapping sur la sortie reliée au nœud.

### Corrections
- **Fermer Projekt** avec des modifications non enregistrées pose maintenant la question : Enregistrer, Ne pas enregistrer ou Annuler. Elle nomme le projet et la scène concernés, et la fenêtre reste ouverte si l'enregistrement échoue.
- **Ce que vous êtes en train de taper** (code, note, nom de nœud) est pris en compte avant d'enregistrer, de fermer ou de changer de projet.
- **Notes et cadres** : fermer la fenêtre de modification par la croix ou Échap garde votre texte. Ctrl+Z revient en arrière, **Annuler** abandonne.
- **Après un arrêt brutal**, le travail non enregistré est rechargé et signalé comme tel, sans toucher à votre fichier. Le travail d'un autre projet ou d'une seconde fenêtre est mis de côté et proposé à la reprise.
- **Scènes** : leurs modifications sont copiées à part et proposées à la reprise après un arrêt brutal. Une scène ne peut plus écraser le projet principal, et une scène demandée par un projet n'arrive plus dans le suivant.
- **Plusieurs fenêtres de Projekt** ne s'écrasent plus leur copie automatique.
- **Explorateur de fichiers** : un chemin choisi après un changement de projet n'est plus utilisé.
- **Export** : une vidéo existante n'est remplacée qu'après confirmation dans la fenêtre, et seulement quand le nouvel export est complet. Une nouvelle séquence d'images va dans un nouveau dossier au lieu de se mélanger à l'ancienne. Un export annulé ou en échec ne supprime plus rien d'existant.
- **Enregistrement en direct** : deux enregistrements lancés dans la même seconde ne s'écrasent plus. « Enregistré » s'affiche une fois le fichier vraiment terminé, une erreur est signalée, et quitter Projekt ferme d'abord les fichiers.

## [0.15.0] - 2026-12-19

Cette version prépare Projekt pour la scène : vidéo-mapping sur la fenêtre de sortie, apprentissage MIDI, panneaux de contrôle et vue de performance. L'interface a aussi été revue de bout en bout.

### Nouveautés
- **Mode mapping** : touche M dans la fenêtre de sortie (ou bouton de la visionneuse) pour caler l'image directement sur la projection. Il cible les nœuds Coin 4 points, Grille de déformation, Masque dessiné et Fondu de bord en amont de la sortie ; Tab change de cible, les flèches déplacent d'un pixel (Maj : un dixième), G affiche une mire, Ctrl+Z annule, Échap quitte. Les poignées n'apparaissent ni dans le rendu, ni en NDI, ni en Spout, ni à l'export.
- **Assistant multi-projecteurs** (clic droit sur une texture) : de 2 à 8 projecteurs côte à côte ou empilés, avec recouvrement réglable ; crée en une seule annulation un composant avec, par projecteur, découpe, fondu, calage et sortie écran.
- **Nouveaux nœuds** : **Fondu de bord** (raccord doux entre deux projecteurs, courbe, gamma, relèvement du noir), **Masque dessiné** (contour de points, polygone ou courbe, bord adouci, inversion) et **Grille de déformation** (grille de 2 à 17 colonnes et lignes, linéaire ou lisse).
- **Apprendre MIDI** : clic droit sur l'icône de lien d'un réglage, puis bougez un fader ou un potard de votre contrôleur : le réglage le suit. Projekt crée ou réutilise un nœud Entrée MIDI par appareil, et un seul Ctrl+Z annule. Une couleur s'apprend composante par composante.
- **Panneaux de contrôle** (Vue > Panneaux) : faders, potards, boutons, interrupteurs, pads XY, pads de presets, GO et cue précédent, texte. Mode édition pour construire, mode jeu pour jouer ; les pads de presets et les boutons de cues s'apprennent aussi en MIDI. Clic droit sur un réglage : **Ajouter au panneau**.
- **Vue de performance** (F10) : les panneaux en plein écran, une barre avec cue courante et suivante, GO et Retour, noir en fondu, choix de la sortie et indicateurs (MIDI, Ableton, GPU, cadence), et un aperçu de la sortie repliable. La structure du projet est verrouillée pendant le concert. Sans panneau, la vue propose d'en créer un à partir de vos presets et cues. Raccourcis : Espace (GO), Retour arrière, 1 à 9 (presets), B (noir).

### Améliorations
- **Interface revue** : marges, bordures, alignements et libellés harmonisés dans toutes les fenêtres, menus et panneaux, vérifiés par un banc d'audit automatique à deux tailles d'écran.
- **Liaison à un canal** : une icône de lien au bout de chaque réglage remplace le bouton « Lier à un canal ». Son menu choisit la source et le canal, puis règle échelle, décalage et bornes. L'état lié s'affiche en vert sous le nom du réglage. Un câble Canaux lâché sur une couleur demande quelle composante lier.
- **Menus** : raccourcis clavier alignés à droite, nouveau menu **Projection**.
- **Barre d'outils** : état de la liaison Ableton (en attente, connecté avec le tempo, port occupé, indisponible).
- **Barre d'état** : un indicateur « N nœuds en erreur » mène d'un clic au nœud fautif.
- **Panneau de paramètres** : épingle et **Exposer sur le composant** deviennent des icônes au bout des lignes.
- Guide : nouvelle page **Jouer en live**, page **Projection** réécrite en guide du vidéo-mapping, pages Interface, Nœuds et liens et Shader mises à jour pour la nouvelle interface.

## [0.14.0] - 2026-12-11

Projekt parle maintenant anglais : l'interface, le plugin Projekt Link, le guide et les notes de version existent en français et en anglais.

### Nouveautés
- **Interface en anglais** : au premier lancement, Projekt s'affiche en français si votre système est en français, sinon en anglais. Le menu **Aide > Langue** propose **Automatique (système)**, **Français** ou **English** ; le choix s'applique au redémarrage.
- **Ligne de commande** : `--lang fr` ou `--lang en` (et la variable `PROJEKT_LANG`) forcent la langue d'un lancement, y compris pour `--help`, `--snapshot` et `--catalog-json`.
- **Plugin Projekt Link** : ses fenêtres suivent la langue du système.
- **Documentation en anglais** : tout le guide, les pages Musique, Claude et MCP, Contribuer, la référence des nœuds, les téléchargements et les nouveautés existent sous `/en/`, avec un sélecteur de langue dans la barre du haut. Les adresses françaises ne changent pas.
- **Notes de version bilingues** : la page Nouveautés existe dans les deux langues, la release GitHub donne les notes en anglais puis en français, et le bandeau de mise à jour les affiche dans la langue de l'interface, avec le lien vers la bonne page.

### Améliorations
- Site : un lien vers le dépôt GitHub, avec son nombre d'étoiles, dans la barre du haut de la documentation et de l'accueil.

## [0.13.0] - 2026-12-11

Cette version simplifie le câblage : les types qui se convertissent se relient tout seuls, les ports compatibles s'allument pendant le glisser, et un câble Canaux lâché sur un réglage le lie au canal.

### Nouveautés
- **Convertisseurs automatiques** : relier une sortie Texture à une entrée Canaux (ou l'inverse), ou une sortie Géométrie à une entrée Texture, insère tout seul le nœud qui convertit (Texture vers canaux, Canaux vers texture, Rendu 3D), et se défait d'un seul Ctrl+Z. Les autres paires restent refusées, avec un message qui indique quoi faire à la place.
- **Ports surlignés** : pendant le glisser d'un fil, les ports qui peuvent le recevoir (convertisseurs compris) restent vifs, les autres s'estompent.
- **Liaison par câble** : lâcher un câble Canaux sur un réglage du panneau de paramètres le lie au canal. Si la source a plusieurs canaux, un menu **Canal à lier** demande lequel choisir.

### Améliorations
- **Infobulles des ports** : survoler un port indique son type, et les convertisseurs qu'il déclenche si on y relie un fil.
- **Messages de refus** : un fil refusé nomme les types en français (Texture, Canaux, Géométrie, Valeur) au lieu de leur nom interne, et propose la solution.
- Guide : la page Nœuds et liens décrit les conversions automatiques, les refus, les ports surlignés, les infobulles et la liaison par câble.

## [0.12.0] - 2026-12-08

Cette version permet de placer la caméra 3D en se déplaçant dans la scène, et remplace la saisie des chemins par l'explorateur de fichiers du système.

### Nouveautés
- **Fenêtre Cadrage** : placez la caméra d'un Rendu 3D, d'un Relief 3D, d'un Lidar ou d'une Caméra 3D en vous déplaçant dans la scène. Un guizmo en haut à droite de la vue (boule des axes, regard, déplacement, zoom, roulis) se manipule à la souris. En vol (un clic gauche capture le curseur, Échap pour sortir ; Z Q S D, Espace et Maj pour monter et descendre, A / E pour le roulis), le déplacement part lentement puis accélère, la molette règle la vitesse et Ctrl ralentit. En orbite (clic molette ou Alt + clic gauche, Maj pour le panoramique, molette pour le zoom), F recentre sur l'origine. Un geste complet s'annule d'un seul Ctrl+Z.
- **Points de vue** : enregistrez la position de la caméra sous un nom, puis revenez-y avec un fondu réglable (0 : instantané).
- **Images clés de la Caméra 3D** : posez la caméra à plusieurs moments du projet pour l'animer. Tant qu'aucune clé n'est posée, la navigation n'est qu'un aperçu.
- **Roulis de la Caméra 3D** : nouveau canal `roll` pour incliner l'horizon, modulable ou animable comme les autres réglages.
- **Scènes Ableton** : la fenêtre des slots liste les scènes (fichiers `.projekt`) avec un bouton **Parcourir…** pour chacune.
- **Projekt Link Master** : bouton **Parcourir…** pour indiquer l'exécutable de Projekt, utilisé par le bouton **Lancer Projekt**.
- **Explorateur de fichiers du système** : chaque chemin de fichier ou de dossier a un bouton **Parcourir…** (polices, dossier d'enregistrement, fichier de sous-titres, fichiers audio, fichier de sortie de l'export). **Fichier > Ouvrir**, **Enregistrer sous** et l'import d'un composant utilisent aussi l'explorateur. Sous Linux, il faut xdg-desktop-portal ou zenity ; sans l'un des deux, le chemin se saisit à la main. Un chemin dans le dossier du projet reste relatif.
- **Dépôt sur un nœud** : un fichier déposé sur un nœud qui l'accepte remplit son paramètre de fichier, au lieu de créer un nouveau nœud. Une police déposée sur un nœud Texte est prise en compte.

### Améliorations
- **Réglage fin** : maintenez Maj en faisant glisser un champ numérique pour le régler dix fois plus finement. Un nombre qui n'est pas entier affiche au moins trois décimales.
- Guide : nouvelle page **Caméra 3D et cadrage** ; les pages Interface, Nœuds et liens, Texte et formes, Sous-titres, Enregistrer et exporter, et Ableton Live avec Projekt Link décrivent le bouton **Parcourir…**, le dépôt sur un nœud et le réglage fin.

## [0.11.2] - 2026-12-08

### Corrections
- Nœud **Image** : les fichiers `.exr` compressés en DWAA ou DWAB se lisent, dont les HDRI d'environnement livrés avec Blender.

## [0.11.1] - 2026-12-08

### Corrections
- **Leap Motion** : Projekt ne se ferme plus dès qu'une main apparaît au-dessus du capteur. Testé sur un Leap Motion Controller d'origine avec le service Ultraleap 5.17 sous Linux (95 images par seconde).
- Guide **Mains et gestes** : règle udev à ajouter quand le pilote webcam de Linux réclame le capteur en même temps que le service Ultraleap.

## [0.11.0] - 2026-12-08

Cette version ouvre Projekt au pilotage de spectacle (cues, lumières, manettes, réseau), enrichit la 3D et ajoute des nœuds pour les canaux, les images et la structure des projets. Chaque sujet a sa page dans le guide.

### Spectacle et pilotage
- **Presets et cues** : mémorisez les réglages d'un ensemble de nœuds, rappelez-les avec un fondu et enchaînez-les avec **GO** (menu **Vue**, **Presets et cues**). Le nœud **Cues** permet de les déclencher depuis un contrôleur MIDI ou un canal. Une seule annulation revient à l'état d'avant.
- **Lumières** : le nœud **Sortie DMX** pilote des projecteurs et des LED en Art-Net ou sACN, et **Mapping de pixels** recopie les couleurs de l'image sur des barres ou des matrices.
- **Manette de jeu** : sticks, gâchettes et boutons utilisables comme canaux.
- **Réseau** : **Entrée WebSocket** et **Sortie WebSocket** échangent des valeurs avec un serveur, et **Entrée HTTP** permet de piloter Projekt depuis un téléphone ou un script.
- Assistant (MCP) : il peut créer des presets et jouer la liste de cues.

### 3D
- Nouvelle lumière **Projecteur** (spot) et **ombres portées** pour les lumières directionnelles et les projecteurs, à activer sur la lumière.
- **Éclairage d'environnement** : une image panoramique (y compris `.hdr` et `.exr`) éclaire la scène, s'y reflète et peut servir de ciel. Les matériaux ont un réglage **Métallique**.
- **Dômes et VR** : le Rendu 3D sait produire une image 360, fisheye ou cubemap, et le nœud **Projection 360** convertit une vidéo d'une de ces formes à une autre.

### Images
- **Capture d'écran** : un écran ou une fenêtre en direct comme image (sous Linux, avec une session X11 ; sous Wayland, seulement les applications XWayland).
- **Grille d'images** : jusqu'à 16 images côte à côte.
- **Distorsion de lentille** : redresser une caméra ou préparer l'image d'un vidéoprojecteur.
- **Suivi de blobs** : suivre les zones claires d'une image et en faire des canaux.
- Le nœud **Image** lit les fichiers `.hdr` et `.exr`.

### Canaux
- Nouveaux nœuds **Minuteur**, **Vitesse**, **Inertie**, **Maintien** et **Onde** pour compter, accumuler, retarder, retenir et osciller dans le temps.
- Nouveaux nœuds **Sélection de canaux**, **Renommage de canaux** et **Traîne de canaux** (historique en image, minimum, maximum et moyenne).
- Nœud **Script** : calculer des canaux avec quelques lignes de code Rhai.

### Structure des projets
- **Replicator** : jusqu'à 64 copies d'un composant, chacune avec son numéro, sans les dupliquer dans le fichier.

## [0.10.0] - 2026-12-08

Cette version rend Projekt plus léger pour le processeur, sans changer les images produites. Les chiffres viennent d'un clip réel d'environ 130 nœuds, sur un PC portable avec une RTX 4070 ; ils varient selon le projet et la machine.

### Performances
- Rendu en direct : le temps de calcul processeur de chaque image baisse d'environ 30 % sur ce clip avec tous les aperçus animés, et de plus de 80 % sur une scène de test riche en courbes d'animation. Le temps de calcul de la carte graphique ne change pas.
- Projecteur et aperçus figés : les nœuds de géométrie qui ne bougent pas ne sont plus recalculés à chaque image, et l'aperçu tournant d'une géométrie n'est dessiné que si quelqu'un le regarde. Quand seules les sorties sont calculées, le processeur travaille environ 2,5 fois moins sur ce clip.
- Vidéo : les à-coups dus à l'attente de la vidéo disparaissent en direct, à l'ouverture, aux coupes et aux retours en arrière quand la vidéo est calée sur l'horloge du projet ou sur le transport d'Ableton. Si la nouvelle image n'est pas encore prête, la précédente reste affichée un instant. L'export, lui, attend toujours l'image exacte.
- Éditeur de nœuds : l'interface coûte d'un tiers à deux tiers de moins selon le zoom, surtout sur les grands projets.
- Aperçu d'un nœud demandé par un assistant (MCP) : il ne fige plus l'affichage le temps de récupérer l'image.

### Aperçus
- Mode **Figés** : seules les sorties (projecteur, partages) et les aperçus épinglés sont calculés. Les miniatures des sorties ne bougent plus si elles ne sont pas épinglées, déplacer ou redimensionner un nœud ne rafraîchit plus toutes les miniatures, et `get_errors` (MCP) ne recalcule plus tout le projet.
- Un fichier modifié sur le disque (image, modèle 3D, police, sous-titres) est rechargé en moins d'une demi-seconde.

### Nouveautés
- Mesure des performances : `projekt --bench <projet>` mesure sans fenêtre le temps de calcul d'un projet, pour comparer deux versions ou deux réglages. Le projet n'est que lu.

## [0.9.0] - 2026-12-08

### Nouveautés
- Modèles glTF : **Import glTF** accepte `mesh_filter` (noms de maillages ou de nœuds) et `material_filter` (noms de matériaux) pour ne garder qu'une partie d'un fichier, par exemple l'écran d'un moniteur. Les filtres acceptent plusieurs noms séparés par des virgules et `*` comme joker. La partie gardée garde ses UV, sa texture, sa couleur et sa lumière émise. L'info du nœud liste les noms disponibles.
- Matériau par shader : contrat stable pour les textures, avec `color_tex`, `emission_tex` et `displacement_tex` (vides si leur entrée n'est pas reliée), `tex1` à `tex4`, et la fonction `sample_tex(t, uv)`. Les entrées `color`, `emission` et `displacement` acceptent des textures, et `tex1` à `tex4` des images supplémentaires.
- Rendu 3D : plus de 16 objets, avec une nouvelle entrée `object17`, `object18`... dès que les précédentes sont prises.
- Instances : chaque copie peut avoir sa position (`layout` sur Points, avec une géométrie reliée à `points`), son instant (`time_step`, entrée `times`) et sa valeur (`value`, entrée `values`). Les données des points peuvent les piloter (`point_value`, `point_time`). Le matériau par shader lit le numéro de la copie (`s.instance_index`), son instant (`s.instance_time`) et sa valeur (`s.instance_value`).
- Texture shader (`texture.shader`) : 16 paramètres `p1` à `p16`, 4 entrées (`a`, `b`, `c`, `d`), et les couleurs `c1` et `c2` se lient à un canal composante par composante (R, G, B, A). Les projets existants ne changent pas.
- Déformation d'un maillage (`geometry.deform`) : mode **Onde**, en forme radiale (anneaux qui partent d'un centre) ou plane (sinus le long d'un axe). Il règle la longueur d'onde, la phase, la vitesse, l'amplitude, l'atténuation, un anneau unique (Impulsion) et la direction du déplacement.
- Vidéo (`texture.video`) : lecture à l'envers avec `speed` négatif, mode **Transport d'Ableton** (la vidéo suit la tête de lecture de Live, avec `offset_unit` en secondes ou en mesures), et cache d'images réglable avec `cache_mb` (256 Mo par défaut) pour les allers-retours rapides.
- Maths sur les canaux (`channels.math`) : le paramètre `association` choisit comment associer les canaux de `a` et de `b` : **Par nom** (défaut), **Par position**, ou **Un canal de b pour tous**.
- Export et capture hors ligne (`--export`, `--snapshot`) : `--bpm` fixe le tempo, `--link-slot` simule les canaux d'un plugin Projekt Link FX (un stem ou des valeurs à la main), `--warmup` rejoue les secondes précédentes pour les particules, la rétroaction et les lissages, et `--position` fait jouer les lecteurs audio à partir du temps donné. Ces options sont aussi dans l'outil MCP `snapshot_at`. Voir la page « Enregistrer et exporter la vidéo » du guide.
- **Attention, changement de rendu** : `--snapshot` et `snapshot_at` préchauffent désormais par défaut 4 s (à 30 images par seconde, soit environ 120 évaluations de la scène) les scènes à état (retour, particules, lissage...). Une commande existante sur une telle scène donne donc une image différente et prend plus de temps, sans aucune option ajoutée. Pour retrouver l'ancien rendu, ajouter `--warmup 0` (ou `warmup: 0` dans `snapshot_at`).
- **Attention, changement de rendu** : `--snapshot-position`, `--export --position` et `snapshot_at` ne supposent plus un tempo de 120 BPM. Ils prennent le tempo écrit dans la scène (lecteur audio, horloge, clés, motif), sinon 120. Sur une scène réglée à un autre tempo, une position en temps tombe donc à un autre instant qu'en 0.8.1. Pour retrouver l'ancien instant, passer `--bpm 120` (ou `bpm: 120` dans `snapshot_at`).
- MCP : `get_performance` indique le coût CPU de l'image (`cpu.evaluation_ms`, `cpu.frame_ms`) et de chaque nœud (`cpu.nodes`, avec la moyenne, le maximum et le nombre de recalculs).

### Corrections
- Matériaux : un changement de texture ne réévalue plus toute la géométrie.
- MCP : les chemins relatifs ne sont plus perdus après `open_project`.
- Export avec `--position` : un lecteur audio à vitesse différente de 1 démarre au bon endroit (son point de départ tient compte de sa vitesse). Le son de tels exports change donc par rapport à la 0.8.1.

## [0.8.1] - 2026-12-07

### Nouveautés
- Performance : l'outil MCP `get_performance` et le panneau Performance indiquent une **estimation de la mémoire graphique** utilisée (sorties des nœuds, plans vidéo, tampons 3D, réserve), avec les nœuds qui en prennent le plus.

### Corrections
- Mémoire graphique pleine : Projekt ne se ferme plus. Le nœud concerné passe en erreur (« Mémoire graphique insuffisante ») et les autres continuent d'être rendus.
- Sélecteur : les nœuds branchés uniquement sur ses entrées inactives ne sont plus calculés (une vidéo non sélectionnée n'est plus décodée ni chargée en mémoire graphique). L'entrée choisie s'affiche dès l'image du changement, et l'entrée sortante reste calculée pendant le fondu.

## [0.8.0] - 2026-12-06

### Nouveautés
- Sous-titres : nœud **Sous-titres** (`texture.subtitles`) qui lit un fichier `.srt` ou `.lrc` (paroles synchronisées), affiche la phrase en cours avec le style du nœud Texte (casse, fondu d'entrée et de sortie) et publie des canaux d'événements (`line`, `trigger`, `progress`, `age`, `active`, `count`) pour déclencher d'autres nœuds à chaque phrase. Lecture sur le temps du projet, le transport d'Ableton ou un canal (lecteur audio), avec décalage. Voir la page « Sous-titres et paroles synchronisées » du guide.
- Sous-titres : **éditeur de phrases** ouvert depuis l'inspecteur du nœud Sous-titres (bouton « Éditer les phrases ») pour recaler les paroles à l'oreille : liste avec début, fin et texte éditables, frise où l'on déplace les blocs et tire leurs bords (aimantation sur les temps, zoom), boutons « Début ici » et « Fin ici » à la tête de lecture, décalage de la fin (±10 ms, ±100 ms) et décalage global, **mode tap** pour marquer les phrases en direct pendant la lecture (T : début, Y : fin), annuler/rétablir (Ctrl+Z) et enregistrement dans le fichier `.srt` ou `.lrc` avec sauvegarde `.bak`. Nouvel outil MCP `subtitles` pour lire et recaler les phrases.

## [0.7.0] - 2026-12-06

### Nouveautés
- Nuages de points : **Import nuage de points** (PLY, XYZ/PTS/TXT/CSV, LAS/LAZ), **Import OBJ** texturé (exports Meshroom), **Mesh vers points**, **Décimer des points**, **Recadrer des points** (boîte, sphère, cylindre, plan, bord progressif), **Coloration de points** (unie, dégradé selon la hauteur, la distance ou un axe, texture projetée), **Bruit de points**, **Dispersion de points** et **Balayage lidar**.
- Gaussian splats : **Import Gaussian splats** (.ply, .splat, .spz) avec axe vertical détecté automatiquement et taille normalisée, rendu des splats triés dans le **Rendu 3D**, aperçu du nuage dans le nœud.
- Déformations sur la carte graphique : Bruit, Dispersion et Coloration de points s'appliquent pendant le rendu, sur les points comme sur les splats, sans recalculer le nuage à chaque image. Un nuage d'un million de points animé reste fluide.
- Mains : **Leap Motion** (Ultraleap) et **Suivi des mains** par caméra (IA locale), avec des canaux communs (positions, ouverture, pincement, gestes) et un squelette affichable. Un mode démonstration fonctionne sans capteur.
- MIDI : nœud **Sortie MIDI** (port virtuel ou port existant) pour piloter un logiciel ou un instrument depuis les canaux de Projekt.
- Ableton : nœud **Contrôle Ableton** et plugin Projekt Link Control, pour piloter les paramètres de Live depuis Projekt (association en MIDI Map, cadence et zone morte réglables).
- Image : nœud **Écran CRT** (courbure, lignes de balayage, masque, coins arrondis).

### Changements
- Exemples : seul le projet `demo.projekt` est livré. Les autres exemples sont retirés.

### Corrections
- Points : plus de plantage sur les très gros nuages (le rendu garde un point sur N au-delà de la limite de la carte graphique), et rendu et aperçus des nuages animés environ 3 fois plus rapides.

## [0.6.1] - 2026-12-03

Version de correction.

### Corrections
- En-tête des nœuds : la bannière colorée reste dans le cadre du nœud, et un titre trop long se termine par « … » au lieu d'élargir l'en-tête.
- Icône de code des nœuds Shader et GLSL : à la taille du titre, alignée sur sa ligne et lisible, sans agrandir l'en-tête.
- Taille des nœuds : l'aperçu n'est plus écrasé quand la hauteur choisie laisse peu de place (nombreuses modulations) : le nœud s'allonge à la place.

## [0.6.0] - 2026-12-03

### Améliorations
- Projets récents : le menu Fichier > Ouvrir un projet récent liste les 10 derniers projets ouverts ou enregistrés. La croix rouge qui apparaît au survol d'une ligne la retire de la liste (le fichier reste en place), « Effacer la liste » la vide, et l'écran d'accueil propose la même liste. Un fichier introuvable est grisé.
- Éditeur de code des nœuds Shader et GLSL : coloration syntaxique, numéros de ligne, erreurs de compilation soulignées en direct (marque dans la marge, message au survol et liste cliquable), complétion avec Ctrl+Espace (mots-clés, types, fonctions, variables du nœud), commentaires avec Ctrl+/, recherche avec Ctrl+F, indentation et parenthèses appariées.
- Sélection rectangulaire : un clic droit maintenu sur le fond trace un rectangle, et les nœuds qu'il touche (même en partie) sont sélectionnés au relâchement. Maj ajoute à la sélection, Ctrl la retire.
- Tab ou Maj+A ouvrent la recherche de nœuds. Ses dernières lignes proposent coller, tout sélectionner, ranger, tout cadrer, note et cadre, comme les menus Édition et Affichage (tout cadrer).
- Taille des nœuds : une poignée au coin bas-droit redimensionne le corps du nœud (un glissé = une étape d'annulation), un double-clic rétablit la taille automatique.
- Fenêtre de code : les nœuds Shader WGSL, GLSL et matériau de géométrie ouvrent leur code dans une fenêtre, par l'icône de code de leur en-tête. Amarrée à la zone d'édition (environ 60 % de sa taille, déplaçable par sa barre de titre, redimensionnable, taille et position gardées pendant la session), elle se détache dans une fenêtre séparée, à placer sur un autre écran, et se réintègre. Plusieurs nœuds peuvent avoir leur fenêtre ouverte, et les touches tapées dans le code ne déclenchent pas les raccourcis du graphe.
- Icônes : les boutons utilisent le jeu d'icônes Phosphor (licence MIT, voir `THIRD_PARTY.md`) au lieu de caractères.

### Changements
- Le panneau de droite n'affiche plus l'éditeur de code des nœuds de code : il garde le bouton « Ouvrir l'éditeur de code » et l'état de la compilation.
- Le clic droit sur le fond de l'éditeur n'ouvre plus de menu : il sert à la sélection rectangulaire. Les actions de l'ancien menu sont dans la recherche de nœuds (Tab, Maj+A) et dans le menu Édition.

### Corrections
- Marges : les entrées des menus (barre et menus contextuels) et le texte des champs de saisie ne collent plus aux bords.
- Liens : un fil supprimé pendant le glissé d'une broche avec une touche de modification ne réapparaît plus à la fin du geste.
- Liens : un fil repris puis rebranché sur une entrée déjà liée remplace bien l'ancien lien, et un fil reposé sur sa propre entrée n'est plus supprimé.
- Aperçus : chaque miniature est calculée à la taille de son nœud, un nœud agrandi ne grossit plus toutes les autres.
- Éditeur de code : moins de calculs refaits à chaque image sur les gros shaders, et une longue ligne défile dans l'éditeur au lieu d'élargir le panneau.
- Taille des nœuds : tout le cadre suit la taille demandée (l'en-tête ne garde plus la largeur la plus grande atteinte) et la poignée suit la souris quel que soit le zoom.

## [0.5.2] - 2026-12-02

### Améliorations
- Recherche de nœuds : elle trouve aussi des mots-clés. Taper « export », « enregistrer » ou « mp4 » propose « Sortie fichier vidéo » ; « projecteur », « obs » ou « partage » proposent les autres sorties.

### Corrections
- Un fichier de textes vide au nom erroné est retiré du catalogue.

## [0.5.1] - 2026-12-02

Version de correction.

### Corrections
- Export vidéo : sous Linux, le seul encodeur HEVC du ffmpeg fourni (libkvazaar) n'encode que des tailles multiples de 8. Il est maintenant écarté avec un message clair (« la taille doit être un multiple de 8 ») au lieu d'une erreur incompréhensible.
- Exemples Deus Ex Solaris : le crâne caché dans le plasma est retiré.

### Documentation
- Barre du haut toujours visible pendant le défilement (recherche à portée de clic), colonne « Sur cette page » plus étroite.
- Nouvelles illustrations tirées de BEYOND MATTER.

## [0.5.0] - 2026-12-02

Version des nœuds P2 : image avancée, canaux, 3D, caméra, partage d'image et export vidéo.

### Corrections
- Audio : un xrun (dépassement de tampon, fréquent en loopback WASAPI) ne ferme plus le flux ni ne le rouvre toutes les 2 s ; seules les erreurs fatales le font. Même règle pour la sortie du lecteur audio.

### Ajouts
- Image : `texture.tile` (tuiles), `texture.remap` (déformation par carte), `texture.channel_mix`, `texture.math`, `texture.luma_blur` (flou par luminance), `texture.convolve` et `texture.optical_flow` (flux optique, avec aperçu et canaux de mouvement).
- Canaux : `channels.pattern`, `channels.keyframes`, `channels.to_texture`, `channels.spring`, `channels.delay`, `channels.limit`, `channels.switch`, `channels.merge`, `channels.fan`, `channels.keyboard` et `channels.mouse`.
- 3D : `geometry.line`, `geometry.circle`, `geometry.sweep`, `geometry.extrude`, `geometry.text` (texte en volume) et `geometry.shader_material` ; modes de rendu Fil de fer et Points du matériau ; sortie `depth` du `texture.render3d` et `texture.ssao` (occlusion ambiante).
- Caméra et cartes d'acquisition HDMI : `texture.camera` (V4L2 sous Linux, Media Foundation sous Windows).
- Partage d'image : `output.ndi` et `texture.ndi`, `output.spout` et `texture.spout` (Windows), `output.v4l2loopback` (webcam virtuelle sous Linux).
- Vidéo : `output.file` (enregistrement en direct) et export hors ligne image par image (`projekt --export`, menu Fichier > Exporter la vidéo...), avec le son du lecteur audio et les codecs matériels et logiciels disponibles (`projekt --codecs`).
- Exemple `examples/v3/p2-showcase.projekt` (texte 3D en fil de fer, SSAO, tuiles, convolution, clés calées sur un lecteur audio, flux optique) et sa capture.
- Documentation : six nouvelles pages du guide (Image avancée, Canaux avancés, 3D : formes, texte et matériaux, Caméra et carte HDMI, Partager l'image, Enregistrer et exporter une vidéo), catalogue des nœuds régénéré, skill `projekt-vj` mise à jour, test MCP de tous les nouveaux nœuds.
- Journal `projekt.log` tournant (5 fichiers de 2 Mo) dans le dossier de configuration, niveau réglable par `PROJEKT_LOG`, sans donnée sensible ; diagnostic audio détaillé (hôtes, périphériques, formats, xruns, silence prolongé en loopback avec l'explication du cas ASIO).
- Menu Aide : « Ouvrir le journal » et « Copier le diagnostic audio ».
- MCP : `describe_node` d'un `audio.analysis` ou d'un `audio.player` liste les sources avec la valeur exacte de `device`.
- Analyse audio dans Ableton : le plugin Projekt Link FX analyse le son de sa piste (même code que l'analyse locale, nouvelle crate `projekt-dsp`) et l'envoie par le nouveau message `/projekt/analysis` (contrat Projekt Link version 4, rétrocompatible ; paramètre « Analyse audio », actif par défaut). Le nœud `audio.analysis` gagne la source « Ableton (Projekt Link) » (`source` = 2, paramètre `slot`), proposée dans « Son à analyser » et par l'alerte de silence quand Ableton est connecté : la solution quand Ableton joue par un pilote ASIO. Réinstallez le plugin (case Projekt Link de l'installateur Windows).

## [0.4.0] - 2026-12-01

**Version avec rupture de compatibilité** : le code et tous les contrats de Projekt passent en anglais. Les textes de l'interface et la documentation restent en français.

### Changements incompatibles
- Noms techniques en anglais : types de nœuds (`texture.flou` devient `texture.blur`, `audio.lecteur` devient `audio.player`, `sortie.ecran` devient `output.screen`...), paramètres, ports (`entree` et `sortie` deviennent `input` et `output`), canaux (`basses`, `mediums`, `aigus` deviennent `bass`, `mids`, `treble`), types de ports (`Canaux`, `Geometrie`, `Valeur` deviennent `Channels`, `Geometry`, `Value`) et champs JSON des fichiers `.projekt`.
- Serveur MCP : outils, opérations de `apply_commands`, champs et réponses renommés (`get_canaux` devient `get_channels`, `ajouter_noeud` devient `add_node`, `relier` devient `connect`, `noeud`, `de` et `vers` deviennent `node`, `from` et `to`). La skill `projekt-vj` et le dossier Claude du paquet Windows sont mis à jour : réinstallez-les.
- Ligne de commande et environnement : `--sans-mcp`, `--sans-mise-a-jour` et `--catalogue-json` deviennent `--no-mcp`, `--no-update` et `--catalog-json` ; `PROJEKT_SANS_GPU`, `PROJEKT_EXEMPLES`, `PROJEKT_MISE_A_JOUR`... deviennent `PROJEKT_NO_GPU`, `PROJEKT_EXAMPLES`, `PROJEKT_UPDATE`... ; `PROJEKT_MCP=non` devient `PROJEKT_MCP=no`.
- Shaders : `echantillon` devient `sample_texture`, `u.globales` devient `u.globals`, la fonction `materiau` (matériau de `geometry.material` et `texture.render3d`) devient `material`, et `effet` (ancien code par défaut de `texture.shader`) devient `effect`.
- Valeurs de données : le périphérique de `audio.analysis` est nommé `system output` (au lieu de `sortie système`) et `output: <nom>` (au lieu de `sortie : <nom>`) dans les fichiers ; l'interface affiche toujours les libellés en français.
- Plus aucune compatibilité avec l'ancien format : les fichiers de la version 0.3 sont refusés avec un message qui indique la conversion.

### Migration
- Les anciens projets (`.projekt` et `.projekt-comp`) se convertissent une fois avec `python3 scripts/migrate-projekt.py --in-place fichier.projekt` (option `--check` pour simuler, `--rename-shader-api` pour le code des shaders). Le contenu (noms de nœuds, textes, shaders) n'est pas touché ; seuls les noms de périphériques audio listés plus haut sont convertis. Voir la page « Migrer un ancien projet » de la documentation.
- Les projets d'exemple livrés sont déjà convertis.

### Nouveautés
- Table de traduction de l'interface (`projekt-i18n`) : tous les textes affichés sont dans un catalogue français, le code ne contient que des clés anglaises.
- Documentation, skill `projekt-vj` et paquet Windows mis à jour avec les nouveaux noms.
- 17 nouveaux nœuds venus de TouchDesigner :
  - Image : `texture.bloom` (halo), `texture.hsv` (teinte et saturation), `texture.mirror` (symétries et kaléidoscope), `texture.text` (texte avec contour et ombre), `texture.shape` (cercle, rectangle, polygone, étoile, anneau), `texture.switch` (sélecteur de huit textures avec fondu), `texture.time_cache` (cache temporel, retard et slit-scan).
  - Projection et analyse : `texture.corner_pin` (coin 4 points), `texture.to_channels` (texture vers canaux).
  - Canaux : `channels.envelope` (ADSR), `channels.counter` (compteur), `channels.logic` (logique), `channels.beat` (tempo sans Ableton), `channels.midi_in` (contrôleurs MIDI), `channels.osc_in` et `channels.osc_out` (OSC).
  - Géométrie : `geometry.deform` (bruit, torsion, flexion).
- Nouvel exemple `p1-showcase.projekt` et pages du guide : Lumière et halo, Texte et formes, Temps et sélection, Projection, Logique et tempo, Contrôleurs MIDI et OSC. La référence des nœuds du site est régénérée.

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
