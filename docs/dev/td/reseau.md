# Manette de jeu, WebSocket et HTTP

Équivalents du Joystick CHOP, du WebSocket DAT et des Web Client / Web Server DAT de TouchDesigner : `channels.gamepad`, `channels.websocket_in`, `output.websocket` et `channels.http_in`.

Aucun accès réseau ni périphérique dans le fil de rendu : chaque nœud a son fil, le rendu ne lit et n'écrit que des états partagés, avec `try_lock`.

## `channels.gamepad` (Manette de jeu)

| Paramètre | Effet |
|---|---|
| `device` | partie du nom de la manette, sans tenir compte de la casse ; vide : toutes |
| `number` | laquelle parmi celles qui correspondent (1 : la première) |
| `deadzone` | part de la course des sticks autour du centre lue comme 0, le reste étant ré-étalé |

Canaux, toujours les mêmes et dans cet ordre, à 0 sans manette :

- `connected`
- `left_x`, `left_y`, `right_x`, `right_y` : -1 à 1, droite et haut positifs
- `left_trigger`, `right_trigger` : 0 à 1
- `button_a`, `button_b`, `button_x`, `button_y`, `button_lb`, `button_rb`, `button_back`, `button_start`, `button_guide`, `button_left_stick`, `button_right_stick`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right` : 0 ou 1

Les noms suivent la disposition Xbox : sur une manette PlayStation, `button_a` est la croix. La correspondance vient de la base SDL_GameControllerDB embarquée ; la variable d'environnement `SDL_GAMECONTROLLERCONFIG` ajoute la sienne.

- Branchement et débranchement sont suivis en marche.
- Un bouton déjà enfoncé à l'ouverture n'est lu qu'à son prochain changement.
- Sous Windows, XInput : manettes Xbox et compatibles, 4 au plus. Les autres demandent un émulateur XInput (Steam Input, DS4Windows). L'API Windows.Gaming.Input, plus large, ne donne rien à une fenêtre sans le focus, ce qui ne convient pas à un spectacle.
- Sous Linux, la compilation demande `libudev-dev`.

## Format des messages entrants

Commun à `channels.websocket_in` et `channels.http_in` :

- objet JSON `{"nom": valeur}` : nombres et booléens (`true` vaut 1) ; les autres valeurs et les objets imbriqués sont ignorés ;
- ou texte `nom=valeur`, un par ligne ou séparés par `;`.

Les noms gardent lettres ASCII, chiffres et `_` (`fader/1` devient `fader_1`), 64 caractères au plus. Les canaux s'accumulent (un message partiel ne retire rien), triés par nom, 1024 au plus. Un message fait 64 Kio au plus. Changer l'adresse ou le port repart de zéro.

## `channels.websocket_in` (Entrée WebSocket)

Paramètre `url` : `ws://hôte[:port][/chemin]`. Projekt est le client. Seul `ws://` est pris en charge (pas de TLS).

- Reconnexion toutes les 2 s après un échec ; l'erreur s'affiche sur le nœud, qui garde ses dernières valeurs.
- Un ping toutes les 5 s ; sans aucune réponse pendant 15 s, la connexion est rouverte.

## `output.websocket` (Sortie WebSocket)

Entrée Canaux, sortie Canaux (l'entrée inchangée). Paramètres : `active`, `url`, `rate` (1 à 120 Hz).

- Envoie un objet JSON `{"nom": valeur}` de tous les canaux de l'entrée, quand l'un change, au plus `rate` fois par seconde, et une fois à chaque connexion.
- Rien n'est envoyé pendant un export vidéo, ni tant que l'entrée est vide.
- Deux canaux de même nom : le dernier l'emporte. Les valeurs non finies sont omises.
- Les messages reçus sur cette connexion sont ignorés ; pour recevoir, ajouter un `channels.websocket_in`.
- Le nœud fait partie de `SENDING_KINDS` (`crates/projekt-app/src/share_input.rs`) : il est évalué même quand rien ne l'affiche.

## `channels.http_in` (Entrée HTTP)

| Paramètre | Effet |
|---|---|
| `port` | 9100 par défaut ; 47810 et 47811 (Projekt Link, MCP) sont refusés |
| `network` | désactivé : `127.0.0.1` seulement ; activé : toutes les cartes réseau |

| Requête | Réponse |
|---|---|
| `GET /channels` | 200, objet JSON des canaux reçus |
| `POST /channels` | 200, mêmes canaux après mise à jour ; 400 si le corps n'a aucun canal ; 413 au-delà de 64 Kio |
| autre chemin, autre méthode | 404, 405 |

```
curl http://127.0.0.1:9100/channels -d '{"level": 0.8, "go": true}'
curl http://127.0.0.1:9100/channels -d 'level=0.2'
curl http://127.0.0.1:9100/channels
```

Depuis un téléphone : activer `network`, puis envoyer à `http://<adresse de la machine>:9100/channels` avec une application de raccourcis ou de télécommande HTTP. Sous Windows, le pare-feu demande une autorisation à la première ouverture.

Sécurité :

- Aucune authentification ni chiffrement : n'activer `network` que sur un réseau de confiance.
- Une requête dont l'en-tête `Origin` désigne un autre site est refusée (403), pour qu'une page web ouverte dans un navigateur ne pilote pas Projekt. En mode local, un `Host` autre que cette machine l'est aussi.
- Un port occupé est réessayé toutes les 2 s, avec l'erreur sur le nœud.

## Implémentation

- `crates/projekt-engine/src/net_channels.rs` : format des messages, valeurs partagées.
- `crates/projekt-engine/src/websocket.rs` : fil client WebSocket (`projekt-websocket`).
- `crates/projekt-engine/src/operators/channels_http_in.rs` : serveur (`projekt-http-in`, `tiny_http`).
- `crates/projekt-engine/src/operators/channels_gamepad.rs` : un seul fil (`projekt-gamepad`) pour tous les nœuds manette, arrêté avec le dernier.
