# Lecteur audio (`audio.lecteur`)

Nœud Canaux, un fichier par nœud : mp3, wav, flac ou ogg, décodé en Rust pur (symphonia, donc
rien de plus à installer pour la compilation croisée Windows), joué sur la sortie audio (cpal)
et analysé.

## Paramètres

| Id | Rôle |
|---|---|
| `fichier` | chemin relatif au projet (ou absolu) |
| `lecture`, `boucle`, `vitesse` | transport (la hauteur suit la vitesse) |
| `tempo` | bpm du fichier : sert aux canaux de temps |
| `decalage` | instant (s) du premier temps dans le fichier |
| `signature` | temps par mesure (pour `bar`) |
| `depart` | position de départ ; changer la valeur fait « aller à » |
| `volume`, `muet`, `device` | sortie (`device` vide : sortie par défaut) |
| `relache` | durée de décroissance du `pulse` |

`lecture` et `depart` n'agissent qu'à leur changement : une commande envoyée entre-temps
n'est pas écrasée.

## Canaux

- Transport, mêmes noms que `ableton.transport` (le nœud peut le remplacer dans un graphe) :
  `playing`, `bpm` (tempo x vitesse), `beats`, `beat`, `bar`, `pulse`. Plus `position` et
  `duree` en secondes.
- Analyse du son du fichier, calculée par `projekt-audio` sur les échantillons qui viennent
  d'être lus : `basses`, `mediums`, `aigus`, `niveau`, `attaque_basses`, `attaque_mediums`,
  `attaque_aigus`. En pause, les valeurs retombent.

## Sans carte son

Si la sortie ne s'ouvre pas (Xvfb, périphérique absent ou perdu), le nœud n'est pas en
erreur : une horloge interne fait avancer la position, canaux et analyse restent valables,
l'info du nœud indique « sans son, horloge interne ». La sortie est réessayée toutes les 5 s.
Sans fichier ou pendant le décodage (fil de fond), les canaux valent 0 ; un fichier illisible
met le nœud en erreur.

## Commandes (interface, MCP)

`Engine::commande(noeud, nom, valeur)` envoie `lecture`, `pause` ou `aller_a` (valeur en
secondes) au nœud déjà évalué. Côté bibliothèque, `projekt_audio::LecteurFichier` expose
`lire`, `pause`, `aller_a`, `position`, `duree`, `analyse`.

## Tests

Fichiers générés par ffmpeg (clics de 5 ms à 120 bpm, sinus), sautés si ffmpeg manque :
décodage mp3, wav, flac, ogg, position, beats, attaques aux bons instants
(`cargo test -p projekt-audio`, `cargo test -p projekt-engine audio_lecteur`).
