# Vidéo reçue du téléphone

Recevoir une vidéo filmée par un téléphone, sans application à installer, sans internet, et même
sans Wi-Fi. C'est le transport du calibrage par caméra ; l'assistant qui s'en sert vient à part.

## Morceaux

Tout est dans `crates/projekt-app/src/phone_link/`.

| Fichier | Rôle |
|---|---|
| `server.rs` | `PhoneServer` : serveur web, jeton, réception, état à afficher |
| `http.rs` | le peu de HTTP/1.1 nécessaire |
| `page.rs`, `page.html` | page du téléphone, dans sa langue (en-tête `Accept-Language`), sinon celle de Projekt |
| `storage.rs` | `ReceivedVideo` : fichier temporaire, supprimé avec son garde |
| `qr.rs` | `QrCode` (image egui), texte du QR code Wi-Fi |
| `addresses.rs` | adresses de la machine, la plus probable d'abord |
| `hotspot.rs` | Wi-Fi temporaire créé par le PC |

Textes : `crates/projekt-i18n/locales/*/phone_link.toml`.

## Reste à brancher

`crates/projekt-app/src/lib.rs` était verrouillé par une autre tâche : il ne déclare pas encore le
module. L'assistant doit y ajouter `pub mod phone_link;` et supprimer
`crates/projekt-app/tests/phone_link.rs`, qui compile et teste le module en attendant.

## Utilisation par l'assistant

1. À l'ouverture de l'étape téléphone : `PhoneServer::start(Settings::default(), notify)`. `notify`
   demande un nouveau dessin de la fenêtre ; elle ne doit ni bloquer ni détruire le serveur.
2. `addresses::list()` à relire de temps en temps (un téléphone branché en USB ajoute une adresse),
   `addresses::recommended` pour le choix par défaut, puis `QrCode::new(&server.url(ip))` et
   `image(échelle)`, à afficher sans lissage. `advice(kind, port)` donne les conseils à côté.
3. `server.status()` à chaque dessin. Après `Received`, `take_video()` donne la vidéo une fois ;
   garder l'objet tant que le fichier est lu.
4. Fermer l'étape = détruire le `PhoneServer`. Une autre vidéo = un nouveau serveur.

Wi-Fi temporaire, toujours hors du fil de l'interface (jusqu'à une minute) :

1. `Manager::new(dossier de configuration).check()` ne fait que lire. Afficher `message()`.
2. Au clic, et seulement là : `start(offer, UserConsent::from_click())`.
3. Deux QR codes : `hotspot.qr_text()`, puis la page à l'adresse `hotspot.address()`.
4. `hotspot.close()` à la fermeture ; montrer `Restored::warning()` s'il y en a un.
5. **Au lancement de Projekt**, sur un fil : `Manager::recover()`. Sans journal, elle ne lance aucune
   commande. Cet appel n'est pas encore branché (`app.rs` appartient à l'assistant) : il doit l'être
   en même temps que le bouton qui crée le réseau.

## Pourquoi pas tiny_http

Essayé avec la version 0.12.0, celle du projet :

- abandonner une requête alloue d'un seul bloc tout ce qui reste annoncé (`EqualReader::drop`).
  `Content-Length: 900000000000000` suivi d'un refus arrête le processus entier (`memory allocation
  failed`, code 134), avant tout contrôle du jeton ;
- aucun délai de lecture : un téléphone qui quitte le réseau bloque un fil sans fin.

D'où un petit serveur sur `std::net` : une requête par connexion, en-tête limité à 16 Kio et 10 s.
Le nœud `channels.http_in` utilise toujours `tiny_http` et a donc le premier défaut quand son port
est ouvert ; à traiter à part.

## Sécurité

- Rien n'écoute avant `start`, le port est fermé à la destruction et les envois en cours sont coupés.
- Une seule adresse, un jeton de 128 bits : `GET` donne la page, `POST` reçoit la vidéo, tout le
  reste est un 404. Aucun code ne lit un fichier à partir d'une adresse.
- Le jeton vaut pour une vidéo, une heure et 20 envois. HTTP n'est pas chiffré : quelqu'un qui
  écoute le même réseau peut voir le jeton et la vidéo.
- 4 Go au maximum, refusés sur la taille annoncée, avant d'écrire. Taille absente : refus.
- La vidéo passe par un tampon de 64 Kio vers `<cache>/projekt/phone-link/`, lisible par
  l'utilisateur seul. Pas `/tmp` : souvent en mémoire sous Linux. Le nom du client n'est pas envoyé.
- Envoi coupé, 20 s de silence, disque plein : fichier supprimé, raison affichée, nouvel essai
  possible. Les restes d'un plantage partent à l'ouverture suivante (verrou libre).
- Ports 47820 à 47829, sinon un port libre donné par le système ; jamais 47810 ni 47811.

## Adresses

IPv4 seulement. Ordre : Wi-Fi créé par le PC, partage USB, point d'accès du téléphone, Wi-Fi,
filaire, autres (conteneurs, VPN : listés, jamais recommandés).

- Linux : `/sys/class/net` (dossier `wireless`, pilote `rndis_host`, `cdc_ncm`, `cdc_ether` ou
  `ipheth` pour un téléphone). Un adaptateur réseau USB à pilote générique `cdc_*` est donc pris
  pour un téléphone.
- Windows : `GetAdaptersAddresses`, type et description de la carte.
- Le point d'accès d'un téléphone est reconnu à son réseau : iPhone (172.20.10.0/28) et anciens
  Android (192.168.43.0/24). Les Android récents tirent un réseau au hasard : affiché « Wi-Fi ».

## Wi-Fi temporaire

**Linux** : profil NetworkManager à nous, nom aléatoire, `save no` (oublié au redémarrage),
`autoconnect no`, WPA2, 2,4 GHz, `ipv4.method shared`. Le journal `phone-hotspot.json` est écrit
avant le premier changement : profil créé, carte, connexion précédente (jamais le mot de passe). La
restauration supprime notre profil puis relance la connexion précédente, sauf si la carte en a déjà
une. Le journal reste tant que la suppression échoue. Un verrou évite qu'une autre fenêtre de
Projekt défasse un réseau en service. Le mot de passe passe en argument de `nmcli` : visible un
instant des autres comptes de la machine.

**Windows** : pas de création automatique. La documentation de Microsoft crée le point d'accès à
partir d'un profil de connexion existant
([NetworkOperatorTetheringManager](https://learn.microsoft.com/en-us/uwp/api/windows.networking.networkoperators.networkoperatortetheringmanager))
et ne garantit rien sans internet ; des utilisateurs y signalent un échec dans ce cas
([Microsoft Q&A](https://learn.microsoft.com/en-us/answers/questions/675210/turn-on-mobile-hotspot-without-any-internet-to-sta)).
Projekt explique et ouvre `ms-settings:network-mobilehotspot`
([adresse officielle](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-settings-app)).

## Vérifié

Le 30/12/2026, sous Linux, tout en 127.0.0.1 :

- tests automatiques : envoi de 160 Mio relu octet par octet, première moitié sur le disque pendant
  que l'envoi continue ; jeton faux, autres chemins, taille dépassée ou absurde, envoi coupé puis
  repris, silence, disque plein (`/dev/full`), dossier interdit, arrêt pendant un envoi, expiration ;
- envoi de 1,5 Go par `curl` : pic de mémoire du processus à 6 Mo, dossier vide ensuite ;
- page dans Chrome à la taille d'un téléphone (390 x 844), FR clair et EN sombre : choix d'un
  fichier, progression, message de fin ;
- QR codes de la page et du Wi-Fi relus par un décodeur indépendant (`rqrr`) ;
- Wi-Fi temporaire : **fausse commande `nmcli` seulement** (création, échec, plantage, redémarrage,
  autre réseau choisi entre-temps). La syntaxe du profil est acceptée par le vrai
  `nmcli --offline` 1.46, qui l'affiche sans toucher au réseau ;
- Windows : le module compile (`x86_64-pc-windows-gnu`), rien n'y a été exécuté.

## À essayer sur de vrais appareils

- [ ] Android (Chrome, Firefox) : le bouton ouvre la caméra en vidéo ; durée ou qualité limitée par
      le navigateur ; retour à la page après une longue vidéo ; envoi de plusieurs Go.
- [ ] iPhone (Safari) : même chose, et format reçu (MOV, HEVC, éventuelle conversion).
- [ ] Les deux : scan du QR code depuis l'appareil photo, écran qui s'éteint pendant l'envoi,
      nouvel essai après une coupure, téléphone qui quitte un réseau sans internet.
- [ ] USB sous Linux et Windows : Android (RNDIS et NCM), iPhone (pilote Apple sous Windows) ;
      adresse proposée en premier.
- [ ] Point d'accès du téléphone, et câble réseau avec le téléphone en Wi-Fi sur la même box.
- [ ] Wi-Fi temporaire sous Linux, sur une machine qui peut perdre son réseau : droits demandés ou
      non selon la distribution, connexion d'Android et d'iPhone par le QR code, page ouverte sans
      internet, pare-feu (`ufw`, `firewalld`), retour du Wi-Fi à la fermeture, puis après un
      `kill -9` et un nouveau lancement.
- [ ] Windows 10 et 11 : autorisation du pare-feu, page de réglages ouverte, adresse
      192.168.137.1 reconnue, noms des cartes sur un système en français.
