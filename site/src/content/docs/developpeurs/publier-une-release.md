---
title: Publier une release
description: Préparer une version de Projekt, la tagger et laisser la CI la publier.
---

Une version se publie depuis la branche principale, avec un arbre de travail propre. Le numéro
suit la forme `X.Y.Z`. Le tag Git `vX.Y.Z` est la référence de la version : la documentation du
site est versionnée par tag.

## 1. Écrire le journal des modifications

Ajoutez en tête de `CHANGELOG.md` une section au format suivant, avec la date du jour :

```markdown
## [X.Y.Z] - AAAA-MM-JJ

### Nouveautés
- ...
```

Le script de release refuse une version sans cette section. La CI reprend la section comme notes
de la release.

## 2. Préparer la version

Depuis la racine du dépôt, sur la branche principale :

```sh
sh scripts/release.sh X.Y.Z
```

Le script vérifie l'arbre et la branche, puis :

- met la version dans le `Cargo.toml` du workspace et dans `Cargo.lock` ;
- régénère le catalogue des nœuds du site (`site/scripts/catalogue.sh`) s'il existe ;
- committe « Release X.Y.Z » et pose le tag annoté `vX.Y.Z`.

Il ne pousse rien. Il affiche à la fin les commandes à lancer.

## 3. Pousser le commit et le tag

```sh
git push origin main
git push origin vX.Y.Z
```

Le tag déclenche le workflow GitHub de release : la CI construit les paquets et publie la release,
avec les notes tirées du journal. Ne publiez rien à la main : relancez plutôt le workflow si la CI
échoue.

## En cas d'erreur

- Une version publiée ne se réécrit pas : corrigez dans une nouvelle version, par exemple `X.Y.Z+1`.
- Si le tag n'est pas encore poussé, vous pouvez le supprimer localement (`git tag -d vX.Y.Z`) et
  annuler le commit de release avant de recommencer.
