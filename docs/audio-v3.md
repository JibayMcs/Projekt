# Audio v3 : sources de `audio.analysis`

`audio.analysis` (catégorie Canaux) analyse une entrée audio et publie sept canaux : `basses`,
`mediums`, `aigus`, `niveau`, `attaque_basses`, `attaque_mediums`, `attaque_aigus`. Il a trois
sources, au choix du paramètre `source` : un périphérique de la machine, un fichier, ou l'analyse
faite dans Ableton par le plugin Projekt Link FX. Les trois calculent les mêmes valeurs avec le même
code (crate `crates/projekt-dsp`, partagée avec le plugin). Le lecteur de fichier (`audio.player`) est décrit dans
`docs/lecteur-audio.md` ; la différence est résumée plus bas.

## Paramètres

| Id | Rôle |
|---|---|
| `source` | `Périphérique` (0, défaut des projets existants), `Fichier` (1) ou `Ableton (Projekt Link)` (2) |
| `device` | source Périphérique : entrée ou sortie à écouter (vide : entrée par défaut) |
| `fichier` | source Fichier : chemin du fichier, relatif au projet (ou absolu) |
| `lecture`, `boucle` | source Fichier : transport (lecture en cours, reprise en boucle) |
| `muet` | source Fichier : analyse seule, sans son |
| `slot` | source Ableton : slot (1 à 16) du plugin Projekt Link FX dont on lit l'analyse |
| `gain`, `lissage` | appliqués aux bandes et au niveau dans toutes les sources |

## Source Périphérique

Le nœud écoute un périphérique (il ne lit rien et ne joue rien). Le champ `device` est choisi dans
la liste « Son à analyser » du panneau du nœud, en deux groupes :

- **Son joué par la machine** : `sortie système` (le monitor de la sortie par défaut sous Linux,
  le loopback WASAPI de la sortie par défaut sous Windows), puis une entrée `sortie : <nom>` pour
  chaque sortie audio de la machine. Une telle entrée capte, en loopback, **ce qui est joué sur
  cette sortie précise** : c'est le cas à utiliser avec une carte son externe (voir plus bas).
- **Entrées (micro, carte son)** : l'entrée par défaut du système, puis les entrées cpal
  (micro, entrée de carte son).

Le nom est stocké tel quel dans `device` (`sortie : <nom>` pour une sortie). Deux sorties de même
description (deux cartes identiques, par exemple) restent distinctes : la seconde s'affiche
`sortie : <nom> (2)`, la troisième `(3)`, dans un ordre stable d'une liste à l'autre. Les projets
enregistrés avant ce nommage continuent de marcher : un ancien nom de monitor (`xxx.monitor`, ou
`@DEFAULT_MONITOR@` pour la sortie système) s'affiche comme la sortie qu'il désigne, sans
« (indisponible) », et le nom enregistré n'est réécrit que si l'on choisit une autre entrée.

Si le périphérique n'existe plus (débranché, renommé), le panneau affiche « (indisponible) », le nœud
signale l'erreur et réessaie d'ouvrir l'entrée toutes les 2 s. La liste est mise à jour toutes les 5 s.

Quand le périphérique est ouvert mais ne capte aucun son pendant 4 s (niveau mesuré avant `gain`), le
panneau affiche « aucun son capté depuis 4 s sur <source> ; si de la musique joue, vérifiez qu'elle part
vers ce périphérique ». C'est une invitation à vérifier, pas un diagnostic : une sortie sans musique
reste muette sans qu'il y ait de faute. L'alerte vaut aussi pour `sortie système`.

## Source Fichier

Le nœud analyse un fichier mp3, wav, flac ou ogg (le même décodage que `audio.player`, en Rust
pur). Le décodage se fait dans un fil de fond : le rendu n'attend pas.

- `fichier` : chemin relatif au dossier du projet, ou absolu. Choisi avec « Fichier audio… » puis
  « Parcourir… » dans le panneau.
- `lecture` : lit ou met en pause. `boucle` : reprend le fichier au début en fin de fichier.
- `muet` faux (défaut) : le fichier est joué sur **la sortie audio par défaut** de la machine,
  et l'analyse suit ce son. Le paramètre `device` n'est pas utilisé dans cette source.
- `muet` vrai : analyse seule. Une horloge interne fait avancer le fichier, aucun son n'est joué.
- Sans carte son (Xvfb, périphérique perdu) : même chose que `muet`, l'info du nœud l'indique.
- Commandes `lecture`, `pause` et `aller_a` (position en secondes) agissent sur le fichier via
  `Engine::commande`, comme pour `audio.player`.
- Fichier absent, illisible ou sans nom choisi : erreur lisible sur le nœud, sans blocage du rendu.

Les canaux publiés sont seulement les sept canaux d'analyse. Le transport (`playing`, `bpm`,
`beats`, `beat`, `bar`, `pulse`, `position`, `duree`) n'existe que sur `audio.player`.

## Carte son externe sous Windows

But : analyser la musique envoyée vers une carte son externe (interface audio USB, carte de
sortie dédiée) alors que la sortie système de Windows reste sur autre chose (haut-parleurs,
casque, écran HDMI).

1. Vérifier que la carte apparaît dans les sorties de Windows (Paramètres, Système, Son).
2. Dans Projekt, sur le nœud `audio.analysis` en source Périphérique, ouvrir la liste « Son à
   analyser » et choisir **`sortie : <nom de la carte>`** dans le groupe « Son joué par la machine ».
3. Faire jouer la musique vers cette carte : dans le lecteur utilisé (VLC, navigateur, Ableton),
   régler la sortie sur la carte. Windows ne redirige rien tout seul : le loopback capte ce qui
   passe par cette sortie.
4. Contrôler le nœud : le panneau ne doit pas afficher d'erreur, et les canaux bougent.

Rappels :

- `sortie système` suit la sortie **par défaut** de Windows : il ne voit pas la carte si elle n'est
  pas la sortie par défaut. C'est pour cela que `sortie : <nom>` existe.
- `sortie : <nom>` n'envoie aucun son vers la carte : il écoute seulement. Pour faire sortir la
  musique, c'est le lecteur (ou Windows) qui la dirige vers la carte.
- Si la carte est débranchée ou renommée, le nom devient « (indisponible) » : la reprendre dans la
  liste une fois la carte rebranchée (ou après renommage).
- Dans le paquet Windows « Deus Ex Solaris », les nœuds `audio.analysis` écoutent par défaut la
  sortie système ; les avoir réglés sur une sortie précise est donc un choix à faire à la main.

Point à vérifier sur une vraie machine : la capture par loopback de la carte choisie (la vérification
faite à ce jour est celle de la compilation croisée et des tests sous Linux ; voir `docs/windows-v3.md`).

## Différences avec `audio.player`

| | `audio.player` | `audio.analysis` (source Fichier) | `audio.analysis` (source Périphérique) |
|---|---|---|---|
| Rôle | lit un fichier et l'analyse | analyse un fichier, le joue ou non | écoute une entrée ou une sortie |
| Son joué | sur la sortie choisie (`device`) | sur la sortie par défaut, ou muet | aucun |
| Horloge | celle de la sortie audio | celle de la sortie, ou interne si muet | - |
| Canaux | transport et analyse | analyse seulement | analyse seulement |
| Usage typique | musique de séance avec transport | fichier analysé sans nœud de transport | musique jouée ailleurs (sortie système, carte externe, micro) |

## Tests

- `cargo test -p projekt-graph` : `analyse_audio_dans_le_registre_avec_ses_parametres` (liste des
  paramètres de `audio.analysis`, valeur par défaut de `source`).
- `cargo test -p projekt-engine` : `source_fichier_donne_des_attaques_aux_bons_instants` (fichier
  généré par ffmpeg, sauté si ffmpeg manque), `fichier_absent_donne_une_erreur_sans_bloquer`,
  `source_fichier_sans_nom_donne_une_erreur`.
- `cargo test -p projekt-audio` : décodage (wav, mp3, flac, ogg), transport et analyse du lecteur.
- `cargo test -p projekt-dsp` : l'analyse partagée (bandes, niveau, attaques), la FFT écrite à la
  main comparée à `realfft`, et `same_measures_as_the_former_realfft_analysis` (équivalence avec
  l'analyse d'avant l'extraction sur un signal connu).
- Source Ableton : `cargo test -p projekt-engine audio_analysis` (`plugin_to_node_over_osc_on_an_ephemeral_port` :
  le coeur du plugin envoie l'analyse d'un son connu à un récepteur Projekt Link sur un port
  éphémère, le nœud lit les valeurs de l'analyse locale) ; `cargo test` dans `plugins/projekt-link`
  (encodage de `/projekt/analysis`, cadence, mêmes valeurs que l'analyse locale).

Les descriptions MCP (`describe_capabilities`, `describe_node`) sont lues dans le registre de
nœuds : les paramètres `source`, `fichier`, `lecture`, `boucle` et `muet` y figurent sans code
supplémentaire. `describe_node` d'un `audio.analysis` (et d'un `audio.player`) ajoute `details.sources` :
la liste des sources de la machine avec la valeur exacte à écrire dans `device` (`system output`,
chaque `output: <nom>`, chaque entrée de la carte son), comme `channels.midi_in` le fait pour les
périphériques MIDI. Un agent peut ainsi choisir seul une entrée de carte.

## Xruns

Un xrun (dépassement ou sous-alimentation de tampon, `cpal::ErrorKind::Xrun`) est un incident
passager, fréquent en loopback WASAPI quand le son démarre ou s'arrête. Le flux n'est ni fermé ni
rouvert : l'incident est compté (`AudioInput::xruns`) et une ligne de journal, limitée à une toutes
les 5 s, le signale. Seules les erreurs fatales (`DeviceNotAvailable`, `HostUnavailable`,
`StreamInvalidated`, `PermissionDenied`, `BackendError`, `Other`...) ferment le flux, qui se rouvre
alors toutes les 2 s. Même règle pour la sortie du lecteur audio.

## Envoyer un journal

Projekt écrit un journal dans le dossier de configuration : `~/.config/projekt/logs/projekt.log` sous Linux, `%APPDATA%\projekt\logs\projekt.log` sous Windows. Il tourne tout seul (5 fichiers de 2 Mo : `projekt.log`, `projekt.log.1`... `.4`), chaque ligne est horodatée (UTC), et chaque session commence par la version, le système, la carte graphique et son backend, et le projet ouvert.

- **Menu Aide, « Ouvrir le journal »** : ouvre le dossier avec l'application du système. Joignez `projekt.log` à votre message.
- **Menu Aide, « Copier le diagnostic audio »** : copie dans le presse-papiers la partie audio (hôtes audio, périphériques et leurs formats, source choisie, xruns, niveau reçu) : collez-la dans votre message.
- **Niveau de détail** : la variable d'environnement `PROJEKT_LOG` (`error`, `warn`, `info` par défaut, `debug`, `trace`, `off`).

Rien de sensible n'y figure : pas de contenu de projet, pas de clé, pas de variables d'environnement. Le nom d'utilisateur dans les chemins est remplacé par `~` (Linux) ou `%USERPROFILE%` (Windows).

Ce que le journal dit de l'audio : à chaque démarrage et à chaque changement de source, la liste des hôtes (WASAPI, ASIO s'il est présent, ALSA, PulseAudio, PipeWire), des périphériques d'entrée et de sortie (nom exact, format par défaut, périphérique par défaut), la sortie par défaut du système, le périphérique réellement ouvert avec son format, les erreurs d'ouverture, le nombre de **xruns** (dépassements de tampon, passagers : ils ne ferment pas le flux), et toutes les 10 s le niveau reçu. Si une sortie captée en loopback ne reçoit que du silence numérique pendant plus de 10 s, un avertissement explique le cas ASIO ci-dessous.

## Ableton en ASIO

Si Ableton Live (ou un autre logiciel de musique) envoie le son à la carte par un **pilote ASIO**, ce son **contourne le mélangeur de Windows** : la capture « sortie système » ou « sortie : <carte> » (loopback) ne le voit pas, et le vumètre reste à zéro alors que vous entendez la musique. Trois solutions :

1. **Entrée de la carte, retour par câble** : reliez une sortie de la carte à une de ses entrées par un câble (OUT vers IN), envoyez la musique d'Ableton sur cette sortie, puis choisissez l'**entrée de la carte** (par exemple « IN 1-2 (...) ») dans la liste « Son à analyser ».
2. **Pilote Windows au lieu d'ASIO** : dans Ableton, choisissez le pilote WASAPI ou MME (au prix d'une latence plus grande) : le loopback voit alors le son.
3. **Source Ableton (Projekt Link)** : le plugin Projekt Link FX analyse directement le son dans Ableton, sans passer par la carte (section suivante). C'est la solution recommandée.

## Ableton en ASIO : analyser le son dans Ableton

Le plugin **Projekt Link FX** calcule l'analyse (basses, médiums, aigus, niveau, attaques) sur le son
de la piste où il est posé, dans Ableton, et l'envoie à Projekt par Projekt Link (message
`/projekt/analysis`, voir `docs/projekt-link.md`). Le pilote de la carte n'a plus d'importance :
ASIO, WASAPI ou autre.

1. **Réinstaller le plugin** si besoin : l'analyse demande la version de Projekt Link livrée avec
   cette version de Projekt. Relancer l'installateur Windows de Projekt en cochant la case
   **« Plugin VST3 Projekt Link »** (décochée par défaut), puis redémarrer Ableton (ou rescanner les plugins).
2. Dans Ableton, **poser Projekt Link FX** sur la piste **Master** (tout le morceau) ou sur une
   piste précise (la batterie seule, la basse seule...). Il laisse passer le son tel quel ; il
   analyse le son à l'endroit où il est posé, après les effets qui le précèdent.
3. **Choisir son slot** (paramètre **Slot**, 1 à 16) : un numéro libre, différent de celui des
   autres plugins Projekt Link s'ils doivent rester distincts. Le paramètre **Analyse audio** doit
   rester actif (il l'est par défaut).
4. Dans Projekt, sur le nœud `audio.analysis`, ouvrir la liste « Son à analyser » et choisir, dans
   le groupe **« Ableton (Projekt Link) »**, la ligne du slot (« Ableton, slot 3 », avec le nom du
   slot s'il est nommé dans la fenêtre Ableton). La liste montre les slots vus ; le slot réglé sur
   le nœud reste visible, « en attente du plugin », tant qu'aucun plugin ne s'y annonce.
5. Contrôler : les canaux bougent avec la musique. Le **lissage** et le **gain** du nœud
   s'appliquent comme pour les autres sources (le plugin envoie les valeurs brutes, ~60 fois par
   seconde).

Messages d'erreur du nœud :

- « en attente du plugin Projekt Link FX sur le slot N » : aucun plugin n'envoie d'analyse sur ce
  slot depuis plus d'une seconde (plugin absent, autre slot, Ableton fermé ou qui ne traite plus la
  piste).
- « ... le plugin « notes » (ou « fx », « master ») de ce slot n'envoie pas d'analyse » : un plugin
  Projekt Link est bien là, mais ce n'est pas un FX, son paramètre « Analyse audio » est éteint, ou
  c'est une version antérieure : réinstaller le plugin (étape 1).
- « ... Projekt Link n'écoute pas » : Projekt n'a pas pu ouvrir le port de Projekt Link (voir
  l'indicateur Ableton de la barre d'état).

Quand une source Périphérique reste silencieuse alors qu'Ableton est connecté par Projekt Link,
l'alerte « aucun son capté » du nœud propose directement cette source.

Par MCP : `set_params` avec `source` = 2 et `slot` = le slot du plugin ; `describe_node` d'un
`audio.analysis` liste dans `details.ableton.slots` les slots vus et indique pour chacun s'il envoie
son analyse (`sends_analysis`).

