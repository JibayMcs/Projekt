# Mises à jour automatiques

Projekt cherche une nouvelle version au démarrage, la propose dans un bandeau discret, puis
l'installe sur place sur demande. Le code est dans `crates/projekt-app/src/update/`.

## Fonctionnement

1. **Vérification.** Au démarrage de l'interface, un fil d'arrière-plan télécharge le manifeste
   `https://projekt.jibaymcs.fr/mises-a-jour/latest.json` (délai total de 6 secondes) et compare sa
   `version` (semver) à celle de l'application (`projekt --version`). Une erreur réseau n'affiche
   rien : elle est écrite dans le journal (sortie d'erreur) et l'application continue.
2. **Bandeau.** Si la version publiée est plus récente, un bandeau « Projekt X.Y.Z est disponible »
   apparaît sous le menu :
   - **Notes** : affiche les notes de version dans la langue de l'interface (`notes_en` en
     anglais, `notes` sinon ; markdown simple) ;
   - **Installer et redémarrer** ;
   - **Plus tard** : masque le bandeau jusqu'au prochain démarrage ;
   - **Ignorer cette version** : mémorisé, le bandeau ne revient pas pour cette version (une
     version encore plus récente le fait revenir).
3. **Menu Aide.** « Rechercher des mises à jour… » interroge le manifeste à la demande et répond
   aussi « Projekt est à jour » ou l'erreur rencontrée. La case « Vérifier les mises à jour au
   démarrage » règle la préférence. La version courante figure dans le menu Aide et à droite de la
   barre d'état.
4. **Installation.** Voir plus bas.

## Manifeste

```json
{
  "version": "0.4.0",
  "date": "2026-12-01",
  "notes": "markdown, en français",
  "notes_en": "markdown, en anglais",
  "page": "https://projekt.jibaymcs.fr/nouveautes/",
  "page_en": "https://projekt.jibaymcs.fr/en/nouveautes/",
  "assets": {
    "windows-x64": { "url": "https://…/Projekt-0.4.0-windows-x64.zip", "sha256": "hex", "taille": 123, "signature": "base64" },
    "linux-x64":   { "url": "https://…/Projekt-0.4.0-linux-x64.tar.gz", "sha256": "hex", "taille": 123, "signature": "base64" }
  }
}
```

Le manifeste peut aussi porter un champ `installateurs` (même forme que `assets`, par exemple
`windows-x64` : `Projekt-X.Y.Z-windows-x64-setup.exe`). Il ne sert qu'à la page Téléchargements :
l'application ne le lit pas et se met à jour par les archives de `assets`, y compris quand elle a
été installée par l'installateur (installation par utilisateur, donc dossier inscriptible).

`signature` est la signature ed25519 (base64) des octets de l'archive. Seul `version` est
obligatoire ; sans archive pour la plateforme, le bandeau propose la page de
téléchargement (`page`, ou `page_en` en anglais).

### Notes de version bilingues

Les notes s'écrivent en deux fichiers à la racine du dépôt : `CHANGELOG.md` (français) et
`CHANGELOG.en.md` (anglais), avec une section `## [X.Y.Z] - AAAA-MM-JJ` par version dans chacun.
`scripts/release.sh` et la CI refusent une version dont une des deux sections manque.
`scripts/signer-release.sh` en tire :

- `notes` : la section française. Le nom du champ ne change pas, car les versions déjà installées
  ne lisent que lui ;
- `notes_en` : la section anglaise. Si elle est absente (anciens manifestes) ou vide,
  l'application affiche `notes`, même en anglais ;
- `page_en` : la page Nouveautés anglaise, ouverte à la place de `page` quand l'interface est en
  anglais. Absente ou vide, `page` sert dans les deux langues ;
- les notes de la release GitHub (`--notes X.Y.Z`) : l'anglais, un séparateur, puis le français.

`site/scripts/recuperer-releases.sh` copie le `release.json` tel quel dans `latest.json`.

## Installation

Le bouton « Installer et redémarrer » enchaîne, dans un fil d'arrière-plan avec une barre de
progression :

1. **Téléchargement** de l'archive de la plateforme (`windows-x64` : zip, `linux-x64` : tar.gz),
   gardée en mémoire. Le téléchargement s'arrête si l'archive dépasse la taille annoncée, ou s'il
   dure plus de 10 minutes au total.
2. **Vérification** de la taille, du SHA-256 **et** de la signature ed25519. Un seul échec refuse
   l'archive. Rien n'a été écrit dans le dossier de l'application à ce stade.
3. **Extraction** dans un dossier temporaire voisin du dossier de l'application
   (`.<dossier>-maj-<pid>`, supprimé ensuite).
4. **Remplacement** des fichiers, un par un : copie à côté (`.nouveau`), ancien fichier renommé en
   `.old`, nouveau fichier posé. Sous Windows, l'exécutable en cours se renomme sans problème. Si un
   fichier échoue, tous ceux déjà remplacés sont rétablis. Les fichiers de l'installation absents de
   l'archive ne sont pas touchés.
5. **Nettoyage.** Les `.old` sont supprimés tout de suite ; ceux qu'un exécutable en cours bloque
   (Windows) sont notés dans `.projekt-maj-restes.txt` et supprimés au démarrage suivant.
6. **Relance.** La fenêtre se ferme, puis la nouvelle version démarre (par `projekt.sh` sous Linux
   s'il existe) avec le même projet. Si le projet a des modifications non enregistrées, une fenêtre
   propose de les enregistrer d'abord ; sans enregistrement, elles reviennent par l'enregistrement
   automatique.

L'installation sur place est impossible, et le bandeau ouvre alors la page de téléchargement, si le
dossier de l'application n'est pas inscriptible (installation système Linux), si l'exécutable est en
lecture seule, si l'archive de la plateforme n'est pas publiée ou si Projekt tourne depuis un
dossier de développement (`target/debug`, `target/release`).

### Ce qui n'est pas remplacé

Seul le dossier de l'application est remplacé. Le zip Windows livre aussi `Projekt Link.vst3` et
le dossier `Claude` à côté du dossier `Projekt` : ils ne sont pas mis à jour (le plugin est
souvent installé ailleurs, dans un dossier VST3 système, et l'étendre n'est pas sûr). Après une
mise à jour, il faut recopier ces deux éléments depuis l'archive à la main.

## Sécurité

- La clé publique ed25519 (`PUBLIC_KEY` dans `update/manifest.rs`) est intégrée au binaire.
  La clé privée reste à la CI : une archive modifiée, ou signée par une autre clé, est refusée.
- Le SHA-256 et la taille sont vérifiés en plus de la signature.
- Les adresses doivent être en HTTPS, sauf vers la machine locale (`127.0.0.1`, `localhost`, `::1`)
  pour les essais. Le TLS est fait par rustls (certificats `webpki-roots`), sans OpenSSL système.
- Les chemins des archives sont contrôlés à l'extraction (pas de sortie du dossier temporaire).
- Un échec de vérification n'écrit rien dans le dossier de l'application.

## Variables, options et désactivation

| Réglage | Effet |
| --- | --- |
| Aide, « Vérifier les mises à jour au démarrage » | Préférence mémorisée dans `update.txt` (dossier de configuration de Projekt, `~/.config/projekt` sous Linux). Décochée : aucun accès réseau au démarrage. |
| `--no-update` | Pas de vérification pour ce lancement. |
| `PROJEKT_UPDATE=0` | Idem, par l'environnement. |
| `PROJEKT_UPDATE_URL` | Remplace l'adresse du manifeste (essais, miroir interne). |
| `--snapshot`, `--info` | Aucune vérification : ces modes n'ouvrent pas l'interface. |

Le fichier `update.txt` contient `check=0|1` et `ignored=<version>`. « Rechercher des
mises à jour… » reste possible même quand la vérification au démarrage est coupée.

## Essais

Les tests (`cargo test -p projekt-app update`) n'utilisent aucun réseau extérieur : comparaison
de versions, analyse du manifeste, refus d'un SHA-256 ou d'une signature invalide, remplacement de
fichiers dans un dossier temporaire (zip et tar.gz), retour arrière, et un petit serveur HTTP local
sur un port éphémère (jamais 47810 ni 47811) pour la vérification et l'installation complètes.
