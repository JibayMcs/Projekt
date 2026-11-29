# Site de documentation de Projekt

Site statique Astro + Starlight (français, thème sombre par défaut, recherche Pagefind), publié sur <https://projekt.jibaymcs.fr>.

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

## Versions

`scripts/build-versions.sh` construit tout le site dans `site/dist` :

- `/dev/` : l'arbre courant ;
- `/vX.Y.Z/` : chacun des 5 tags `vX.Y.Z` les plus récents qui contiennent `site/` (construits avec `git worktree` dans un dossier temporaire, `base` Astro = `/vX.Y.Z/`) ;
- `/` : une copie de la release la plus récente (construite avec `base` = `/`), ou la version dev s'il n'y a aucun tag avec `site/` ;
- `/versions.json` : `[{"version","chemin","date","derniere"}]`, lu par le sélecteur de version de l'en-tête (composant `ThemeSelect` surchargé), qui conserve la page courante quand elle existe dans l'autre version.

La version affichée vient de `PROJEKT_DOC_VERSION` (défaut : version de `[workspace.package]` dans `Cargo.toml` suivie de `-dev`). Le script pose aussi `PROJEKT_DOC_BASE`.

Le script a besoin de l'historique git complet avec les tags.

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
