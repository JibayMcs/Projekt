---
title: Publish a release
description: Prepare a Projekt version, tag it and let the CI publish it.
---

A version is published from the main branch, with a clean working tree. The version number has the
form `X.Y.Z`. The Git tag `vX.Y.Z` is the reference for the version: the site documentation is
versioned by tag.

## 1. Write the changelog

Release notes are written in French and in English, in two files:

- `CHANGELOG.md`: French;
- `CHANGELOG.en.md`: English.

Add a section at the top of `CHANGELOG.md` in this format, with today's date:

```markdown
## [X.Y.Z] - YYYY-MM-DD

### Nouveautés
- ...
```

Then add its translation at the top of `CHANGELOG.en.md`, with the same version number and the
same date:

```markdown
## [X.Y.Z] - YYYY-MM-DD

### New features
- ...
```

Section headings are always translated the same way:

| `CHANGELOG.md` | `CHANGELOG.en.md` |
| --- | --- |
| Nouveautés | New features |
| Ajouts | Additions |
| Améliorations | Improvements |
| Corrections | Fixes |
| Changements | Changes |
| Changements incompatibles | Breaking changes |

For the names of interface elements, follow the glossary `docs/dev/glossary-en.md`.

Both the release script and the CI refuse a version if either of the two sections is missing. The
GitHub release notes contain the English section, then the French one. The application shows the
update notes in the language of the interface.

## 2. Prepare the version

From the root of the repository, on the main branch:

```sh
sh scripts/release.sh X.Y.Z
```

The script checks the tree and the branch, then:

- checks that the version has its section in both `CHANGELOG.md` and `CHANGELOG.en.md`;
- sets the version in the workspace `Cargo.toml` and in `Cargo.lock`;
- regenerates the node catalog of the site (`site/scripts/catalogue.sh`) if it exists;
- commits "Release X.Y.Z" and creates the annotated tag `vX.Y.Z`.

It pushes nothing. At the end, it prints the command to run.

## 3. Push the commit and the tag

```sh
git push origin main
git push origin vX.Y.Z
```

The tag triggers the GitHub release workflow: the CI builds the packages and publishes the release,
with notes taken from both changelogs. Do not publish anything by hand: if the CI fails, run the
workflow again instead.

## If something goes wrong

- A published version is never rewritten: fix it in a new version, for example `X.Y.Z+1`.
- If the tag is not pushed yet, you can delete it locally (`git tag -d vX.Y.Z`) and undo the
  release commit before you start again.
