# Sortie lumières : DMX et pixel mapping

Équivalent du DMX Out CHOP de TouchDesigner : `output.dmx` (Sortie DMX) et `channels.pixel_map` (Mapping de pixels).

## Chaîne type : une barre LED RVB

```
texture  ->  channels.pixel_map  ->  output.dmx
             (ligne, 60 points)      (Art-Net, univers 0)
```

`channels.pixel_map` publie `r1, g1, b1, r2, g2, b2...` ; `output.dmx` en mode « Dans l'ordre de l'entrée » les place dans cet ordre.

## `output.dmx`

Entrée Canaux, sortie Canaux (l'entrée inchangée).

| Paramètre | Effet |
|---|---|
| `protocol` | Art-Net 4 (UDP 6454) ou sACN E1.31 (UDP 5568) |
| `host` | vide : broadcast `255.255.255.255` (Art-Net) ou multicast `239.255.x.y` (sACN) ; sinon adresse ou nom, avec `:port` facultatif |
| `universe` | premier univers : 0 à 32767 en Art-Net (Net, Sub-Net, Universe réunis), 1 à 63999 en sACN |
| `mapping` | dans l'ordre de l'entrée, ou par nom : `chN` est la Ne valeur, les autres canaux sont ignorés |
| `address` | premier canal DMX utilisé dans le premier univers |
| `last_slot` | dernier canal DMX utilisé dans chaque univers ; au-delà, on passe à l'univers suivant |
| `sixteen_bit` | deux canaux DMX par valeur (octet fort puis octet faible) |
| `rate` | cadence maximale, 1 à 44 Hz |
| `priority` | priorité sACN, 0 à 200 |

Règles :
- Une valeur de 0 à 1 devient 0 à 255 (0 à 65535 en 16 bits) ; hors plage elle est écrêtée.
- Chaque univers envoyé contient ses 512 canaux, à zéro là où rien n'est affecté.
- Un seul nœud peut remplir jusqu'à 64 univers consécutifs. Pour des pixels RVB, régler `last_slot` à 510 : 170 pixels par univers, aucun coupé en deux.
- Par nom en 16 bits, `chN` occupe la Ne paire : `ch2` va dans les canaux `address + 2` et `address + 3`.
- Une image inchangée est renvoyée toutes les 800 ms.
- À la désactivation ou à la suppression du nœud, sACN annonce la fin du flux ; en Art-Net les appareils gardent en général la dernière valeur. Pour un noir franc, mettre les canaux à 0 avant de couper.
- Rien n'est envoyé pendant un export vidéo ou un `--bench`.
- Deux nœuds sur le même univers se marchent dessus : réunir les canaux (`channels.merge`) vers un seul nœud.

Réseau : avec plusieurs cartes réseau, le broadcast général et le multicast partent par la carte par défaut du système. Préférer l'adresse de l'appareil, ou le broadcast du sous-réseau d'éclairage (par exemple `2.255.255.255` ou `192.168.1.255`).

## `channels.pixel_map`

Entrée Texture, sortie Canaux `r1, g1, b1, r2...`.

- **Ligne** : `count` points au centre de `count` parts égales entre `start` et `end`.
- **Grille** : `columns` x `rows` dans le rectangle `x, y, width, height`, rangée par rangée depuis le haut ; `serpentine` inverse une rangée sur deux.
- **Liste** : `positions`, écrites `x,y; x,y` (point comme séparateur décimal), de 0 à 1, origine en haut à gauche.

2048 points au maximum. Chaque point lit un seul pixel : ajouter un `texture.blur` en amont pour moyenner une zone. Les valeurs sont les valeurs linéaires de la texture, ce qui convient au PWM des LED ; corriger la courbe avec `texture.levels` si besoin.

La relecture GPU est asynchrone : les canaux ont une à deux images de retard et le rendu n'attend jamais. Ils sont vides avant le premier résultat, et `output.dmx` n'envoie rien tant que son entrée est vide.

## Implémentation

- `crates/projekt-engine/src/dmx.rs` : encodage des paquets, répartition des canaux, fil d'envoi (`projekt-dmx`). Aucune dépendance ajoutée.
- Le fil de rendu ne fait que construire les valeurs : résolution du nom, socket et envois vivent sur le fil d'envoi.
- `output.dmx` fait partie de `SENDING_KINDS` (`crates/projekt-app/src/share_input.rs`) : il est évalué même quand rien ne l'affiche.
