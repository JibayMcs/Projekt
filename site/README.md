# Site de documentation de Projekt

Site statique Astro + Starlight (français et anglais, thème « Système » par défaut, recherche Pagefind), publié sur <https://projekt.jibaymcs.fr>.

## Lancer en local

```sh
cd site
npm ci
npm run dev       # http://localhost:4321
npm run build     # produit site/dist
npm run preview
```

## Ajouter une page

Créer un fichier `.md` ou `.mdx` dans le bon dossier de `src/content/docs/` (avec `title` et `description` dans l'en-tête). La barre latérale est **autogénérée par dossier**, il n'y a rien à modifier dans `astro.config.mjs` :

| Dossier | Section |
| --- | --- |
| `guide/` | Bien démarrer |
| `musique/` | Son, Ableton |
| `ia/` | Claude et MCP |
| `reference/` | Référence des nœuds |
| `developpeurs/` | Contribuer |

Pour ordonner les pages, utiliser `sidebar: { order: 2 }` dans l'en-tête de la page. `telechargements.mdx` et `nouveautes.mdx` sont à la racine.

## Deux langues (i18n)

Le français est à la racine (`/guide/...`), l'anglais sous `/en/` (`/en/guide/...`). Les adresses françaises ne changent jamais.

### Ajouter ou traduire une page

La version anglaise d'une page a **le même chemin et le même nom de fichier**, sous `src/content/docs/en/` :

| Français | Anglais |
| --- | --- |
| `src/content/docs/guide/noeuds-liens.md` | `src/content/docs/en/guide/noeuds-liens.md` |
| `src/content/docs/telechargements.mdx` | `src/content/docs/en/telechargements.mdx` |

Les noms de fichiers restent en français : c'est ce qui relie les deux versions (sélecteur de langue, `hreflang`). Traduire `title` et `description` dans l'en-tête, garder `sidebar.order` et `sidebar.hidden`. Un chemin d'image relatif prend un `../` de plus. Les termes anglais sont ceux de [`docs/dev/glossary-en.md`](../docs/dev/glossary-en.md).

### Repli

Tant qu'une page n'a pas de fichier anglais, Starlight sert la page **française** à l'adresse `/en/...`, avec l'interface en anglais et une notice « pas encore traduite ». Rien à configurer : il suffit d'ajouter le fichier pour remplacer le repli. Les deux langues ont chacune leur index de recherche Pagefind (une page en repli est indexée côté anglais).

### Où sont les textes

| Texte | Fichier |
| --- | --- |
| composants maison (en-tête, pied de page, sélecteur de version, thème, lien GitHub, balises de partage) | `src/i18n/ui.ts` |
| page d'accueil (`/` et `/en/`) | `src/i18n/home.ts` (mise en page : `src/components/home/HomePage.astro`) |
| référence des nœuds générée | `src/i18n/reference.ts` |
| libellés de la barre latérale | `astro.config.mjs` (`translations: { en: ... }`) |
| interface de Starlight | fournie par Starlight |

Les composants lisent la langue dans l'adresse de la page (`langOf(Astro.url)`).

### Pages générées

- **Référence des nœuds** : `/en/reference/` vient de `src/data/catalogue.en.json`, écrit avec `catalogue.json` par `scripts/catalogue.sh`. Sans ce fichier, les pages françaises s'affichent en repli.
- **Nouveautés** : `scripts/generer-nouveautes.sh` écrit `en/nouveautes.mdx` depuis `CHANGELOG.en.md` s'il existe.

`npm run check` contrôle les deux langues : balises de partage, `<html lang>`, `hreflang`, titres et descriptions uniques dans chaque langue.

## Versions

`scripts/build-versions.sh` construit tout le site dans `site/dist` :

- `/dev/` : l'arbre courant ;
- `/vX.Y.Z/` : chacun des 5 tags `vX.Y.Z` les plus récents dont le contenu de doc existe (`site/src/content/docs/` dans le tag) ;
- `/` : la release la plus récente construite, avec `base` = `/` ;
- `/versions.json` : `[{"version","chemin","date","derniere"}]`, lu par le sélecteur de version de l'en-tête (composant `ThemeSelect` surchargé), qui conserve la page courante quand elle existe dans l'autre version.

Chaque version a ses deux langues (`/vX.Y.Z/` et `/vX.Y.Z/en/`), et le sélecteur de version conserve la langue. Un tag sans pages anglaises les affiche en repli.

Le design vient toujours de `main`, le contenu de chaque tag :

| Vient de `main` (design) | Vient du tag (contenu) |
| --- | --- |
| configuration Astro et Starlight (`astro.config.mjs`), `package.json` et `package-lock.json` | `src/content/docs/**` |
| composants (`src/components/`), textes (`src/i18n/`), styles (`src/styles/`), polices, logo et autres assets | `src/data/catalogue.json` et `catalogue.en.json` (référence des nœuds) |
| pages d'accueil (`src/pages/`) | `CHANGELOG.md` et `CHANGELOG.en.md` (pages Nouveautés) |
| schéma des collections (`src/content.config.ts`) | |

Chaque tag est lu avec `git archive` (aucun worktree). Son contenu est copié dans un dossier temporaire, à la place de celui de `main`, puis construit avec le site de `main` (`node_modules` copié en liens durs). Les URL restent celles de toujours : `/guide/...` (racine), `/dev/...`, `/vX.Y.Z/...`.

Le schéma tolère l'ancien format du catalogue (clés françaises `types_de_noeuds`, `libelle`, `entrees`... des premières versions) et ramène tout à la forme actuelle. Un tag sans `catalogue.json` n'a pas de pages « Référence des nœuds ».

Si le contenu d'un tag ne passe pas le schéma actuel (erreur de build), le script l'ignore avec un avertissement et construit les autres versions : la version n'apparaît pas dans `versions.json`. L'erreur Astro est affichée juste au-dessus de l'avertissement.

La version affichée vient de `PROJEKT_DOC_VERSION` (défaut : version de `[workspace.package]` dans `Cargo.toml` suivie de `-dev`). Le script pose aussi `PROJEKT_DOC_BASE`.

Le script a besoin de l'historique git complet avec les tags (`git archive` et `git tag`).

## Docker

```sh
docker build -f deploy/docs/Dockerfile -t projekt-docs .
docker run --rm -p 8080:80 projekt-docs
```

Le contexte est la racine du dépôt et **doit inclure `.git`** (non exclu par `.dockerignore`). La CI fait un checkout complet (`fetch-depth: 0`) avant le build. L'image sert `site/dist` avec nginx (`deploy/docs/nginx.conf`).

## Téléchargements et mises à jour (`latest.json`)

Ces données sont produites par la CI, pas versionnées : `site/public/telechargements/` et `site/public/mises-a-jour/` sont ignorés par git. Les binaires sont posés dans `public/telechargements/vX.Y.Z/`. La page `telechargements.mdx` lit au build `public/mises-a-jour/latest.json` (affiche « Première version à venir » s'il n'existe pas). L'application lit le même fichier, servi sur `/mises-a-jour/latest.json` sans cache.

Contrat :

```json
{
  "version": "0.4.0",
  "date": "2026-12-01",
  "notes": "texte markdown",
  "page": "https://projekt.jibaymcs.fr/nouveautes/",
  "assets": {
    "windows-x64": {
      "url": "https://projekt.jibaymcs.fr/telechargements/v0.4.0/Projekt-0.4.0-windows-x64.zip",
      "sha256": "empreinte hexadécimale",
      "taille": 123,
      "signature": "base64 de la signature ed25519 du fichier"
    },
    "linux-x64": { "url": "…", "sha256": "…", "taille": 123, "signature": "…" }
  }
}
```

`taille` est en octets. Les clés d'`assets` sont `windows-x64` et `linux-x64`.

## Publication

Chaîne complète, de la version à la mise en ligne :

1. `scripts/release.sh` crée le tag `vX.Y.Z` (poussé à la main).
2. `.github/workflows/release.yml` compile, signe les archives (`PROJEKT_SIGNING_KEY`) et crée la GitHub Release (archives, `.sha256`, `release.json`). Le dépôt est privé : les binaires ne sont publics que par le site.
3. `.github/workflows/docs.yml` se déclenche à la fin du workflow Release (`workflow_run`), sur `release: published`, sur un push vers `main` touchant `site/**`, `deploy/docs/**`, `docs/**` ou `CHANGELOG.md`, ou à la main (`workflow_dispatch`). Il :
   - fait un checkout complet (historique et tags) ;
   - lance `site/scripts/recuperer-releases.sh` : télécharge les archives des 3 dernières releases non préliminaires dans `site/public/telechargements/vX.Y.Z/` et copie le `release.json` de la plus récente vers `site/public/mises-a-jour/latest.json` (rien s'il n'y a aucune release) ;
   - lance `site/scripts/generer-nouveautes.sh` : écrit la page Nouveautés depuis `CHANGELOG.md` (et l'anglaise depuis `CHANGELOG.en.md`) ;
   - construit l'image `deploy/docs/Dockerfile` et la pousse sur `ghcr.io/jibaymcs/projekt-docs` (tags `latest` et SHA du commit, cache GHA) ;
   - appelle `curl -fsS -X POST "$DOKPLOY_DEPLOY_URL"` si le secret existe.
4. Dokploy (application de type image Docker `ghcr.io/jibaymcs/projekt-docs:latest` sur HLM) tire la nouvelle image et redémarre le conteneur.

Un seul déploiement à la fois (`concurrency`, le plus récent annule celui en cours).

Les téléchargements et `latest.json` sont servis à la racine uniquement. Les pages d'une version taguée (`/vX.Y.Z/`) lisent les mêmes données au build mais ne les embarquent pas (`allege` dans `build-versions.sh`).

### Secrets du dépôt

| Secret | Usage |
| --- | --- |
| `PROJEKT_SIGNING_KEY` | clé de signature ed25519 des archives (workflow Release) |
| `DOKPLOY_DEPLOY_URL` | URL de redéploiement de l'application Dokploy (optionnel : sans elle, l'image est poussée mais rien n'est redéployé) |

Le push GHCR utilise le `GITHUB_TOKEN` (`packages: write`), aucun secret à ajouter.

### Accès à l'image côté Dokploy

Deux options :

- rendre le paquet `projekt-docs` public (GitHub, Packages, Paramètres du paquet, visibilité) ; l'image ne contient que le site ;
- ou la laisser privée et déclarer le registre `ghcr.io` dans Dokploy (Registry) avec un utilisateur GitHub et un jeton personnel au droit `read:packages`.

### Tester la récupération sans GitHub

```sh
# DOSSIER/vX.Y.Z/ contient les archives et release.json
PROJEKT_RELEASES_LOCAL=DOSSIER sh site/scripts/recuperer-releases.sh
```
